//! Files on Windows. A Unix mode has no equal here, so the two things the crate uses it for are done apart: a mode with
//! nothing for others is an access list of the user, the system and the administrators, and a mode with no write bit is
//! the read-only flag.

use super::wide;
use std::ffi::c_void;
use std::fs::{DirBuilder, File, Metadata, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_CANT_ACCESS_FILE, ERROR_LOCK_VIOLATION,
    ERROR_PRIVILEGE_NOT_HELD, ERROR_SHARING_VIOLATION, HANDLE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, GetAce, GetSecurityDescriptorDacl,
    GetTokenInformation, INHERIT_ONLY_ACE, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED, GetCompressedFileSizeW,
    GetDiskFreeSpaceExW, GetFileInformationByHandle, GetFinalPathNameByHandleW,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, SetStdHandle};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
use windows_sys::Win32::System::SystemServices::{
    ACCESS_ALLOWED_ACE_TYPE, IO_REPARSE_TAG_MOUNT_POINT,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// [`std::os::unix::fs::DirBuilderExt`]'s name for a mode that is not used: a new folder takes the access list of the
/// folder it is made in. [`set_mode`] makes one private.
pub trait DirBuilderExt {
    fn mode(&mut self, mode: u32) -> &mut Self;
}

impl DirBuilderExt for DirBuilder {
    fn mode(&mut self, _mode: u32) -> &mut Self {
        self
    }
}

/// As [`DirBuilderExt`], for a new file.
pub trait OpenOptionsExt {
    fn mode(&mut self, mode: u32) -> &mut Self;
}

impl OpenOptionsExt for OpenOptions {
    fn mode(&mut self, _mode: u32) -> &mut Self {
        self
    }
}

/// `path` with its links resolved, in the ordinary form where it has one: Git, Node and `cmd` do not take `\\?\C:\x`.
///
/// The system does not open a socket's file by its path (`ERROR_CANT_ACCESS_FILE`), so of one the folder is resolved.
pub fn canonicalize(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    let path = path.as_ref();
    match (dunce::canonicalize(path), path.parent(), path.file_name()) {
        (Err(error), Some(folder), Some(name))
            if error.raw_os_error() == Some(ERROR_CANT_ACCESS_FILE as i32)
                && std::fs::symlink_metadata(path).is_ok_and(|meta| is_socket(&meta)) =>
        {
            Ok(dunce::canonicalize(folder)?.join(name))
        }
        (found, ..) => found,
    }
}

/// `path` as the bytes a file keeps it in: UTF-8.
pub fn path_bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_encoded_bytes()
}

/// The path that [`path_bytes`] gave as `bytes`; `None` when they are not UTF-8.
pub fn path_from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

/// Whether the text `path` is an absolute path: one with a drive or a share, or one from `/`, which a program made for
/// Unix may write.
pub fn is_rooted(path: &str) -> bool {
    path.starts_with('/') || Path::new(path).is_absolute()
}

/// What `mode` means here: a folder or file with nothing for others becomes private, and a file with no write bit for
/// its owner becomes read-only.
pub fn set_mode(path: impl AsRef<Path>, mode: u32) -> io::Result<()> {
    let path = path.as_ref();
    let meta = std::fs::metadata(path)?;
    if meta.is_file() {
        let mut permissions = meta.permissions();
        let read_only = mode & 0o200 == 0;
        if permissions.readonly() != read_only {
            permissions.set_readonly(read_only);
            std::fs::set_permissions(path, permissions)?;
        }
    }
    if mode & 0o077 == 0 {
        make_private(path)?;
    }
    Ok(())
}

/// [`set_mode`] for a file that is open.
pub fn set_file_mode(file: &File, mode: u32) -> io::Result<()> {
    set_mode(path_of(file)?, mode)
}

fn path_of(file: &File) -> io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut buffer = vec![0u16; 1024];
    loop {
        // SAFETY: the buffer is writable for the length that is given, and the handle is open.
        let len = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                FILE_NAME_NORMALIZED,
            )
        } as usize;
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        if len < buffer.len() {
            return Ok(PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len])));
        }
        buffer.resize(len + 1, 0);
    }
}

/// Memory that a system call gave with `LocalAlloc`.
struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: the pointer came from a call that says to free it with `LocalFree`, once.
        unsafe { LocalFree(self.0) };
    }
}

fn win32(code: u32) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

/// The text form (`S-1-5-…`) of a SID.
///
/// # Safety
/// `sid` points at a valid SID.
unsafe fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: `sid` is valid (the caller's), and `text` is written with a pointer that `Local` frees.
    unsafe {
        if ConvertSidToStringSidW(sid, &mut text) == 0 {
            return Err(io::Error::last_os_error());
        }
        let _free = Local(text.cast());
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        Ok(String::from_utf16_lossy(std::slice::from_raw_parts(
            text, len,
        )))
    }
}

