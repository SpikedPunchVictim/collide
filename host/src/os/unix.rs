//! [`crate::os`] on macOS and Linux.

use std::ffi::OsStr;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub fn init() {}

pub fn random_bytes(bytes: &mut [u8]) -> io::Result<()> {
    std::fs::File::open("/dev/urandom").and_then(|mut file| file.read_exact(bytes))
}

pub fn program_in(dir: &Path, name: &OsStr) -> Option<PathBuf> {
    let path = dir.join(name);
    fs::is_executable_file(&path).then_some(path)
}

pub mod fs {
    use std::fs::{File, Metadata};
    use std::io;
    use std::os::fd::AsRawFd;
    use std::path::{Path, PathBuf};

    pub use std::os::fd::RawFd;

    pub use std::os::unix::fs::{
        DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink,
    };

    /// `path` as the bytes a file keeps it in.
    pub fn path_bytes(path: &Path) -> &[u8] {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes()
    }

    /// The path that [`path_bytes`] gave as `bytes`.
    pub fn path_from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
    }

    /// Whether the text `path` is an absolute path.
    pub fn is_rooted(path: &str) -> bool {
        path.starts_with('/')
    }

    /// Sets the permission bits of `path`.
    pub fn set_mode(path: impl AsRef<Path>, mode: u32) -> io::Result<()> {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }

    /// Sets the permission bits of an open file.
    pub fn set_file_mode(file: &File, mode: u32) -> io::Result<()> {
        file.set_permissions(std::fs::Permissions::from_mode(mode))
    }

    pub fn has_executable_bit(meta: &Metadata) -> bool {
        meta.permissions().mode() & 0o111 != 0
    }

    pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    /// Removes a link, whatever it is a link to.
    pub fn remove_link(link: &Path) -> io::Result<()> {
        std::fs::remove_file(link)
    }

    /// Makes the renames in `dir` last through a power cut.
    pub fn sync_dir(dir: &Path) -> io::Result<()> {
        File::open(dir).and_then(|directory| directory.sync_all())
    }

    /// The bytes `path`, whose metadata is `meta`, takes on the disk.
    pub fn allocated_bytes(_path: &Path, meta: &Metadata) -> u64 {
        meta.blocks().saturating_mul(512)
    }

    /// The bytes an ordinary user can still write on the volume of `path`, which exists: `f_bavail`, and not `f_bfree`,
    /// which includes the part the system keeps back.
    pub fn free_bytes(path: &Path) -> io::Result<u64> {
        use std::os::unix::ffi::OsStrExt;
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "the path holds a NUL byte")
        })?;
        let mut stats = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
        // SAFETY: `c_path` is a NUL-terminated string that outlives the call, and `stats` is a valid, writable
        // `statvfs` that the call fills in when it returns 0.
        let rc = unsafe { libc::statvfs(c_path.as_ptr(), stats.as_mut_ptr()) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `statvfs` returned 0, so it filled in the struct.
        let stats = unsafe { stats.assume_init() };
        // The fields are `u32` on some platforms and `u64` on others, so the conversion is not always a no-op.
        #[allow(clippy::useless_conversion)]
        let free = u64::from(stats.f_bavail).saturating_mul(u64::from(stats.f_frsize));
        Ok(free)
    }

    /// Whether descriptor `fd` is open on the file at `path` (the same device and inode).
    pub fn fd_is_file(fd: RawFd, path: &Path) -> bool {
        let Ok(wanted) = std::fs::metadata(path) else {
            return false;
        };
        // SAFETY: an all-zero `stat` is a valid one (integers only).
        let mut stat: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: `stat` is a valid, writable `stat`.
        if unsafe { libc::fstat(fd, &mut stat) } != 0 {
            return false;
        }
        stat.st_ino as u64 == wanted.ino() && stat.st_dev as u64 == wanted.dev()
    }

    /// `dup2`s `file` onto `fd`.
    pub fn redirect_fd(file: &File, fd: RawFd) -> io::Result<()> {
        // SAFETY: both descriptors are open: `file` is the caller's and `fd` was given as one that is.
        if unsafe { libc::dup2(file.as_raw_fd(), fd) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn canonicalize(path: impl AsRef<Path>) -> io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }

    /// The owner's uid and the permission bits of `path`, whose metadata is `meta`.
    pub fn owner_and_mode(_path: &Path, meta: &Metadata) -> io::Result<(u32, u32)> {
        Ok((meta.uid(), meta.mode() & 0o7777))
    }

    pub fn is_socket(meta: &Metadata) -> bool {
        meta.file_type().is_socket()
    }

    pub fn is_executable_file(path: &Path) -> bool {
        path.metadata()
            .is_ok_and(|meta| meta.is_file() && has_executable_bit(&meta))
    }

    /// The volume and the file number of a file that has more than one name; `None` for a file with one.
    pub fn shared_identity(_path: &Path, meta: &Metadata) -> Option<(u64, u64)> {
        (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
    }

    /// The folder a long-lived process runs in, so that it holds no other folder.
    pub fn root_dir() -> PathBuf {
        PathBuf::from("/")
    }
}

pub mod net {
    use std::io;
    use std::os::fd::AsRawFd;
    pub use std::os::unix::net::{UnixListener, UnixStream};
    use std::time::Duration;

    /// Waits up to `wait` for a connection on `listener`. `false` when none came, or the wait was interrupted.
    pub fn wait_for_connection(listener: &UnixListener, wait: Duration) -> bool {
        let mut poll = libc::pollfd {
            fd: listener.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let wait_ms = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: `poll` points at one `pollfd` that lives for the call, and the count says so.
        let ready = unsafe { libc::poll(&mut poll, 1, wait_ms) };
        if ready < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            std::thread::sleep(wait);
        }
        ready > 0
    }
}

pub mod process {
    use std::io;
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::process::{Child, Command, ExitStatus};
    use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

    pub use libc::{SIGCONT, SIGHUP, SIGKILL, SIGTERM};

    /// Starts `command` in a session of its own, with no terminal, so neither a signal to this process's group nor the
    /// end of its terminal reaches it.
    pub fn spawn_in_session(command: &mut Command) -> io::Result<Child> {
        // SAFETY: the closure runs between fork and exec and calls only `setsid`, which is async-signal-safe and
        // allocates nothing.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        command.spawn()
    }

    /// Starts `command` as [`spawn_in_session`] does, for a process that outlives this one.
    pub fn spawn_detached(command: &mut Command) -> io::Result<Child> {
        spawn_in_session(command)
    }

    /// Starts `command` as the leader of a process group, for [`kill_group`].
    pub fn spawn_in_group(command: &mut Command) -> io::Result<Child> {
        command.process_group(0).spawn()
    }

    /// Kills the group that `leader` leads. The caller holds a leader it started with [`spawn_in_group`] or
    /// [`spawn_in_session`] and has not waited for, so its pid still names that group.
    pub fn kill_group(leader: u32) {
        if let Ok(leader) = libc::pid_t::try_from(leader) {
            // SAFETY: `killpg` takes two integers, and the group is the caller's own child's.
            unsafe {
                libc::killpg(leader, libc::SIGKILL);
            }
        }
    }

    /// Sends `signal` to the group that `leader` leads.
    pub fn signal_group(leader: u32, signal: i32) -> io::Result<()> {
        let leader = libc::pid_t::try_from(leader)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "not a pid"))?;
        // SAFETY: `kill` takes two integers. A negative pid names the process group with that id.
        if unsafe { libc::kill(-leader, signal) } == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// A cleared environment needs nothing back on Unix.
    pub fn keep_system_env(command: &mut Command) -> &mut Command {
        command
    }

    /// A program opens no window of its own on Unix.
    pub fn without_window(command: &mut Command) -> &mut Command {
        command
    }

    static STOP_FLAG: AtomicPtr<AtomicBool> = AtomicPtr::new(std::ptr::null_mut());

    extern "C" fn on_signal(_: libc::c_int) {
        // SAFETY: the pointer is null or the `'static` flag that `on_stop_request` was given.
        if let Some(flag) = unsafe { STOP_FLAG.load(Ordering::SeqCst).as_ref() } {
            flag.store(true, Ordering::SeqCst);
        }
    }

    /// Sets `flag` when the process is asked to stop: `SIGTERM` or `SIGINT`.
    pub fn on_stop_request(flag: &'static AtomicBool) {
        STOP_FLAG.store(std::ptr::from_ref(flag).cast_mut(), Ordering::SeqCst);
        // SAFETY: `on_signal` only reads and stores atomics, which is async-signal-safe, and `signal` takes the
        // handler's address as `sighandler_t`.
        unsafe {
            let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
            libc::signal(libc::SIGTERM, handler);
            libc::signal(libc::SIGINT, handler);
        }
    }

    /// The group of `leader` is no longer needed. There is nothing to let go of on Unix.
    pub fn forget_group(_leader: u32) {}

    /// Sends `signal` to `pid`, which is above 1: never a group, a broadcast or the init process.
    pub fn send_signal(pid: u32, signal: i32) -> io::Result<()> {
        let pid = libc::pid_t::try_from(pid)
            .ok()
            .filter(|&p| p > 1)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("pid {pid}")))?;
        // SAFETY: `kill` takes two integers, and the pid is above 1.
        if unsafe { libc::kill(pid, signal) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Whether `error` of [`send_signal`] says that there is no such process.
    pub fn is_gone(error: &io::Error) -> bool {
        error.raw_os_error() == Some(libc::ESRCH)
    }

    /// The signal that ended a process, if one did.
    pub fn ending_signal(status: &ExitStatus) -> Option<i32> {
        status.signal()
    }
}

