//! The daemon inside WSL 2, for the app of Windows. Claude's sandbox does not exist on Windows, and a run without it is
//! refused, so a person who wants runs names a Linux distribution ([`Settings`], `collide wsl`) and the app talks to the
//! daemon in it: the board, the worktrees and the agents are all on the Linux side.
//!
//! A connection is a process: `wsl.exe` starts `collide-app-link` there (`crate::app_link`), whose first line has the
//! token and whose input and output are then the daemon's socket. [`Wsl::connect`] makes a [`UnixStream`] of that, one
//! end of a socket pair with a thread for each direction, so the client over it is the one every other system uses.

use crate::daemon::DaemonPaths;
use crate::os::net::UnixStream;
use crate::os::process::{spawn_detached, without_window};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

/// The start of the first line of `collide-app-link` (`crate::app_link::GREETING`, which only Linux has).
const GREETING: &str = "collide-link 1 ";
/// Its argument for the process that keeps the distribution up (`crate::app_link::HOLD`).
const HOLD: &str = "--hold";
/// How long a connection may take: the distribution may have to boot, and then the daemon to start.
const CONNECT_WAIT: Duration = Duration::from_secs(60);
/// The most of the first line that is read.
const MAX_FIRST_LINE: u64 = 4096;

/// The distribution that the app's daemon is in, as `wsl.json` beside the daemon's log keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Its name, as `wsl --list` shows it.
    pub distro: String,
    /// The path of `collide-app-link` in it.
    pub link: String,
}

fn settings_file(paths: &DaemonPaths) -> PathBuf {
    paths.log_file.with_file_name("wsl.json")
}

/// The settings, or `None` where the daemon is the one of Windows. A file that cannot be read is an error: going on
/// without it would show the person another daemon's boards.
pub fn read_settings(paths: &DaemonPaths) -> Result<Option<Settings>, String> {
    let file = settings_file(paths);
    match fs::read_to_string(&file) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|error| format!("{} is not readable: {error}", file.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("could not read {}: {error}", file.display())),
    }
}

/// Writes the settings, or removes them for `None`.
pub fn write_settings(paths: &DaemonPaths, settings: Option<&Settings>) -> Result<(), String> {
    let file = settings_file(paths);
    let done = match settings {
        Some(settings) => {
            let text = serde_json::to_string_pretty(settings).expect("two strings");
            let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
            fs::create_dir_all(file.parent().expect("a file in a folder"))
                .and_then(|()| fs::write(&temporary, text + "\n"))
                .and_then(|()| crate::os::fs::rename(&temporary, &file))
        }
        None => match fs::remove_file(&file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done,
        },
    };
    done.map_err(|error| format!("could not change {}: {error}", file.display()))
}

/// The path in `distro` of the folder that Windows calls `folder`: `\\wsl.localhost\<distro>\home\me` is `/home/me`. A
/// folder that is not in it is refused with what to do: the daemon there cannot see the drives of Windows.
pub fn linux_path(distro: &str, folder: &str) -> Result<String, String> {
    let text = folder.replace('/', "\\");
    let inside = ["\\\\wsl.localhost\\", "\\\\wsl$\\"]
        .iter()
        .find_map(|start| {
            text.get(..start.len())
                .filter(|head| head.eq_ignore_ascii_case(start))
                .map(|_| &text[start.len()..])
        })
        .and_then(|rest| {
            let (name, path) = rest.split_once('\\').unwrap_or((rest, ""));
            name.eq_ignore_ascii_case(distro).then_some(path)
        });
    match inside {
        Some(path) => Ok(format!(
            "/{}",
            path.trim_end_matches('\\').replace('\\', "/")
        )),
        None => Err(format!(
            "Collide runs in the Linux distribution `{distro}`, so the folder must be in it, below \
             \\\\wsl.localhost\\{distro}"
        )),
    }
}

/// The way to the daemon in a distribution.
pub struct Wsl {
    settings: Settings,
    /// `wsl.exe`, or a test's own.
    program: PathBuf,
    /// The process that keeps the distribution up, once there is one.
    hold: Mutex<Option<Child>>,
}

impl Wsl {
    pub fn new(settings: Settings) -> Wsl {
        // By its full path, so that no file of the folder the app was started in is run in its place.
        let system = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let program = Path::new(&system).join("System32").join("wsl.exe");
        Wsl::with_program(settings, program)
    }

