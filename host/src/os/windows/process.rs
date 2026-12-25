//! Processes on Windows. A Job Object stands for a process group: every process a member starts is a member. A signal
//! that ends a process on Unix ends it here at once, with an exit code that names the signal, so what waits for the
//! process still learns which one it was. No process can handle one.

use super::system::{Handle, open};
use std::collections::BTreeMap;
use std::io;
use std::os::windows::io::{AsRawHandle, BorrowedHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JobObjectBasicAccountingInformation, QueryInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, CREATE_SUSPENDED,
    GetExitCodeProcess, GetProcessTimes, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};

/// The numbers Unix gives these signals.
pub const SIGHUP: i32 = 1;
pub const SIGKILL: i32 = 9;
pub const SIGTERM: i32 = 15;
pub const SIGCONT: i32 = 18;

/// The exit code of a process ended with signal 0 of these; the signal's number is in the low byte. Bit 29 marks a code
/// as an application's own, so the system gives none like it.
const SIGNAL_CODE: u32 = 0xE01D_0000;

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtResumeProcess(process: HANDLE) -> i32;
}

fn last_error() -> io::Error {
    io::Error::last_os_error()
}

/// The signal an exit code names, if it names one.
pub fn signal_in_code(code: u32) -> Option<i32> {
    (code & 0xFFFF_FF00 == SIGNAL_CODE && code & 0xFF != 0).then_some((code & 0xFF) as i32)
}

/// The signal that ended a process, if one did.
pub fn ending_signal(status: &ExitStatus) -> Option<i32> {
    signal_in_code(status.code()? as u32)
}

/// A child with a job of its own. The handles keep its pid from being given to another process.
struct Group {
    process: OwnedHandle,
    job: OwnedHandle,
}

/// The children started with a job, by pid, until [`forget_group`].
static GROUPS: Mutex<BTreeMap<u32, Group>> = Mutex::new(BTreeMap::new());

fn groups() -> MutexGuard<'static, BTreeMap<u32, Group>> {
    GROUPS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Puts a process that was made suspended in a job of its own, lets it run, and keeps both under `pid`.
pub(super) fn start_in_job(pid: u32, process: OwnedHandle) -> io::Result<()> {
    // SAFETY: a job with no name and no attributes; the handle is owned at once.
    let job = unsafe { Handle::from_call(CreateJobObjectW(std::ptr::null(), std::ptr::null())) }?;
    // SAFETY: both handles are open.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) } == 0 {
        return Err(last_error());
    }
    // SAFETY: the handle is open and has every right on the process, which this process made.
    let status = unsafe { NtResumeProcess(process.as_raw_handle()) };
    if status < 0 {
        return Err(io::Error::other(format!(
            "NtResumeProcess gave status {status:#x}"
        )));
    }
    groups().insert(pid, Group { process, job });
    Ok(())
}

fn spawn_in_job(command: &mut Command, flags: u32) -> io::Result<Child> {
    keep_system_env(command);
    let mut child = command.creation_flags(CREATE_SUSPENDED | flags).spawn()?;
    // SAFETY: the child holds the handle open for the borrow.
    let handle = unsafe { BorrowedHandle::borrow_raw(child.as_raw_handle()) }.try_clone_to_owned();
    if let Err(error) = handle.and_then(|process| start_in_job(child.id(), process)) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    Ok(child)
}

/// Starts `command` apart from this process's console, in a job of its own for [`kill_group`].
pub fn spawn_in_session(command: &mut Command) -> io::Result<Child> {
    spawn_in_job(command, CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
}

/// Starts `command` in a job of its own, for [`kill_group`].
pub fn spawn_in_group(command: &mut Command) -> io::Result<Child> {
    spawn_in_job(command, 0)
}

/// Starts `command` apart from this process's console and job, so that it outlives both.
pub fn spawn_detached(command: &mut Command) -> io::Result<Child> {
    keep_system_env(command);
    let flags = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
    match command
        .creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
    {
        // The job this process is in does not let a process leave it.
        Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
            command.creation_flags(flags).spawn()
        }
        started => started,
    }
}

/// Keeps a console program from opening a window when this process has no console of its own (the app).
pub fn without_window(command: &mut Command) -> &mut Command {
    command.creation_flags(CREATE_NO_WINDOW)
}

/// Ends every process in the job of `leader`, which was started with a job and not yet forgotten.
pub fn kill_group(leader: u32) {
    let _ = signal_group(leader, SIGKILL);
}

/// Ends every process in the job of `leader` with a code that names `signal`.
pub fn signal_group(leader: u32, signal: i32) -> io::Result<()> {
    let groups = groups();
    let group = groups.get(&leader).ok_or_else(gone)?;
    if signal == SIGCONT {
        return Ok(());
    }
    // SAFETY: the job's handle is open while the lock is held.
    if unsafe { TerminateJobObject(group.job.as_raw_handle(), SIGNAL_CODE | signal as u32) } == 0 {
        return Err(last_error());
    }
    Ok(())
}

/// Lets go of the job of `leader`. What is still in it runs on, as a Unix group does without its leader.
pub fn forget_group(leader: u32) {
    groups().remove(&leader);
}

fn gone() -> io::Error {
    // What the system says when it is asked to open a pid that no process has.
    io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER as i32)
}

/// Whether `error` of [`send_signal`] says that there is no such process.
pub fn is_gone(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32)
}

