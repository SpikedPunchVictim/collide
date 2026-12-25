//! [`crate::os`] on Windows 10 1803 and later.

pub mod fs;
pub mod net;
pub mod process;
pub mod pty;
pub mod system;

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
};
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;

pub fn init() {
    if std::env::var_os("HOME").is_none_or(|home| home.is_empty())
        && let Some(profile) = std::env::var_os("USERPROFILE")
    {
        // SAFETY: `init` is called first in `main`, before there is a second thread.
        unsafe { std::env::set_var("HOME", profile) };
    }
    // Without it Winsock does not load: a caller that cleared the environment left a program that has no socket.
    if std::env::var_os("SystemRoot").is_none()
        && let Some(folder) = windows_folder()
    {
        // SAFETY: as above.
        unsafe { std::env::set_var("SystemRoot", folder) };
    }
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: both calls take plain values, and a handle that is null or invalid only makes the second one fail.
        // `Command` makes an inheritable copy of its own when a child is to share one of these.
        unsafe { SetHandleInformation(GetStdHandle(which), HANDLE_FLAG_INHERIT, 0) };
    }
}

/// The folder of Windows itself (`C:\Windows`).
fn windows_folder() -> Option<OsString> {
    let mut buffer = [0u16; 260];
    // SAFETY: the buffer is that many writable units.
    let len = unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    buffer
        .get(..len as usize)
        .filter(|folder| !folder.is_empty())
        .map(OsString::from_wide)
}

pub fn random_bytes(bytes: &mut [u8]) -> io::Result<()> {
    let len = u32::try_from(bytes.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too many bytes"))?;
    // SAFETY: the buffer is `len` writable bytes for the call; a null algorithm goes with the flag that is given.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            len,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "BCryptGenRandom gave status {status:#x}"
        )))
    }
}

/// The endings a program can be started with, in the order the system's own shell tries them.
const PROGRAM_ENDINGS: [&str; 4] = ["com", "exe", "bat", "cmd"];

/// The file of the plain name comes first, except a script that has only a batch file beside it: npm puts one for a Unix
/// shell beside `claude.cmd`, and the system cannot start it.
pub fn program_in(dir: &Path, name: &OsStr) -> Option<PathBuf> {
    let plain = dir.join(name);
    let with_ending = PROGRAM_ENDINGS.iter().find_map(|ending| {
        let mut with_ending = OsString::from(name);
        with_ending.push(".");
        with_ending.push(ending);
        let path = dir.join(with_ending);
        path.is_file().then_some(path)
    });
    let batch = |path: &PathBuf| {
        path.extension()
            .is_some_and(|ending| ending == "bat" || ending == "cmd")
    };
    if plain.is_file() && fs::is_executable_file(&plain) && !with_ending.as_ref().is_some_and(batch)
    {
        return Some(plain);
    }
    with_ending
}

/// `text` as UTF-16 with a NUL at the end.
fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}