pub mod pty {
    use std::collections::BTreeMap;
    use std::fs::File;
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;
    use std::path::Path;
    use std::process::{Command, Stdio};

    /// The side of the terminal that the shim holds.
    pub type Master = File;

    /// Once the child and everything holding the slave have gone, the master reads `EIO`: the end.
    pub fn is_hang_up(error: &io::Error) -> bool {
        error.raw_os_error() == Some(libc::EIO)
    }

    /// Starts `program` as the leader of a session whose controlling terminal is a new PTY of `rows` by `cols`, with
    /// exactly `env`, and returns its pid and the PTY's master. The caller waits for the child by its pid: dropping the
    /// `std` handle neither waits nor kills.
    pub fn spawn(
        program: &Path,
        args: &[String],
        env: &BTreeMap<String, String>,
        cwd: &Path,
        (rows, cols): (u16, u16),
    ) -> io::Result<(u32, Master)> {
        let (master, slave) = open_pty(rows, cols)?;
        let slave_for = |fd: &OwnedFd| fd.try_clone().map(Stdio::from);
        let mut command = Command::new(program);
        command
            .args(args)
            .env_clear()
            .envs(env)
            .current_dir(cwd)
            .stdin(slave_for(&slave)?)
            .stdout(slave_for(&slave)?)
            .stderr(Stdio::from(slave));
        // SAFETY: the closure runs between fork and exec and calls only `setsid` and `ioctl`, which are
        // async-signal-safe and allocate nothing. Descriptor 0 is the slave that `Command` made stdin: the `ioctl`
        // makes the PTY the new session's controlling terminal, as a login shell's has.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                if libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        // The `Command` holds the slave in the parent; the child has its own. It is dropped on return, which closes the
        // parent's copy, so the master sees the child's hangup.
        Ok((command.spawn()?.id(), File::from(master)))
    }

    /// Gives the terminal of `master` another size. The kernel sends `SIGWINCH` to what runs in it.
    pub fn resize(_pid: u32, master: &Master, (rows, cols): (u16, u16)) -> io::Result<()> {
        let size = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: the master is open for the call, and `size` is a live `winsize`, which `TIOCSWINSZ` reads.
        if unsafe { libc::ioctl(master.as_raw_fd(), libc::TIOCSWINSZ, &size) } == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// A PTY of `rows` by `cols`: the master the shim holds and the slave the child gets. Neither is inherited by what
    /// the child starts, except as `Command` makes the slave descriptors 0, 1 and 2.
    fn open_pty(rows: u16, cols: u16) -> io::Result<(OwnedFd, OwnedFd)> {
        let mut size = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let (mut master, mut slave) = (-1, -1);
        // SAFETY: `master` and `slave` are live `c_int`s for the call, the name and termios arguments are null (the
        // defaults), and `size` is a live `winsize`.
        let status = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut size,
            )
        };
        if status == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `openpty` succeeded, so both are open descriptors that nothing else owns.
        let (master, slave) =
            unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        for fd in [&master, &slave] {
            // SAFETY: `fd` is open for the call.
            if unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } == -1 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok((master, slave))
    }
}