/// Ends `pid` with a code that names `signal`. [`SIGCONT`] and 0 end nothing and only say whether it is there.
pub fn send_signal(pid: u32, signal: i32) -> io::Result<()> {
    if pid <= 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("pid {pid}"),
        ));
    }
    let only_look = signal == 0 || signal == SIGCONT;
    let right = if only_look { 0 } else { PROCESS_TERMINATE };
    let process = open(
        pid,
        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | right,
    )?;
    let ended = || {
        // SAFETY: the handle is open.
        unsafe { WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_OBJECT_0 }
    };
    if ended() {
        return Err(gone());
    }
    // SAFETY: the handle is open and has the right to end the process.
    if !only_look
        && unsafe { TerminateProcess(process.as_raw_handle(), SIGNAL_CODE | signal as u32) } == 0
    {
        let error = last_error();
        return Err(if ended() { gone() } else { error });
    }
    Ok(())
}

/// How a process ended and what it used.
pub struct Ended {
    pub code: u32,
    pub cpu_user_us: u64,
    pub cpu_system_us: u64,
    pub max_rss_bytes: u64,
}

/// Waits for `pid` to end. The CPU time is of every process of its job that has ended or runs, or of it alone when it
/// was not started with a job; the largest resident set is its own.
pub fn wait_for_end(pid: u32) -> io::Result<Ended> {
    let kept = groups()
        .get(&pid)
        .map(|group| group.process.try_clone())
        .transpose()?;
    let process = match kept {
        Some(process) => process,
        None => open(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE)?,
    };
    let handle = process.as_raw_handle();
    let mut code = 0u32;
    // SAFETY: the handle is open for both calls and `code` is writable.
    unsafe {
        if WaitForSingleObject(handle, INFINITE) != WAIT_OBJECT_0
            || GetExitCodeProcess(handle, &mut code) == 0
        {
            return Err(last_error());
        }
    }
    let (user, system) = groups()
        .get(&pid)
        .and_then(|group| job_times(&group.job))
        .or_else(|| process_times(handle))
        .unwrap_or_default();
    Ok(Ended {
        code,
        cpu_user_us: user / 10,
        cpu_system_us: system / 10,
        max_rss_bytes: peak_working_set(handle),
    })
}

/// The user and the kernel time of a job, in 100 ns units.
fn job_times(job: &OwnedHandle) -> Option<(u64, u64)> {
    // SAFETY: zeroed is a valid value (integers only), it is writable for the size given, and the handle is open.
    unsafe {
        let mut found: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
        let ok = QueryInformationJobObject(
            job.as_raw_handle(),
            JobObjectBasicAccountingInformation,
            (&raw mut found).cast(),
            size_of_val(&found) as u32,
            std::ptr::null_mut(),
        );
        (ok != 0).then_some((found.TotalUserTime as u64, found.TotalKernelTime as u64))
    }
}

pub(super) fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn process_times(process: HANDLE) -> Option<(u64, u64)> {
    let mut times = [FILETIME::default(); 4];
    let [made, ended, system, user] = &mut times;
    // SAFETY: the handle is open and the four times are writable for the call.
    let ok = unsafe { GetProcessTimes(process, made, ended, system, user) };
    (ok != 0).then(|| (ticks(times[3]), ticks(times[2])))
}

fn peak_working_set(process: HANDLE) -> u64 {
    // SAFETY: zeroed is a valid value (integers only), it is writable for the size given, and the handle is open.
    unsafe {
        let mut found: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        let size = size_of_val(&found) as u32;
        if K32GetProcessMemoryInfo(process, &mut found, size) == 0 {
            return 0;
        }
        found.PeakWorkingSetSize as u64
    }
}

/// The variables a program needs from the system to start at all: without `SystemRoot` a program finds no sockets and
/// no random source.
const SYSTEM_ENV: [&str; 19] = [
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "USERNAME",
    "USERDOMAIN",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "PROCESSOR_ARCHITECTURE",
    "NUMBER_OF_PROCESSORS",
];

/// The variables of [`SYSTEM_ENV`] that `has` does not name, with this process's values.
pub(super) fn missing_system_env(
    has: impl Fn(&str) -> bool,
) -> impl Iterator<Item = (&'static str, std::ffi::OsString)> {
    SYSTEM_ENV
        .into_iter()
        .filter(move |name| !has(name))
        .filter_map(|name| Some((name, std::env::var_os(name)?)))
}

/// Gives a command whose environment was cleared the variables Windows itself needs, where the command does not set
/// them.
pub fn keep_system_env(command: &mut Command) -> &mut Command {
    let set: Vec<String> = command
        .get_envs()
        .map(|(name, _)| name.to_string_lossy().into_owned())
        .collect();
    let has = |name: &str| set.iter().any(|known| known.eq_ignore_ascii_case(name));
    command.envs(missing_system_env(has).collect::<Vec<_>>())
}

static STOP_FLAG: Mutex<Option<&'static AtomicBool>> = Mutex::new(None);

unsafe extern "system" fn console_event(event: u32) -> i32 {
    if let Some(flag) = *STOP_FLAG.lock().unwrap_or_else(PoisonError::into_inner) {
        flag.store(true, Ordering::SeqCst);
    }
    if event != CTRL_C_EVENT && event != CTRL_BREAK_EVENT {
        // The console is closing, or the person signs out: the system ends the process when this returns.
        std::thread::sleep(Duration::from_secs(4));
    }
    1
}

/// Sets `flag` when the process is asked to stop: Ctrl+C, Ctrl+Break, its console closing or a sign-out.
pub fn on_stop_request(flag: &'static AtomicBool) {
    *STOP_FLAG.lock().unwrap_or_else(PoisonError::into_inner) = Some(flag);
    // SAFETY: the function has the signature that is asked for and lives as long as the process.
    unsafe { SetConsoleCtrlHandler(Some(console_event), 1) };
}
