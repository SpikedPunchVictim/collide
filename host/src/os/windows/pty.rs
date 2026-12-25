//! The terminal of an interactive agent: a pseudoconsole (ConPTY). `std` cannot start a process on one, so this starts
//! it with `CreateProcessW`.

use super::process::{missing_system_env, start_in_job};
use super::system::Handle;
use super::wide;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Console::{
    COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList,
    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    TerminateProcess, UpdateProcThreadAttribute,
};

/// This side of the terminal: what is written is typed, and what is read is shown.
#[derive(Debug)]
pub struct Master {
    input: File,
    output: File,
}

impl Master {
    pub fn try_clone(&self) -> io::Result<Master> {
        Ok(Master {
            input: self.input.try_clone()?,
            output: self.output.try_clone()?,
        })
    }
}

impl Read for Master {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.output.read(buffer)
    }
}

impl Write for Master {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.input.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.input.flush()
    }
}

/// The end of a closed console's output is a plain end of file here, and no error is one.
pub fn is_hang_up(_error: &io::Error) -> bool {
    false
}

/// A pseudoconsole, closed when dropped.
struct Console(HPCON);

impl Drop for Console {
    fn drop(&mut self) {
        // SAFETY: the console is open and closed once.
        unsafe { ClosePseudoConsole(self.0) };
    }
}

/// The console of each child started here, by pid, until [`hang_up`].
static CONSOLES: Mutex<BTreeMap<u32, Console>> = Mutex::new(BTreeMap::new());

/// Closes the console of `pid`, if it has one. The reader of its [`Master`] then gets what is left, and the end: the
/// system keeps the output open for as long as the console is, whether or not a process is left on it.
pub fn hang_up(pid: u32) {
    // Closed after the lock is let go: closing waits until the output has been read.
    let console = CONSOLES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&pid);
    drop(console);
}

/// A side of a console, which holds it as a signed number.
fn side(cells: u16) -> i16 {
    i16::try_from(cells.max(1)).unwrap_or(i16::MAX)
}

/// Gives the console of `pid` another size. What runs in it reads the new one.
pub fn resize(pid: u32, _master: &Master, (rows, cols): (u16, u16)) -> io::Result<()> {
    let consoles = CONSOLES.lock().unwrap_or_else(PoisonError::into_inner);
    let console = consoles
        .get(&pid)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "the terminal is closed"))?;
    let size = COORD {
        X: side(cols),
        Y: side(rows),
    };
    // SAFETY: the console is open while the lock is held.
    let result = unsafe { ResizePseudoConsole(console.0, size) };
    if result < 0 {
        return Err(io::Error::from_raw_os_error(result));
    }
    Ok(())
}

fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let (mut read, mut write): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: both handles are writable for the call and owned at once after it.
    unsafe {
        if CreatePipe(&mut read, &mut write, std::ptr::null(), 0) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((Handle::from_call(read)?, Handle::from_call(write)?))
    }
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// `args` as the one line Windows gives a program, quoted as the C runtime and Rust split it.
fn command_line(program: &Path, args: &[String]) -> io::Result<Vec<u16>> {
    let mut line = format!("\"{}\"", program.display());
    for arg in args {
        line.push(' ');
        let quote = arg.is_empty() || arg.contains([' ', '\t', '\n', '\u{b}', '"']);
        if quote {
            line.push('"');
        }
        let mut backslashes = 0;
        for c in arg.chars() {
            if c == '\\' {
                backslashes += 1;
            } else {
                if c == '"' {
                    // Each backslash before a quote is doubled, and the quote has one of its own.
                    line.extend(std::iter::repeat_n('\\', backslashes + 1));
                }
                backslashes = 0;
            }
            line.push(c);
        }
        if quote {
            line.extend(std::iter::repeat_n('\\', backslashes));
            line.push('"');
        }
    }
    if line.contains('\0') {
        return Err(invalid("an argument holds a NUL".to_string()));
    }
    Ok(wide(line))
}

