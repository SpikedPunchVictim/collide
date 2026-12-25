//! How a run's `collide` reaches the daemon on Linux. Claude's sandbox there refuses every `AF_UNIX` socket to a
//! command: its filter cannot see a path, so it takes no list of allowed ones, and the switch that opens sockets opens
//! all of them (measured; [`crate::adapters::claude::sandbox_settings`]). The run's temp folder is the one place that
//! the run may write and the daemon can read, so a call is a folder there with two named pipes:
//!
//! 1. The command makes a folder that starts with a dot, with the pipes `up` and `down`, opens its ends, and renames the
//!    folder to its name: 32 hexadecimal digits.
//! 2. The daemon, which looks in the temp folder of each live run ([`Mailboxes::take`]), opens the other ends and removes
//!    the folder. That is how the command knows it was taken.
//! 3. Both sides go on with one end of a socket pair, which a thread for each direction copies to and from the pipes.
//!
//! **What the run controls.** Everything in the folder is the run's, so the daemon follows no link, opens nothing but a
//! pipe, waits for no one while it opens, and gives up on a reader that does not read. The connection is the run's
//! agent's, by the folder it came through and whatever token it brings ([`crate::auth::Admitted::of_run`]).

use crate::file_run::{RUN_TEMP_DIR, RUN_TOKEN_FILE};
use crate::os::net::UnixStream;
use collide_core::resolve::is_safe_token;
use std::ffi::{CStr, CString};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The folder of the calls, in the run's temp folder.
const CALLS_DIR: &str = "collide-calls";
/// What the command writes and the daemon reads, and the other way round.
const UP: &CStr = c"up";
const DOWN: &CStr = c"down";

/// How long a command waits for the daemon to take its call.
const TAKE_WAIT: Duration = Duration::from_secs(5);
/// How often it looks.
const TAKE_LOOK: Duration = Duration::from_millis(10);
/// How long a full pipe may stay full before the copy is given up.
const FULL_WAIT: Duration = Duration::from_secs(30);
/// How often a copy that waits looks whether the other direction has ended.
const END_CHECK: Duration = Duration::from_millis(500);
/// How often the list of live runs is read again.
const RUNS_EVERY: Duration = Duration::from_secs(1);
/// The most calls taken from one run in one look, so no run keeps the others waiting.
const CALLS_AT_ONCE: usize = 16;

fn last_error() -> io::Error {
    io::Error::last_os_error()
}

fn c_path(path: &Path) -> io::Result<CString> {
    CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "the path holds a NUL byte"))
}

/// Opens `name` below the open folder `dir`, never through a link at `name`.
fn open_at(dir: Option<&OwnedFd>, name: &CStr, flags: libc::c_int) -> io::Result<OwnedFd> {
    let dir = dir.map_or(libc::AT_FDCWD, |dir| dir.as_raw_fd());
    // SAFETY: `name` is a C string alive through the call, and `dir` is an open folder or the current one.
    let fd = unsafe {
        libc::openat(
            dir,
            name.as_ptr(),
            flags | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(last_error());
    }
    // SAFETY: the call returned a new descriptor that nothing owns.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

fn open_folder(dir: Option<&OwnedFd>, name: &CStr) -> io::Result<OwnedFd> {
    open_at(dir, name, libc::O_RDONLY | libc::O_DIRECTORY)
}

/// Opens a pipe without waiting for its other end. Anything but a pipe is refused.
fn open_pipe(dir: &OwnedFd, name: &CStr, access: libc::c_int) -> io::Result<File> {
    use std::os::unix::fs::FileTypeExt;
    let file = File::from(open_at(Some(dir), name, access | libc::O_NONBLOCK)?);
    if !file.metadata()?.file_type().is_fifo() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a pipe"));
    }
    Ok(file)
}

fn unlink_at(dir: &OwnedFd, name: &CStr, flags: libc::c_int) -> io::Result<()> {
    // SAFETY: as in `open_at`.
    match unsafe { libc::unlinkat(dir.as_raw_fd(), name.as_ptr(), flags) } {
        0 => Ok(()),
        _ => Err(last_error()),
    }
}

/// Waits until `file` is ready for `events`, its other end is gone, or the time is up (`false`).
fn ready(file: &File, events: libc::c_short, wait: Duration) -> io::Result<bool> {
    let mut poll = libc::pollfd {
        fd: file.as_raw_fd(),
        events,
        revents: 0,
    };
    let wait = libc::c_int::try_from(wait.as_millis()).unwrap_or(libc::c_int::MAX);
    // SAFETY: one `pollfd`, alive and writable through the call.
    match unsafe { libc::poll(&mut poll, 1, wait) } {
        0 => Ok(false),
        n if n > 0 => Ok(true),
        _ => match last_error() {
            error if error.kind() == io::ErrorKind::Interrupted => Ok(false),
            error => Err(error),
        },
    }
}

/// Copies the pipe `from` to `to` until either ends, or the other direction has.
fn copy_in(mut from: File, mut to: UnixStream, ended: &AtomicBool) {
    let mut buffer = vec![0u8; 64 * 1024];
    while !ended.load(Ordering::SeqCst) {
        // A pipe that no one has opened to write yet reads as ended, but is not ready.
        match ready(&from, libc::POLLIN, END_CHECK) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(_) => break,
        }
        match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) if to.write_all(&buffer[..n]).is_ok() => {}
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            _ => break,
        }
    }
    let _ = to.shutdown(Shutdown::Write);
}

