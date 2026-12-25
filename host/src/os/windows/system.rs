//! What [`crate::sysproc`] asks about other processes, on Windows.
//!
//! A uid is a number the daemon compares and nothing else, so here it is one: the last part of the user's own SID for a
//! process of the same user, and [`OTHER_UID`] for any other. A process's id for good is the time it was made, which
//! with the pid names one process. The parent's is only given while the parent is there and is older than the child:
//! Windows keeps the pid of a parent that has gone, and may give that pid to another process.

use super::net::UnixStream;
use super::process::ticks;
use crate::sysproc::ProcRecord;
use std::collections::BTreeMap;
use std::ffi::{OsString, c_void};
use std::io;
use std::net::IpAddr;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::PathBuf;
use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows_sys::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_FILES, ERROR_NOT_FOUND, FILETIME, HANDLE, NO_ERROR,
    SYSTEMTIME,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows_sys::Win32::Security::{TOKEN_DUPLICATE, TOKEN_QUERY};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::Power::{
    GetSystemPowerStatus, PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired,
    PowerSetRequest, SYSTEM_POWER_STATUS,
};
use windows_sys::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken,
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, PROCESS_BASIC_INFORMATION, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ, QueryFullProcessImageNameW, REASON_CONTEXT,
    REASON_CONTEXT_0,
};
use windows_sys::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
};
use windows_sys::Win32::System::WindowsProgramming::{
    QueryInterruptTimePrecise, QueryUnbiasedInterruptTimePrecise,
};

/// The uid of a process of another user, or of one whose user cannot be read. It is not a uid a user has.
pub const OTHER_UID: u32 = u32::MAX - 1;

/// Makes an owned handle of what a call returned.
pub(super) struct Handle;

impl Handle {
    /// # Safety
    /// `raw` is what a system call just returned: null or -1 for a failure, else an open handle that nothing owns.
    pub(super) unsafe fn from_call(raw: HANDLE) -> io::Result<OwnedHandle> {
        if raw.is_null() || raw as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the handle is open and unowned (the caller's).
        Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
    }
}

/// Opens `pid` with `rights`.
pub(super) fn open(pid: u32, rights: u32) -> io::Result<OwnedHandle> {
    // SAFETY: the call takes plain values, and its handle is owned at once.
    unsafe { Handle::from_call(OpenProcess(rights, 0, pid)) }
}

fn look(pid: u32) -> Option<OwnedHandle> {
    open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()
}

fn uid_of_sid(sid: &str) -> u32 {
    let own = super::fs::own_sid();
    if own.is_empty() || sid != own {
        return OTHER_UID;
    }
    own.rsplit('-')
        .next()
        .and_then(|last| last.parse().ok())
        .filter(|&uid| uid < OTHER_UID)
        .unwrap_or(crate::sysproc::NO_UID)
}

pub fn daemon_uid() -> u32 {
    uid_of_sid(super::fs::own_sid())
}

pub fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    let process = open(peer_pid(stream)?, PROCESS_QUERY_LIMITED_INFORMATION)
        // The process that connected has ended, which Unix gives as "not connected".
        .map_err(|error| {
            if super::process::is_gone(&error) {
                io::Error::from(io::ErrorKind::NotConnected)
            } else {
                error
            }
        })?;
    super::fs::user_sid_of(process.as_raw_handle()).map(|sid| uid_of_sid(&sid))
}

pub fn peer_pid(stream: &UnixStream) -> io::Result<u32> {
    match stream.peer_pid()? {
        0 => Err(io::Error::from(io::ErrorKind::NotConnected)),
        pid => Ok(pid),
    }
}

/// When a process was made and when it ended (0 while it runs), as the system's 100 ns ticks.
fn times(process: &OwnedHandle) -> Option<(u64, u64)> {
    let mut times = [FILETIME::default(); 4];
    let [made, ended, system, user] = &mut times;
    // SAFETY: the handle is open and the four times are writable for the call.
    let ok = unsafe { GetProcessTimes(process.as_raw_handle(), made, ended, system, user) };
    (ok != 0).then(|| (ticks(times[0]), ticks(times[1])))
}