/// The environment as `CreateProcessW` takes it: `NAME=value`, each with a NUL, and one more at the end.
fn environment_block(env: &BTreeMap<String, String>) -> io::Result<Vec<u16>> {
    let has = |name: &str| env.keys().any(|known| known.eq_ignore_ascii_case(name));
    let mut all: Vec<(String, String)> = missing_system_env(has)
        .map(|(name, value)| (name.to_string(), value.to_string_lossy().into_owned()))
        .chain(env.iter().map(|(n, v)| (n.clone(), v.clone())))
        .collect();
    all.sort_by_key(|(name, _)| name.to_uppercase());
    let mut block = Vec::new();
    for (name, value) in all {
        if name.contains('\0') || value.contains('\0') {
            return Err(invalid(format!("the variable {name:?} holds a NUL")));
        }
        block.extend(wide(format!("{name}={value}")));
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

/// The program that a path means, and that a name with no folder does: the child's `PATH` first and then this process's, as `Command` looks.
fn named_program(program: &Path, env: &BTreeMap<String, String>) -> Option<PathBuf> {
    if program.components().count() != 1 || program.has_root() {
        // `claude` for `claude.exe`, which `CreateProcessW` does not try and `Command` does.
        let mut with_ending = program.as_os_str().to_owned();
        with_ending.push(".exe");
        let path = PathBuf::from(with_ending);
        return (program.extension().is_none() && path.is_file()).then_some(path);
    }
    let of_child = env
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
        .map(|(_, value)| value.into());
    [of_child, std::env::var_os("PATH")]
        .into_iter()
        .flatten()
        .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| crate::os::program_in(&dir, program))
}

/// Starts `program` on a new terminal of `rows` by `cols`, in a job of its own as
/// [`super::process::spawn_in_session`] does, and returns its pid and the terminal.
pub fn spawn(
    program: &Path,
    args: &[String],
    env: &BTreeMap<String, String>,
    cwd: &Path,
    (rows, cols): (u16, u16),
) -> io::Result<(u32, Master)> {
    let found = named_program(program, env);
    let program = found.as_deref().unwrap_or(program);
    let ending = program.extension().and_then(OsStr::to_str).unwrap_or("");
    if ending.eq_ignore_ascii_case("cmd") || ending.eq_ignore_ascii_case("bat") {
        return Err(invalid(format!(
            "{} is a batch file, which cannot be given arguments safely on a terminal",
            program.display()
        )));
    }
    let mut line = command_line(program, args)?;
    let block = environment_block(env)?;
    let (their_input, input) = pipe()?;
    let (output, their_output) = pipe()?;
    let mut raw: HPCON = 0;
    // SAFETY: the two handles are open for the call, which makes copies of them, and `raw` is writable.
    let result = unsafe {
        CreatePseudoConsole(
            COORD {
                X: side(cols),
                Y: side(rows),
            },
            their_input.as_raw_handle(),
            their_output.as_raw_handle(),
            0,
            &mut raw,
        )
    };
    if result < 0 {
        return Err(io::Error::from_raw_os_error(result));
    }
    let console = Console(raw);
    drop((their_input, their_output));

    let mut list_size = 0usize;
    // SAFETY: the first call only says how much room one attribute takes. The list is made in memory of that size with
    // the alignment of a pointer, holds the console by value, lives until it is deleted, and the strings and the block
    // are NUL-terminated and live for the call. The two handles of a started process are owned at once.
    let (process, _thread, pid) = unsafe {
        InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut list_size);
        let mut room = vec![0usize; list_size.div_ceil(size_of::<usize>())];
        let list = room.as_mut_ptr().cast();
        if InitializeProcThreadAttributeList(list, 1, 0, &mut list_size) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut startup: STARTUPINFOEXW = std::mem::zeroed();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // Without these the child would take this process's own standard handles over the console's.
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
        startup.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
        startup.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
        startup.lpAttributeList = list;
        let mut made: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            console.0 as *const _,
            size_of::<HPCON>(),
            std::ptr::null_mut(),
            std::ptr::null(),
        ) != 0
            && CreateProcessW(
                wide(program).as_ptr(),
                line.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                block.as_ptr().cast(),
                wide(cwd).as_ptr(),
                &startup.StartupInfo,
                &mut made,
            ) != 0;
        let error = io::Error::last_os_error();
        DeleteProcThreadAttributeList(list);
        if !ok {
            return Err(error);
        }
        (
            Handle::from_call(made.hProcess)?,
            Handle::from_call(made.hThread)?,
            made.dwProcessId,
        )
    };
    let kept = process.try_clone()?;
    if let Err(error) = start_in_job(pid, process) {
        // SAFETY: the handle is open and is of the process this function made.
        unsafe { TerminateProcess(kept.as_raw_handle(), 1) };
        return Err(error);
    }
    CONSOLES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(pid, console);
    let master = Master {
        input: File::from(input),
        output: File::from(output),
    };
    Ok((pid, master))
}
