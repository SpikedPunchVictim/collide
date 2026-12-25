//! `collide-app-link`: the Linux end of the app of Windows. Claude's sandbox does not exist on Windows, so a run there is
//! a run of the daemon inside WSL 2, and a socket of Linux cannot be opened from Windows. The app starts this program
//! through `wsl.exe` ([`crate::wsl`]) for each connection, and it:
//!
//! 1. makes sure that a daemon answers, as the CLI does ([`crate::launch::ensure_running_from_cli`]);
//! 2. writes one line, [`GREETING`] and the owner token, which the app signs in with;
//! 3. copies its input to the daemon's socket and the socket to its output, until either ends.
//!
//! It is a program of its own because the daemon knows the app by its executable ([`crate::auth::write_app_executable`]):
//! the app's connections come from this one, so it registers itself, and the CLI stays a person at a terminal. A command
//! of a run is refused here, and by the daemon, which finds the run's marker above it.
//!
//! With [`HOLD`] it copies nothing: WSL stops a distribution that no program of Windows uses, and the daemon and its runs
//! with it, so the app leaves one such process behind. It ends once the daemon has.

use crate::daemon::{DaemonPaths, ROOT_ENV};
use crate::os::net::UnixStream;
use crate::wsl::copy;
use crate::{auth, launch};
use std::io::{self, Write};
use std::net::Shutdown;
use std::path::Path;
use std::time::Duration;

/// The start of the first line of the output. The token follows it. The number changes when the line does.
pub const GREETING: &str = "collide-link 1 ";
/// The argument of the process that keeps the distribution up.
pub const HOLD: &str = "--hold";

/// How often [`HOLD`] looks for the daemon, and how many looks in a row it may be missing: a restart takes less.
const HOLD_LOOK: Duration = Duration::from_secs(20);
const HOLD_MISSES: u32 = 3;

/// The program: its arguments without the name, and its exit code. A reason goes to stderr, which the app shows.
pub fn run(args: &[String]) -> u8 {
    let done = match args {
        [] => link(),
        [only] if only == HOLD => hold(),
        _ => Err(format!("usage: collide-app-link [{HOLD}]")),
    };
    match done {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("{message}");
            1
        }
    }
}

fn paths() -> Result<DaemonPaths, String> {
    if std::env::var_os(auth::RUN_MARKER).is_some() {
        return Err("collide-app-link is for the app, not for a run".to_string());
    }
    DaemonPaths::from_env(
        std::env::var(ROOT_ENV).ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    )
}

fn link() -> Result<(), String> {
    let paths = paths()?;
    launch::ensure_running_from_cli(&paths)
        .map_err(|error| format!("the daemon could not be started: {error}"))?;
    let exe = std::env::current_exe()
        .and_then(crate::os::fs::canonicalize)
        .map_err(|error| format!("could not find collide-app-link's own file: {error}"))?;
    auth::write_app_executable(&paths, &exe).map_err(|error| error.to_string())?;
    let token = auth::read_token_file(&paths.token_file).map_err(|error| error.to_string())?;
    let socket = UnixStream::connect(&paths.socket)
        .map_err(|error| format!("connecting to {}: {error}", paths.socket.display()))?;
    let mut out = io::stdout();
    writeln!(out, "{GREETING}{}", token.trim())
        .and_then(|()| out.flush())
        .map_err(|error| format!("writing to the app: {error}"))?;

    let mut up = socket
        .try_clone()
        .map_err(|error| format!("setting up the connection: {error}"))?;
    std::thread::spawn(move || {
        let _ = copy(&mut io::stdin(), &mut up);
        // The app has gone: the daemon sees the end, and closes.
        let _ = up.shutdown(Shutdown::Both);
    });
    let mut down = socket;
    let _ = copy(&mut down, &mut out);
    // The other thread may wait for input that never comes; the process ends all the same.
    Ok(())
}

fn hold() -> Result<(), String> {
    let paths = paths()?;
    // One is enough: a second ends at once, and the app starts another with its next connection.
    let lock = paths.socket_dir.join("hold.lock");
    let file = std::fs::File::create(&lock)
        .map_err(|error| format!("could not open {}: {error}", lock.display()))?;
    match file.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(std::fs::TryLockError::Error(error)) => {
            return Err(format!("could not lock {}: {error}", lock.display()));
        }
    }
    wait_for_the_end(&paths.socket, HOLD_LOOK);
    Ok(())
}

fn wait_for_the_end(socket: &Path, look: Duration) {
    let mut missed = 0;
    while missed < HOLD_MISSES {
        std::thread::sleep(look);
        missed = match UnixStream::connect(socket) {
            Ok(_) => 0,
            Err(_) => missed + 1,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hold_ends_once_the_daemon_is_gone() {
        let dir = std::env::temp_dir().join(format!("collide-hold-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("s");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let held = {
            let socket = socket.clone();
            std::thread::spawn(move || wait_for_the_end(&socket, Duration::from_millis(20)))
        };
        std::thread::sleep(Duration::from_millis(300));
        assert!(!held.is_finished(), "the daemon answers");
        drop(listener);
        held.join().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