/// The microseconds from 1970 to a time in ticks from 1601.
fn unix_us(ticks: u64) -> u64 {
    (ticks / 10).saturating_sub(11_644_473_600_000_000)
}

fn basic_information(process: &OwnedHandle) -> Option<PROCESS_BASIC_INFORMATION> {
    // SAFETY: zeroed is a valid value, it is writable for the size given, and the handle is open.
    unsafe {
        let mut found: PROCESS_BASIC_INFORMATION = std::mem::zeroed();
        let status = NtQueryInformationProcess(
            process.as_raw_handle(),
            ProcessBasicInformation,
            (&raw mut found).cast(),
            size_of_val(&found) as u32,
            std::ptr::null_mut(),
        );
        (status >= 0).then_some(found)
    }
}

/// The parent of a process and the time the parent was made, while it is the parent and not a later process that was
/// given its pid.
fn parent_of(process: &OwnedHandle, made: u64) -> Option<(u32, u64)> {
    let parent = u32::try_from(basic_information(process)?.InheritedFromUniqueProcessId).ok()?;
    let parent_made = times(&look(parent)?)?.0;
    (parent_made <= made).then_some((parent, parent_made))
}

pub fn parent_pid(pid: u32) -> Option<u32> {
    let process = look(pid)?;
    let parent = parent_of(&process, times(&process)?.0)?.0;
    (parent != 0 && parent != pid).then_some(parent)
}

/// Windows has no stopped state that a person's shell or a signal puts a process in.
pub fn is_stopped(pid: u32) -> Option<bool> {
    look(pid).map(|_| false)
}

/// A process that ended is still found while something holds a handle to it, as a zombie is on Unix.
pub fn is_zombie(pid: u32) -> Option<bool> {
    Some(times(&look(pid)?)?.1 != 0)
}

pub fn start_time_us(pid: u32) -> Option<u64> {
    Some(unix_us(times(&look(pid)?)?.0))
}

pub fn record_of(pid: u32) -> Option<ProcRecord> {
    // One handle for the whole look, so it is all of one process.
    let process = look(pid)?;
    let (made, ended) = times(&process)?;
    let (parent, parent_unique_id) = parent_of(&process, made).unwrap_or((0, 0));
    Some(ProcRecord {
        pid,
        parent,
        uid: super::fs::user_sid_of(process.as_raw_handle())
            .map_or(OTHER_UID, |sid| uid_of_sid(&sid)),
        unique_id: made,
        parent_unique_id,
        started_us: unix_us(made),
        started_wall_us: unix_us(made),
        zombie: ended != 0,
    })
}

pub fn all_pids() -> io::Result<Vec<u32>> {
    // SAFETY: the call takes plain values, and its handle is owned at once.
    let snapshot = unsafe { Handle::from_call(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)) }?;
    // SAFETY: zeroed is a valid value, and the size is set as the call asks.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut pids = Vec::new();
    // SAFETY: the snapshot is open and `entry` is writable for each call.
    let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while more != 0 {
        if entry.th32ProcessID != 0 {
            pids.push(entry.th32ProcessID);
        }
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
        Ok(pids)
    } else {
        Err(error)
    }
}

pub fn executable_of(pid: u32) -> Option<PathBuf> {
    let process = look(pid)?;
    let mut buffer = vec![0u16; 32_768];
    let mut len = buffer.len() as u32;
    // SAFETY: the buffer is writable for the length given, which the call replaces with the length it wrote.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            process.as_raw_handle(),
            PROCESS_NAME_WIN32,
            buffer.as_mut_ptr(),
            &mut len,
        )
    };
    if ok == 0 {
        return None;
    }
    let path = PathBuf::from(OsString::from_wide(&buffer[..len as usize]));
    // The form that `os::fs::canonicalize` gives, which is what it is compared with.
    Some(super::fs::canonicalize(&path).unwrap_or(path))
}

/// Offsets in a 64-bit process of what `winternl.h` leaves out: the parameters in the environment block of a process,
/// and in those the variables and their size in bytes. They are the same in every Windows 10 and 11.
#[cfg(target_pointer_width = "64")]
mod offsets {
    pub const PEB_PARAMETERS: usize = 0x20;
    pub const PARAMETERS_ENVIRONMENT: usize = 0x80;
    pub const PARAMETERS_ENVIRONMENT_SIZE: usize = 0x3F0;
}