    /// With `program` in the place of `wsl.exe`.
    pub fn with_program(settings: Settings, program: PathBuf) -> Wsl {
        Wsl {
            settings,
            program,
            hold: Mutex::new(None),
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// `wsl.exe` that runs `program` in the distribution, with no shell between.
    fn command(&self, program: &str, args: &[&str]) -> Command {
        let mut command = Command::new(&self.program);
        command
            .args([
                "--distribution",
                &self.settings.distro,
                "--cd",
                "~",
                "--exec",
                program,
            ])
            .args(args)
            // What `wsl.exe` says itself is UTF-16 without this.
            .env("WSL_UTF8", "1");
        without_window(&mut command);
        command
    }

    /// Runs `script` with the login shell's environment, and returns what it wrote.
    pub fn script(&self, script: &str) -> Result<String, String> {
        let mut child = self
            .command("/bin/bash", &["-l", "-s"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| self.no_wsl(&error))?;
        let mut stdin = child.stdin.take().expect("it is piped");
        // A distribution that does not exist reads nothing, and its message says so.
        let _ = stdin.write_all(script.as_bytes());
        drop(stdin);
        let output = child
            .wait_with_output()
            .map_err(|error| format!("waiting for wsl.exe: {error}"))?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
        if output.status.success() {
            return Ok(text(&output.stdout));
        }
        Err(format!("{} {}", text(&output.stdout), text(&output.stderr))
            .trim()
            .to_string())
    }

    fn no_wsl(&self, error: &io::Error) -> String {
        format!(
            "could not run {}: {error}. Is WSL 2 installed?",
            self.program.display()
        )
    }

    /// A connection to the daemon there, which is started when it does not run, and the token to sign in with.
    pub fn connect(&self) -> Result<(UnixStream, String), String> {
        self.connect_within(CONNECT_WAIT)
    }

    fn connect_within(&self, wait: Duration) -> Result<(UnixStream, String), String> {
        let mut child = self
            .command(&self.settings.link, &[])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| self.no_wsl(&error))?;
        let stdin = child.stdin.take().expect("it is piped");
        let stdout = child.stdout.take().expect("it is piped");
        let mut stderr = child.stderr.take().expect("it is piped");
        let failed = |child: &mut Child, what: &str| {
            let _ = child.kill();
            let _ = child.wait();
            format!("the daemon in WSL ({}): {what}", self.settings.distro)
        };

        // The first line is read on a thread, because a pipe cannot be read for a limited time.
        let (tell, told) = mpsc::channel();
        std::thread::spawn(move || {
            let mut stdout = BufReader::new(stdout);
            let mut line = String::new();
            let read = (&mut stdout).take(MAX_FIRST_LINE).read_line(&mut line);
            let _ = tell.send((read.map(|_| line), stdout));
        });
        let (line, stdout) = match told.recv_timeout(wait) {
            Ok((Ok(line), stdout)) => (line, stdout),
            Ok((Err(error), _)) => return Err(failed(&mut child, &error.to_string())),
            Err(_) => {
                let seconds = wait.as_secs();
                return Err(failed(&mut child, &format!("no answer within {seconds} s")));
            }
        };
        let Some(token) = line
            .strip_suffix('\n')
            .and_then(|line| line.strip_prefix(GREETING))
        else {
            // It has ended, or says something else. `wsl.exe` writes its own errors to stdout.
            let _ = child.kill();
            let mut said = String::new();
            let _ = stderr
                .by_ref()
                .take(MAX_FIRST_LINE)
                .read_to_string(&mut said);
            let said = format!("{} {}", line.trim(), said.trim());
            let said = match said.trim() {
                "" => "collide-app-link ended and did not say why",
                said => said,
            };
            return Err(failed(&mut child, said));
        };
        let token = token.trim().to_string();
        // Read to its end, so that what is written there never waits for a reader.
        std::thread::spawn(move || io::copy(&mut stderr, &mut io::sink()));
        let stream = joined(child, stdin, stdout)
            .map_err(|error| format!("setting up the connection to WSL: {error}"))?;
        self.keep_up();
        Ok((stream, token))
    }

    /// Leaves a process that keeps the distribution up while the daemon runs. It outlives the app, as the daemon does.
    /// One started while another runs ends at once, so each connection may start one.
    fn keep_up(&self) {
        let mut hold = self.hold.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = hold.as_mut()
            && matches!(child.try_wait(), Ok(None))
        {
            return;
        }
        let mut command = self.command(&self.settings.link, &[HOLD]);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match spawn_detached(&mut command) {
            Ok(child) => *hold = Some(child),
            Err(error) => eprintln!("collide: could not keep WSL running: {error}"),
        }
    }
}

/// One end of a socket pair whose other end is copied to and from the child, which ends with the connection.
fn joined(
    mut child: Child,
    mut stdin: ChildStdin,
    mut stdout: BufReader<ChildStdout>,
) -> io::Result<UnixStream> {
    let (mine, theirs) = UnixStream::pair()?;
    let mut to_app = theirs.try_clone()?;
    let mut from_app = theirs;
    std::thread::spawn(move || {
        let _ = copy(&mut from_app, &mut stdin);
        // `stdin` closes here, and the link ends on that.
    });
    std::thread::spawn(move || {
        let _ = copy(&mut stdout, &mut to_app);
        let _ = to_app.shutdown(Shutdown::Both);
        let _ = child.kill();
        let _ = child.wait();
    });
    Ok(mine)
}

/// Copies until `from` ends, and hands each part on at once: an answer that waits in a buffer is a call that hangs.
pub(crate) fn copy(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                to.write_all(&buffer[..n])?;
                to.flush()?;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(name: &str) -> DaemonPaths {
        let root = std::env::temp_dir().join(format!("collide-wsl-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        DaemonPaths::under(&root)
    }

    fn settings() -> Settings {
        Settings {
            distro: "collide".to_string(),
            link: "/opt/collide-app-link".to_string(),
        }
    }

    #[test]
    fn the_settings_are_kept_and_removed_and_a_damaged_file_is_an_error() {
        let paths = paths("settings");
        assert_eq!(read_settings(&paths).unwrap(), None);
        write_settings(&paths, None).unwrap();
        write_settings(&paths, Some(&settings())).unwrap();
        write_settings(&paths, Some(&settings())).unwrap();
        assert_eq!(read_settings(&paths).unwrap(), Some(settings()));
        write_settings(&paths, None).unwrap();
        assert_eq!(read_settings(&paths).unwrap(), None);
        fs::write(settings_file(&paths), "{").unwrap();
        assert!(read_settings(&paths).unwrap_err().contains("wsl.json"));
    }

    #[test]
    fn a_folder_of_the_distribution_becomes_its_linux_path_and_another_is_refused() {
        for (folder, path) in [
            (r"\\wsl.localhost\collide\home\me\work", "/home/me/work"),
            (r"\\WSL.LOCALHOST\Collide\home\me\", "/home/me"),
            (r"\\wsl$\collide\srv", "/srv"),
            (r"\\wsl.localhost\collide", "/"),
        ] {
            assert_eq!(
                linux_path("collide", folder).as_deref(),
                Ok(path),
                "{folder}"
            );
        }
        for folder in [
            r"C:\work",
            r"\\wsl.localhost\Ubuntu\home\me",
            r"\\wsl.localhost\collide2\home",
            r"\\server\collide\home",
            "é",
        ] {
            let refused = linux_path("collide", folder).unwrap_err();
            assert!(refused.contains(r"\\wsl.localhost\collide"), "{refused}");
        }
    }

    #[test]
    fn a_missing_wsl_is_named() {
        let wsl = Wsl::with_program(settings(), PathBuf::from("/no/such/wsl.exe"));
        let error = wsl.connect().unwrap_err();
        assert!(error.contains("Is WSL 2 installed?"), "{error}");
    }

    /// Connections over a stand-in for `wsl.exe`: a script that gets the same arguments.
    #[cfg(unix)]
    mod stand_in {
        use super::*;
        use std::os::unix::fs::PermissionsExt;
        use std::time::Instant;

        fn wsl(name: &str, script: &str) -> Wsl {
            let dir = paths(name).socket_dir;
            fs::create_dir_all(&dir).unwrap();
            let program = dir.join("wsl");
            fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
            Wsl::with_program(settings(), program)
        }

        #[test]
        fn a_connection_has_the_token_carries_both_ways_and_ends_with_the_link() {
            let wsl = wsl(
                "carries",
                r#"[ "$*" = "--distribution collide --cd ~ --exec /opt/collide-app-link" ] || exit 9
echo "collide-link 1 secret"; read line; echo "got $line""#,
            );
            let (mut stream, token) = wsl.connect().unwrap();
            assert_eq!(token, "secret");
            stream.write_all(b"hello\n").unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            assert_eq!(answer, "got hello\n");
        }

        #[test]
        fn a_closed_connection_ends_the_link() {
            let wsl = wsl(
                "closes",
                r#"echo "collide-link 1 t"; cat; echo end > "$0.end""#,
            );
            let (stream, _) = wsl.connect().unwrap();
            drop(stream);
            let end = PathBuf::from(format!("{}.end", wsl.program.display()));
            let until = Instant::now() + Duration::from_secs(10);
            while !end.exists() {
                assert!(Instant::now() < until, "the link still runs");
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        #[test]
        fn a_link_that_fails_or_does_not_answer_says_so() {
            let failed = wsl(
                "fails",
                "echo 'There is no distribution'; echo why >&2; exit 1",
            );
            let error = failed.connect().unwrap_err();
            assert!(error.contains("There is no distribution why"), "{error}");
            let silent = wsl("silent", "exec sleep 30");
            let error = silent
                .connect_within(Duration::from_millis(200))
                .unwrap_err();
            assert!(error.contains("no answer within"), "{error}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn both_ends_agree_on_the_greeting() {
        assert_eq!(GREETING, crate::app_link::GREETING);
        assert_eq!(HOLD, crate::app_link::HOLD);
    }
}