/// Copies `from` to the pipe `to` until either ends, or the pipe has been full for [`FULL_WAIT`].
fn copy_out(mut from: UnixStream, mut to: File, ended: &AtomicBool) {
    let mut buffer = vec![0u8; 64 * 1024];
    'copy: loop {
        let n = match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let mut rest = &buffer[..n];
        let mut until = Instant::now() + FULL_WAIT;
        while !rest.is_empty() {
            match to.write(rest) {
                Ok(n) => {
                    rest = &rest[n..];
                    until = Instant::now() + FULL_WAIT;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < until => {
                    if ready(&to, libc::POLLOUT, END_CHECK).is_err() {
                        break 'copy;
                    }
                }
                Err(_) => break 'copy,
            }
        }
    }
    ended.store(true, Ordering::SeqCst);
    let _ = from.shutdown(Shutdown::Both);
}

/// One end of a socket pair whose other end is copied to and from the pipes.
fn joined(read: File, write: File) -> io::Result<UnixStream> {
    let (mine, theirs) = UnixStream::pair()?;
    let copy = theirs.try_clone()?;
    let ended = Arc::new(AtomicBool::new(false));
    let also_ended = ended.clone();
    let named = |name: &str| std::thread::Builder::new().name(name.to_string());
    named("collide-call-in").spawn(move || copy_in(read, copy, &ended))?;
    named("collide-call-out").spawn(move || copy_out(theirs, write, &also_ended))?;
    Ok(mine)
}

// ---- the command's side -----------------------------------------------------------------------------------------

/// Whether a run's command must call this way: the sandbox refused the socket itself, which no file mode of the
/// daemon's own socket does.
pub fn is_needed(refused: &io::Error) -> bool {
    refused.kind() == io::ErrorKind::PermissionDenied
}

/// A connection to the daemon through the temp folder of the run `run`.
pub fn call(runs_dir: &Path, run: &str) -> io::Result<UnixStream> {
    if !is_safe_token(run) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a run id"));
    }
    call_in(&runs_dir.join(run).join(RUN_TEMP_DIR), TAKE_WAIT)
}

fn call_in(run_temp: &Path, wait: Duration) -> io::Result<UnixStream> {
    let calls = run_temp.join(CALLS_DIR);
    let private = |path: &Path| fs::DirBuilder::new().mode(0o700).create(path);
    match private(&calls) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    // Not the pid: each command of a sandbox may be the same one in a pid namespace of its own.
    let mut id = [0u8; 16];
    crate::os::random_bytes(&mut id)?;
    let name: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
    let (making, made) = (calls.join(format!(".{name}")), calls.join(&name));
    private(&making)?;
    let opened = open_call(&making).and_then(|pipes| {
        fs::rename(&making, &made)?;
        Ok(pipes)
    });
    let taken = opened.and_then(|pipes| {
        let until = Instant::now() + wait;
        while fs::symlink_metadata(&made).is_ok() {
            if Instant::now() >= until {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    crate::launch::NO_START_IN_A_RUN,
                ));
            }
            std::thread::sleep(TAKE_LOOK);
        }
        Ok(pipes)
    });
    match taken {
        Ok((down, up)) => joined(down, up),
        Err(error) => {
            let _ = fs::remove_dir_all(&making);
            let _ = fs::remove_dir_all(&made);
            Err(error)
        }
    }
}