/// The most of an environment that is read. Windows sets no limit; a variable is at most 32,767 characters.
const ENVIRONMENT_CAP: usize = 4 * 1024 * 1024;

fn read_memory(process: &OwnedHandle, at: usize, into: &mut [u8]) -> Option<()> {
    let mut read = 0usize;
    // SAFETY: the buffer is writable for its length. The address is in the other process, and one that is not there
    // only makes the call fail.
    let ok = unsafe {
        ReadProcessMemory(
            process.as_raw_handle(),
            at as *const c_void,
            into.as_mut_ptr().cast(),
            into.len(),
            &mut read,
        )
    };
    (ok != 0 && read == into.len()).then_some(())
}

fn read_word(process: &OwnedHandle, at: usize) -> Option<usize> {
    let mut word = [0u8; size_of::<usize>()];
    read_memory(process, at, &mut word)?;
    Some(usize::from_ne_bytes(word))
}

/// The environment of `pid`, in the shape `sysctl(KERN_PROCARGS2)` has on macOS with one empty-looking argument, which
/// is what [`crate::sysproc::env_vars_in`] reads.
pub fn procargs(pid: u32) -> Option<Vec<u8>> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ).ok()?;
    let peb = basic_information(&process)?.PebBaseAddress as usize;
    let parameters = read_word(&process, peb.checked_add(offsets::PEB_PARAMETERS)?)?;
    let environment = read_word(
        &process,
        parameters.checked_add(offsets::PARAMETERS_ENVIRONMENT)?,
    )?;
    let size = read_word(
        &process,
        parameters.checked_add(offsets::PARAMETERS_ENVIRONMENT_SIZE)?,
    )?;
    if environment == 0 || size > ENVIRONMENT_CAP {
        return None;
    }
    let mut bytes = vec![0u8; size & !1];
    read_memory(&process, environment, &mut bytes)?;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_ne_bytes(*pair))
        .collect();
    let mut buffer = 1i32.to_ne_bytes().to_vec();
    buffer.extend_from_slice(b"-\0-\0");
    for entry in units.split(|&unit| unit == 0) {
        if entry.is_empty() {
            break;
        }
        buffer.extend_from_slice(String::from_utf16_lossy(entry).as_bytes());
        buffer.push(0);
    }
    buffer.push(0);
    Some(buffer)
}

/// Nanoseconds since the machine started, without the time it slept.
pub fn awake_nanos() -> u64 {
    let mut ticks = 0u64;
    // SAFETY: the call writes one `u64` through the pointer, which is to a value that lives for the call.
    unsafe { QueryUnbiasedInterruptTimePrecise(&mut ticks) };
    ticks.saturating_mul(100)
}

/// Nanoseconds since the machine started, with the time it slept.
pub fn continuous_nanos() -> u64 {
    let mut ticks = 0u64;
    // SAFETY: as in `awake_nanos`.
    unsafe { QueryInterruptTimePrecise(&mut ticks) };
    ticks.saturating_mul(100)
}

/// How many seconds east of UTC the machine's time zone is at `wall_nanos` since 1970, with the summer time of that
/// date; 0 when it cannot be read.
pub fn local_utc_offset_secs(wall_nanos: u64) -> i64 {
    let utc = (wall_nanos / 100).saturating_add(116_444_736_000_000_000);
    let time = FILETIME {
        dwLowDateTime: utc as u32,
        dwHighDateTime: (utc >> 32) as u32,
    };
    let (mut at, mut there) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut local = FILETIME::default();
    // SAFETY: every pointer is to a value that lives for the call; a null zone is the machine's own.
    let ok = unsafe {
        FileTimeToSystemTime(&time, &mut at) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &at, &mut there) != 0
            && SystemTimeToFileTime(&there, &mut local) != 0
    };
    if !ok {
        return 0;
    }
    // Both to the millisecond, which is what a `SYSTEMTIME` holds.
    (ticks(local) as i64 / 10_000 - utc as i64 / 10_000) / 1000
}