/// The SID of the user a process runs as.
pub(super) fn user_sid_of(process: HANDLE) -> io::Result<String> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: `token` is written on success, and closed below.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // A `TOKEN_USER` and the SID it points at, in 8-byte units so that it is aligned.
    let mut buffer = [0u64; 32];
    let mut len = 0u32;
    // SAFETY: the buffer is writable for the size given, and `TokenUser` fills it with a `TOKEN_USER` whose SID points
    // into the same buffer, which outlives the read of it.
    unsafe {
        let ok = GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &mut len,
        );
        let error = io::Error::last_os_error();
        CloseHandle(token);
        if ok == 0 {
            return Err(error);
        }
        sid_text((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

/// The SID of the user this process runs as.
pub(super) fn own_sid() -> &'static str {
    static OWN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    // SAFETY: the pseudo-handle of this process is always valid.
    OWN.get_or_init(|| user_sid_of(unsafe { GetCurrentProcess() }).unwrap_or_default())
}

const SYSTEM_SID: &str = "S-1-5-18";
const ADMINISTRATORS_SID: &str = "S-1-5-32-544";

/// Replaces the access list of `path`: the user, the system and the administrators, and nobody else. What is made in a
/// folder later takes the same list.
fn make_private(path: &Path) -> io::Result<()> {
    let own = own_sid();
    if own.is_empty() {
        return Err(io::Error::other("the user of this process is not known"));
    }
    let inherit = if path.is_dir() { "OICI" } else { "" };
    let sddl = wide(format!(
        "D:P(A;{inherit};FA;;;{own})(A;{inherit};FA;;;SY)(A;{inherit};FA;;;BA)"
    ));
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: the text is NUL-terminated, `descriptor` is freed by `Local`, and the list that is read out of it is used
    // while it lives.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _free = Local(descriptor);
        let (mut present, mut defaulted) = (0, 0);
        let mut list: *mut ACL = std::ptr::null_mut();
        if GetSecurityDescriptorDacl(descriptor, &mut present, &mut list, &mut defaulted) == 0 {
            return Err(io::Error::last_os_error());
        }
        win32(SetNamedSecurityInfoW(
            wide(path).as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            list,
            std::ptr::null(),
        ))
    }
}

/// The owner and the mode of `path`, read from its access list. The owner is [`super::system::daemon_uid`] when it is
/// this user, the system or the administrators (who own what an elevated process of the user makes). The mode is
/// `0700` for a folder and `0600` for a file when nobody else is let in, and has the bits for others when somebody is.
pub fn owner_and_mode(path: &Path, meta: &Metadata) -> io::Result<(u32, u32)> {
    let mut owner: PSID = std::ptr::null_mut();
    let mut list: *mut ACL = std::ptr::null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    let own = own_sid();
    let trusted = |sid: &str| sid == own || sid == SYSTEM_SID || sid == ADMINISTRATORS_SID;
    // SAFETY: the path is NUL-terminated and the out pointers are live. `owner` and `list` point into `descriptor`,
    // which `Local` frees after the last use.
    let (owner, others) = unsafe {
        win32(GetNamedSecurityInfoW(
            wide(path).as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            &mut list,
            std::ptr::null_mut(),
            &mut descriptor,
        ))?;
        let _free = Local(descriptor);
        (sid_text(owner)?, lets_others_in(list, &trusted)?)
    };
    let uid = if trusted(&owner) {
        super::system::daemon_uid()
    } else {
        super::system::OTHER_UID
    };
    let mode = match (meta.is_dir(), others) {
        (true, false) => 0o700,
        (true, true) => 0o755,
        (false, false) => 0o600,
        (false, true) => 0o644,
    };
    Ok((uid, mode))
}

