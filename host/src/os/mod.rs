//! Where the systems differ, in one place: files and their privacy, stream sockets, processes and their groups, the
//! terminal of an interactive agent, and the environment. The rest of the crate calls these names and holds no Windows
//! code of its own.
//!
//! On macOS and Linux the names are `std`'s Unix ones or a few lines over `libc`. On Windows:
//!
//! | here | Unix | Windows |
//! |---|---|---|
//! | [`fs`] | modes, `symlink` | access lists, junctions; a mode is only the read-only flag |
//! | [`net`] | `std`'s Unix sockets | `AF_UNIX` sockets, which Windows 10 1803 and later have |
//! | [`process`] | sessions, process groups, signals | Job Objects, and `TerminateProcess` with a code that names the signal |
//! | [`pty`] | `openpty` | ConPTY |

#[cfg(unix)]
#[path = "unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod imp;

#[cfg(windows)]
pub use imp::system;
pub use imp::{fs, net, process, pty};

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// What every program of Collide does first, before it starts a thread. On Windows it sets `HOME` from `USERPROFILE`
/// when it is missing, because `HOME` is the name the crate reads everywhere, sets `SystemRoot`, without which there are
/// no sockets, and keeps this process's own standard
/// handles from being inherited by a daemon it starts, which would hold a caller's pipe open for ever.
pub fn init() {
    imp::init();
}

/// Fills `bytes` from the system's random source.
pub fn random_bytes(bytes: &mut [u8]) -> io::Result<()> {
    imp::random_bytes(bytes)
}

/// The file name of the program `name`: `name.exe` on Windows, `name` elsewhere.
pub fn exe_name(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// The program `name` in the folder `dir`: an executable file of that name, and on Windows one with an ending that
/// can be started (`.exe`, `.com`, `.cmd`, `.bat`).
pub fn program_in(dir: &Path, name: impl AsRef<OsStr>) -> Option<PathBuf> {
    imp::program_in(dir, name.as_ref())
}