/// The variables a new program of the person would start with: `own` (this process's), with each value that the system
/// has changed since, and the folders its `PATH` has gained at the end of `own`'s. `own` stays first there, because a
/// person who starts the daemon from a terminal has set that terminal up.
pub fn user_environment(own: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut env = own.clone();
    for (name, value) in registry_environment().unwrap_or_default() {
        if name.eq_ignore_ascii_case("PATH") {
            let path = env.entry("PATH".to_string()).or_default();
            let known: Vec<PathBuf> = std::env::split_paths(path.as_str()).collect();
            for folder in std::env::split_paths(&value) {
                if !folder.as_os_str().is_empty() && !known.contains(&folder) {
                    if !path.is_empty() {
                        path.push(';');
                    }
                    path.push_str(&folder.to_string_lossy());
                }
            }
        } else if !env.keys().any(|known| known.eq_ignore_ascii_case(&name)) {
            env.insert(name, value);
        }
    }
    if !env.contains_key("HOME")
        && let Some(profile) = env.get("USERPROFILE").cloned()
    {
        env.insert("HOME".to_string(), profile);
    }
    env
}

/// The machine's and the user's variables as the registry has them now.
fn registry_environment() -> Option<Vec<(String, String)>> {
    let mut token: HANDLE = std::ptr::null_mut();
    let mut block: *mut c_void = std::ptr::null_mut();
    // SAFETY: both out pointers are live. The block is a list of NUL-terminated strings that ends with an empty one, it
    // is read before it is destroyed, and the token is owned at once.
    unsafe {
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY | TOKEN_DUPLICATE,
            &mut token,
        ) == 0
        {
            return None;
        }
        let token = Handle::from_call(token).ok()?;
        if CreateEnvironmentBlock(&mut block, token.as_raw_handle(), 0) == 0 {
            return None;
        }
        let mut vars = Vec::new();
        let mut at = block.cast::<u16>().cast_const();
        while *at != 0 {
            let len = (0..).take_while(|&i| *at.add(i) != 0).count();
            let entry = String::from_utf16_lossy(std::slice::from_raw_parts(at, len));
            if let Some((name, value)) = entry.split_once('=')
                && !name.is_empty()
            {
                vars.push((name.to_string(), value.to_string()));
            }
            at = at.add(len + 1);
        }
        DestroyEnvironmentBlock(block);
        Some(vars)
    }
}

/// The TCP ports `pid` listens on, each with its address, from the system's own table.
pub fn listening_ports(pid: u32) -> io::Result<Vec<(IpAddr, u16)>> {
    let mut found = Vec::new();
    // SAFETY: the table that `tcp_table` returns starts with a `MIB_TCPTABLE_OWNER_PID`, whose count says how many rows
    // follow, and is aligned for it.
    unsafe {
        let table = tcp_table(AF_INET)?;
        let table = table.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
        let rows = (&raw const (*table).table).cast::<MIB_TCPROW_OWNER_PID>();
        for i in 0..(*table).dwNumEntries as usize {
            let row = &*rows.add(i);
            if row.dwOwningPid == pid {
                let address = IpAddr::from(row.dwLocalAddr.to_ne_bytes());
                found.push((address, u16::from_be(row.dwLocalPort as u16)));
            }
        }
    }
    // SAFETY: as above, with the table for IPv6.
    unsafe {
        let table = tcp_table(AF_INET6)?;
        let table = table.as_ptr().cast::<MIB_TCP6TABLE_OWNER_PID>();
        let rows = (&raw const (*table).table).cast::<MIB_TCP6ROW_OWNER_PID>();
        for i in 0..(*table).dwNumEntries as usize {
            let row = &*rows.add(i);
            if row.dwOwningPid == pid {
                let address = IpAddr::from(row.ucLocalAddr);
                found.push((address, u16::from_be(row.dwLocalPort as u16)));
            }
        }
    }
    Ok(found)
}