/// Makes the two pipes in `dir` and opens the command's ends, `down` first. `up` is opened for reading too, which Linux
/// allows without a reader on the other end.
fn open_call(dir: &Path) -> io::Result<(File, File)> {
    for name in [UP, DOWN] {
        let path = c_path(&dir.join(name.to_str().expect("a plain name")))?;
        // SAFETY: `path` is a C string alive through the call.
        if unsafe { libc::mkfifo(path.as_ptr(), 0o600) } != 0 {
            return Err(last_error());
        }
    }
    let dir = open_folder(None, &c_path(dir)?)?;
    Ok((
        open_pipe(&dir, DOWN, libc::O_RDONLY)?,
        open_pipe(&dir, UP, libc::O_RDWR)?,
    ))
}

// ---- the daemon's side ------------------------------------------------------------------------------------------

/// The live runs' folders, as the daemon looks through them.
pub struct Mailboxes {
    runs_dir: PathBuf,
    live: Vec<String>,
    read_at: Option<Instant>,
}

impl Mailboxes {
    pub fn new(runs_dir: PathBuf) -> Mailboxes {
        Mailboxes {
            runs_dir,
            live: Vec::new(),
            read_at: None,
        }
    }

    /// Takes the calls that wait, each with the run whose folder it was in. A run is live while it has a token file
    /// ([`crate::run_token`]).
    pub fn take(&mut self) -> Vec<(String, UnixStream)> {
        if self.read_at.is_none_or(|at| at.elapsed() >= RUNS_EVERY) {
            self.read_at = Some(Instant::now());
            self.live = fs::read_dir(&self.runs_dir)
                .into_iter()
                .flatten()
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .filter(|run| {
                    is_safe_token(run) && self.runs_dir.join(run).join(RUN_TOKEN_FILE).exists()
                })
                .collect();
        }
        let mut taken = Vec::new();
        for run in &self.live {
            let calls = take_from(&self.runs_dir.join(run).join(RUN_TEMP_DIR));
            taken.extend(calls.into_iter().map(|stream| (run.clone(), stream)));
        }
        taken
    }
}

/// The calls in one run's temp folder. The temp folder is the daemon's own; what is below it is the run's.
fn take_from(run_temp: &Path) -> Vec<UnixStream> {
    let look = || -> io::Result<(OwnedFd, Vec<CString>)> {
        let temp = open_folder(None, &c_path(run_temp)?)?;
        let calls = open_folder(Some(&temp), &c_path(Path::new(CALLS_DIR))?)?;
        // Listed by the open folder, so a folder that was put in its place in between is not read.
        let names = fs::read_dir(format!("/proc/self/fd/{}", calls.as_raw_fd()))?
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit()))
            .take(CALLS_AT_ONCE)
            .filter_map(|name| CString::new(name).ok())
            .collect();
        Ok((calls, names))
    };
    let Ok((calls, names)) = look() else {
        return Vec::new();
    };
    names
        .iter()
        .filter_map(|name| take_call(&calls, name).ok())
        .collect()
}