/// Whether an access list lets in anyone `trusted` does not name. A file with no list at all is open to everyone.
///
/// # Safety
/// `list` is null or points at a valid ACL.
unsafe fn lets_others_in(list: *const ACL, trusted: &dyn Fn(&str) -> bool) -> io::Result<bool> {
    if list.is_null() {
        return Ok(true);
    }
    // SAFETY: the list is valid (the caller's), each index is below its count, and an allow entry has its SID at
    // `SidStart`.
    unsafe {
        for index in 0..u32::from((*list).AceCount) {
            let mut entry: *mut c_void = std::ptr::null_mut();
            if GetAce(list, index, &mut entry) == 0 {
                return Err(io::Error::last_os_error());
            }
            let entry = entry.cast::<ACCESS_ALLOWED_ACE>();
            if u32::from((*entry).Header.AceType) != ACCESS_ALLOWED_ACE_TYPE
                || u32::from((*entry).Header.AceFlags) & INHERIT_ONLY_ACE != 0
            {
                continue;
            }
            let sid = sid_text((&raw mut (*entry).SidStart).cast())?;
            // `S-1-3-4` is the owner. `S-1-15-…` narrows what a sandboxed app of the same user may do, and lets in no
            // other user.
            if !trusted(&sid) && sid != "S-1-3-4" && !sid.starts_with("S-1-15-") {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether `meta` (of the path itself, no link followed) can be a socket's. A socket is a reparse point that is neither
/// a file, a folder nor a link.
pub fn is_socket(meta: &Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        && !meta.is_symlink()
        && !meta.is_dir()
}

/// Whether `path` is a file with an ending the system starts, or names one without its `.exe`, which a start of `path`
/// finds.
pub fn is_executable_file(path: &Path) -> bool {
    let mut with_ending = path.as_os_str().to_owned();
    with_ending.push(".exe");
    if Path::new(&with_ending).is_file() {
        return true;
    }
    path.extension()
        .and_then(|ending| ending.to_str())
        .is_some_and(|ending| {
            super::PROGRAM_ENDINGS
                .iter()
                .any(|known| ending.eq_ignore_ascii_case(known))
        })
        && path.is_file()
}

/// Whether a pack's file is one to run. Windows keeps no such bit, so none is.
pub fn has_executable_bit(_meta: &Metadata) -> bool {
    false
}

fn information(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    // SAFETY: zeroed is a valid value (integers only), and it is writable for the call.
    unsafe {
        let mut found: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(file.as_raw_handle(), &mut found) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(found)
    }
}

fn identity(found: &BY_HANDLE_FILE_INFORMATION) -> (u64, u64) {
    let file = (u64::from(found.nFileIndexHigh) << 32) | u64::from(found.nFileIndexLow);
    (u64::from(found.dwVolumeSerialNumber), file)
}

/// Opens `path` itself to look at it, a link or a folder too.
fn open_to_look(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

/// The volume and the file number of a file that has more than one name; `None` for a file with one.
pub fn shared_identity(path: &Path, meta: &Metadata) -> Option<(u64, u64)> {
    if !meta.is_file() {
        return None;
    }
    let found = information(&open_to_look(path).ok()?).ok()?;
    (found.nNumberOfLinks > 1).then(|| identity(&found))
}

/// The bytes `path` takes on the disk.
pub fn allocated_bytes(path: &Path, meta: &Metadata) -> u64 {
    if !meta.is_file() {
        return 0;
    }
    let mut high = 0u32;
    // SAFETY: the path is NUL-terminated and `high` is writable for the call.
    let low = unsafe { GetCompressedFileSizeW(wide(path).as_ptr(), &mut high) };
    if low == u32::MAX && io::Error::last_os_error().raw_os_error() != Some(0) {
        return meta.len();
    }
    (u64::from(high) << 32) | u64::from(low)
}

/// The bytes an ordinary user can still write on the volume of `path`, which exists.
pub fn free_bytes(path: &Path) -> io::Result<u64> {
    let mut free = 0u64;
    // SAFETY: the path is NUL-terminated and `free` is writable for the call; the other two answers are not asked for.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide(path).as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(free)
    }
}

/// Makes `link` name `original`. A folder that may not be linked (a symbolic link needs Developer Mode or an
/// administrator) gets a junction, and a file a hard link or, on another volume, a copy.
pub fn symlink(original: impl AsRef<Path>, link: impl AsRef<Path>) -> io::Result<()> {
    let (original, link) = (original.as_ref(), link.as_ref());
    let target = link
        .parent()
        .map_or_else(|| original.to_path_buf(), |dir| dir.join(original));
    let is_dir = target.is_dir();
    let made = if is_dir {
        std::os::windows::fs::symlink_dir(original, link)
    } else {
        std::os::windows::fs::symlink_file(original, link)
    };
    match made {
        Err(error) if error.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD as i32) => {
            if is_dir {
                junction(&std::path::absolute(&target)?, link)
            } else {
                std::fs::hard_link(&target, link)
                    .or_else(|_| std::fs::copy(&target, link).map(|_| ()))
            }
        }
        made => made,
    }
}

/// Removes a link that [`symlink`] made, whatever it is a link to.
pub fn remove_link(link: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(link)?;
    // A link to a folder, a junction too, is itself removed as a folder. Its target is not touched.
    if meta.file_attributes() & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY
        != 0
    {
        std::fs::remove_dir(link)
    } else {
        std::fs::remove_file(link)
    }
}

/// Makes `link` a junction to the folder `target`, which is absolute.
fn junction(target: &Path, link: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let target = dunce::simplified(target);
    let shown: Vec<u16> = target
        .as_os_str()
        .encode_wide()
        .map(|unit| {
            if unit == u16::from(b'/') {
                u16::from(b'\\')
            } else {
                unit
            }
        })
        .collect();
    let real: Vec<u16> = r"\??\"
        .encode_utf16()
        .chain(shown.iter().copied())
        .collect();
    let (real_bytes, shown_bytes) = (real.len() * 2, shown.len() * 2);
    // `REPARSE_DATA_BUFFER` with a `MountPointReparseBuffer`: the tag, the length of what follows the first eight
    // bytes, then the two names' offsets and lengths, then the names, each with a NUL.
    let data_len = 8 + real_bytes + 2 + shown_bytes + 2;
    let too_long = |_| io::Error::new(io::ErrorKind::InvalidInput, "the target's path is too long");
    let field = |value: usize| u16::try_from(value).map(u16::to_le_bytes).map_err(too_long);
    let mut data: Vec<u8> = IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes().to_vec();
    data.extend(field(data_len)?);
    data.extend([0, 0]);
    for value in [0, real_bytes, real_bytes + 2, shown_bytes] {
        data.extend(field(value)?);
    }
    for unit in real.iter().chain([&0]).chain(&shown).chain([&0]) {
        data.extend(unit.to_le_bytes());
    }
    std::fs::create_dir(link)?;
    let made = OpenOptions::new()
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(link)
        .and_then(|folder| {
            let mut returned = 0u32;
            // SAFETY: `data` is readable for its length, nothing is written back, and the handle is open.
            let ok = unsafe {
                DeviceIoControl(
                    folder.as_raw_handle(),
                    FSCTL_SET_REPARSE_POINT,
                    data.as_ptr().cast(),
                    data.len() as u32,
                    std::ptr::null_mut(),
                    0,
                    &mut returned,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    if made.is_err() {
        let _ = std::fs::remove_dir(link);
    }
    made
}

/// How long [`rename`] tries when something else holds one of the names: a virus scanner or an indexer looks at a new
/// file for some milliseconds.
const RENAME_WAIT: Duration = Duration::from_millis(1000);

/// `std::fs::rename`, tried again for a moment while another program holds one of the names open.
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    let until = std::time::Instant::now() + RENAME_WAIT;
    let mut pause = Duration::from_millis(2);
    loop {
        let error = match std::fs::rename(from.as_ref(), to.as_ref()) {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        let held = matches!(
            error.raw_os_error().map(|code| code as u32),
            Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
        );
        // A folder at `to` is an answer, not a wait.
        if !held || to.as_ref().is_dir() || std::time::Instant::now() >= until {
            return Err(error);
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(100));
    }
}

/// A rename is on disk without this: NTFS journals it, and a folder cannot be flushed.
pub fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// The folder a long-lived process runs in, so that it holds no other folder.
pub fn root_dir() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:\\"), PathBuf::from)
}

/// A C descriptor. Only standard error's, 2, is known here.
pub type RawFd = i32;

const STDERR: RawFd = 2;

/// Whether descriptor `fd`, which is standard error's, is open on the file at `path`.
pub fn fd_is_file(fd: RawFd, path: &Path) -> bool {
    if fd != STDERR {
        return false;
    }
    // SAFETY: zeroed is a valid value and writable for the call; a handle that is no file only makes the call fail.
    let ours = unsafe {
        let mut found: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(GetStdHandle(STD_ERROR_HANDLE), &mut found) == 0 {
            return false;
        }
        found
    };
    open_to_look(path)
        .and_then(|file| information(&file))
        .is_ok_and(|found| identity(&found) == identity(&ours))
}

/// Points descriptor `fd`, which is standard error's, at `file`.
pub fn redirect_fd(file: &File, fd: RawFd) -> io::Result<()> {
    if fd != STDERR {
        return Err(io::Error::from(io::ErrorKind::Unsupported));
    }
    use std::os::windows::io::IntoRawHandle;
    let handle = file.try_clone()?.into_raw_handle();
    // SAFETY: the handle is open and is given away: standard error owns it from here on. The one that was there is
    // closed after nothing names it any more.
    unsafe {
        let old = GetStdHandle(STD_ERROR_HANDLE);
        if SetStdHandle(STD_ERROR_HANDLE, handle) == 0 {
            let error = io::Error::last_os_error();
            CloseHandle(handle);
            return Err(error);
        }
        CloseHandle(old);
    }
    Ok(())
}