/// The table of listening TCP sockets with their owners, for one address family.
fn tcp_table(family: u16) -> io::Result<Vec<u64>> {
    let mut size = 0u32;
    let mut table: Vec<u64> = Vec::new();
    // The table can grow between the call that says its size and the one that fills it.
    for _ in 0..8 {
        // SAFETY: the buffer is writable for the size given; an empty one only asks for the size.
        let status = unsafe {
            GetExtendedTcpTable(
                table.as_mut_ptr().cast(),
                &mut size,
                0,
                u32::from(family),
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        match status {
            NO_ERROR if !table.is_empty() => return Ok(table),
            NO_ERROR | ERROR_INSUFFICIENT_BUFFER => {
                size += 1024;
                table = vec![0; (size as usize).div_ceil(8)];
            }
            code => return Err(io::Error::from_raw_os_error(code as i32)),
        }
    }
    Err(io::Error::other("the table of sockets kept growing"))
}

/// Whether the machine runs on its battery and the charge in percent; `None` for one with no battery.
pub fn battery() -> Option<(bool, u8)> {
    // SAFETY: zeroed is a valid value (integers only) and writable for the call.
    unsafe {
        let mut status: SYSTEM_POWER_STATUS = std::mem::zeroed();
        // Bit 7 of the flag is "no battery"; 255 is "not known".
        (GetSystemPowerStatus(&mut status) != 0
            && status.BatteryFlag & 128 == 0
            && status.BatteryLifePercent <= 100)
            .then_some((status.ACLineStatus == 0, status.BatteryLifePercent))
    }
}

/// A request that the system does not sleep, held until it is dropped. The display may go off.
pub struct StayAwake(OwnedHandle);

impl StayAwake {
    pub fn new(reason: &str) -> io::Result<StayAwake> {
        let mut text = super::wide(reason);
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: text.as_mut_ptr(),
            },
        };
        // SAFETY: the context and its NUL-terminated text live for the call, and the handle is owned at once.
        let request = unsafe { Handle::from_call(PowerCreateRequest(&context)) }?;
        // SAFETY: the handle is open.
        if unsafe { PowerSetRequest(request.as_raw_handle(), PowerRequestSystemRequired) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(StayAwake(request))
    }
}

impl Drop for StayAwake {
    fn drop(&mut self) {
        // SAFETY: the handle is open and holds the one request that was set.
        unsafe { PowerClearRequest(self.0.as_raw_handle(), PowerRequestSystemRequired) };
    }
}

/// A secret in the person's Credential Manager, under `target`: `None` when it is not there.
pub fn read_credential(target: &str) -> io::Result<Option<Vec<u8>>> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: the name is NUL-terminated. On success `found` points at one credential whose blob is of the size it says;
    // it is copied and then freed once.
    unsafe {
        if CredReadW(
            super::wide(target).as_ptr(),
            CRED_TYPE_GENERIC,
            0,
            &mut found,
        ) == 0
        {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
                Ok(None)
            } else {
                Err(error)
            };
        }
        let size = (*found).CredentialBlobSize as usize;
        let secret = if size == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts((*found).CredentialBlob, size).to_vec()
        };
        CredFree(found.cast());
        Ok(Some(secret))
    }
}

/// Keeps `secret` under `target`, for this user on this machine, in place of what was there.
pub fn write_credential(target: &str, secret: &[u8]) -> io::Result<()> {
    let mut name = super::wide(target);
    let mut user = super::wide("collide");
    let mut blob = secret.to_vec();
    // SAFETY: zeroed is a valid value, and every pointer in it is to memory that lives for the call, which copies it.
    unsafe {
        let mut credential: CREDENTIALW = std::mem::zeroed();
        credential.Type = CRED_TYPE_GENERIC;
        credential.TargetName = name.as_mut_ptr();
        credential.UserName = user.as_mut_ptr();
        credential.CredentialBlob = blob.as_mut_ptr();
        credential.CredentialBlobSize = u32::try_from(blob.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "the secret is too long"))?;
        credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
        if CredWriteW(&credential, 0) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Removes what is under `target`, if anything is.
pub fn delete_credential(target: &str) -> io::Result<()> {
    // SAFETY: the name is NUL-terminated.
    if unsafe { CredDeleteW(super::wide(target).as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_NOT_FOUND as i32) {
            return Err(error);
        }
    }
    Ok(())
}