fn take_call(calls: &OwnedFd, name: &CStr) -> io::Result<UnixStream> {
    let dir = open_folder(Some(calls), name)?;
    let pipes = open_pipe(&dir, UP, libc::O_RDONLY)
        .and_then(|up| Ok((up, open_pipe(&dir, DOWN, libc::O_WRONLY)?)));
    // Removed whether or not it opened, so that a call is taken once and one that cannot be is not looked at again.
    let removed = unlink_at(&dir, UP, 0);
    let _ = unlink_at(&dir, DOWN, 0);
    let _ = unlink_at(calls, name, libc::AT_REMOVEDIR);
    let (up, down) = pipes?;
    removed?;
    joined(up, down)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::unix::fs::symlink;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let dir =
                std::env::temp_dir().join(format!("collide-mailbox-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("run-1").join(RUN_TEMP_DIR)).unwrap();
            fs::write(dir.join("run-1").join(RUN_TOKEN_FILE), "t").unwrap();
            Temp(dir)
        }

        fn run_temp(&self) -> PathBuf {
            self.0.join("run-1").join(RUN_TEMP_DIR)
        }

        /// Takes calls until one comes.
        fn take_one(&self) -> (String, UnixStream) {
            let mut boxes = Mailboxes::new(self.0.clone());
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(call) = boxes.take().pop() {
                    return call;
                }
                assert!(Instant::now() < until, "no call came");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_call_is_taken_with_its_run_and_carries_large_messages_both_ways() {
        let temp = Temp::new("both-ways");
        let runs = temp.0.clone();
        let caller = std::thread::spawn(move || {
            let mut stream = call(&runs, "run-1").unwrap();
            let question = "q".repeat(300_000);
            stream
                .write_all(format!("{question}\n").as_bytes())
                .unwrap();
            let mut answer = String::new();
            BufReader::new(stream).read_line(&mut answer).unwrap();
            answer.len()
        });
        let (run, mut stream) = temp.take_one();
        assert_eq!(run, "run-1");
        let mut question = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut question)
            .unwrap();
        assert_eq!(question.len(), 300_001);
        stream
            .write_all(format!("{}\n", "a".repeat(400_000)).as_bytes())
            .unwrap();
        assert_eq!(caller.join().unwrap(), 400_001);
        let left: Vec<_> = fs::read_dir(temp.run_temp().join(CALLS_DIR))
            .unwrap()
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn each_side_sees_the_other_end() {
        let temp = Temp::new("ends");
        for daemon_ends in [true, false] {
            let runs = temp.0.clone();
            let caller = std::thread::spawn(move || call(&runs, "run-1").unwrap());
            let (_, taken) = temp.take_one();
            let called = caller.join().unwrap();
            let (ends, mut waits) = if daemon_ends {
                (taken, called)
            } else {
                (called, taken)
            };
            waits
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            drop(ends);
            assert_eq!(
                waits.read(&mut [0u8; 8]).unwrap(),
                0,
                "daemon ends: {daemon_ends}"
            );
        }
    }

    #[test]
    fn a_call_that_no_daemon_takes_ends_and_leaves_nothing() {
        let temp = Temp::new("no-daemon");
        let error = call_in(&temp.run_temp(), Duration::from_millis(50)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(
            fs::read_dir(temp.run_temp().join(CALLS_DIR))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn links_and_files_that_a_run_puts_there_are_not_opened() {
        let temp = Temp::new("planted");
        let outside = temp.0.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("up"), "secret").unwrap();
        fs::write(outside.join("down"), "secret").unwrap();
        let calls = temp.run_temp().join(CALLS_DIR);
        fs::create_dir_all(&calls).unwrap();
        // A call that is a link to a folder, one whose pipes are links, and one whose pipes are files.
        symlink(&outside, calls.join("a".repeat(32))).unwrap();
        let linked = calls.join("b".repeat(32));
        fs::create_dir(&linked).unwrap();
        symlink(outside.join("up"), linked.join("up")).unwrap();
        symlink(outside.join("down"), linked.join("down")).unwrap();
        let files = calls.join("c".repeat(32));
        fs::create_dir(&files).unwrap();
        fs::write(files.join("up"), "").unwrap();
        fs::write(files.join("down"), "").unwrap();
        let mut boxes = Mailboxes::new(temp.0.clone());
        assert!(boxes.take().is_empty());
        assert_eq!(fs::read_to_string(outside.join("up")).unwrap(), "secret");
        assert_eq!(fs::read_to_string(outside.join("down")).unwrap(), "secret");
        // The folder of the calls itself as a link.
        fs::remove_dir_all(&calls).unwrap();
        symlink(&outside, &calls).unwrap();
        assert!(boxes.take().is_empty());
    }

    #[test]
    fn a_run_with_no_token_file_is_not_looked_at() {
        let temp = Temp::new("ended");
        fs::remove_file(temp.0.join("run-1").join(RUN_TOKEN_FILE)).unwrap();
        let error = std::thread::scope(|scope| {
            let caller = scope.spawn(|| call_in(&temp.run_temp(), Duration::from_millis(200)));
            let mut boxes = Mailboxes::new(temp.0.clone());
            while !caller.is_finished() {
                assert!(boxes.take().is_empty());
                std::thread::sleep(Duration::from_millis(5));
            }
            caller.join().unwrap().unwrap_err()
        });
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
}
