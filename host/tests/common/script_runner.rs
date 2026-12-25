//! Stands in for `#!` on Windows, which starts only real programs: a copy of this at `<name>.exe` runs the script
//! `<name>` beside it with the `sh` of Git for Windows, passes on its arguments and streams, and exits with its code.
//! When this process is killed, what it started is too. The tests compile it once (`write_executable`); it is no part
//! of any crate.

use std::ffi::c_void;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, exit};

#[repr(C)]
#[derive(Default)]
struct Limits {
    times: [i64; 2],
    flags: u32,
    sets: [usize; 2],
    active: u32,
    affinity: usize,
    classes: [u32; 2],
    io: [u64; 6],
    memory: [usize; 4],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> *mut c_void;
    fn SetInformationJobObject(job: *mut c_void, class: i32, info: *const Limits, len: u32) -> i32;
    fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
    fn OpenProcess(rights: u32, inherit: i32, pid: u32) -> *mut c_void;
    fn WaitForSingleObject(handle: *mut c_void, millis: u32) -> u32;
}

const SYNCHRONIZE: u32 = 0x0010_0000;
const NO_WINDOW: u32 = 0x0800_0000;
const KILL_ON_CLOSE: u32 = 0x2000;
const EXTENDED_LIMITS: i32 = 9;

/// What the shell of Git for Windows puts in its children's environment, or this program in the shell's.
const OWN: [&str; 11] = [
    "MSYS2_ENV_CONV_EXCL",
    "SCRIPT_HOME",
    "SCRIPT_PRELUDE",
    "SCRIPT_PYTHON",
    "MSYS",
    "SCRIPT_RUN",
    "SCRIPT_RUNNER",
    "SHLVL",
    "_",
    "OLDPWD",
    "MSYSTEM",
];

/// `env -0` for a script: the `env` of Git for Windows prints a `PATH` of another form, and this, which is a program
/// of Windows, is given the variables in Windows' own.
fn print_environment() {
    let mut out = std::io::stdout().lock();
    for (name, value) in std::env::vars() {
        let name = if name.eq_ignore_ascii_case("PATH") {
            "PATH"
        } else {
            &name
        };
        // The shell gives a `HOME` such as `/home/tester` as a folder below its own.
        let value = match std::env::var("SCRIPT_HOME") {
            Ok(home) if name == "HOME" && home.starts_with('/') && !of_a_drive(&home) => home,
            _ => value,
        };
        if !OWN.contains(&name) && !name.contains('%') {
            write!(out, "{name}={value}\0").unwrap();
        }
    }
}

/// Whether the shell's path `path` is on a drive: `/c/Users`.
fn of_a_drive(path: &str) -> bool {
    let path = path.as_bytes();
    path.len() > 2 && path[1].is_ascii_alphabetic() && path[2] == b'/'
}

/// What goes before the script's text. The shell takes all of it in a variable: it reads a quote in an argument in a way
/// of its own, and `. "$0"` opens the launcher beside the script. `clean_env` is `env -i`, whose shell gets this too.
const PRELUDE: &str = r#"unset IFS SCRIPT_RUN; set +f
env() { if [ "$1" = -0 ]; then MSYS2_ENV_CONV_EXCL='*' SCRIPT_HOME="$HOME" "$SCRIPT_RUNNER" --print-env; else command env "$@"; fi; }
clean_env() {
  set -- "$@" --end; code=
  while [ "$1" != --end ]; do
    word=$1; shift
    if [ "$code" = 1 ]; then word="$SCRIPT_PRELUDE$word"; code=; elif [ "$word" = -c ]; then code=1; fi
    set -- "$@" "$word"
  done
  shift
  exec env -i SCRIPT_RUNNER="$SCRIPT_RUNNER" SCRIPT_PRELUDE="$SCRIPT_PRELUDE" SYSTEMROOT="$SYSTEMROOT" "$@"
}
"#;

/// The script as the shell of Git for Windows must read it to do what it says on Unix: `env -i` through `clean_env`,
/// the python that is installed, git's folder where Unix has it in `/usr/bin`, a folder on a `PATH` with no colon in it,
/// the pids Windows knows, and `/` in a path that has no quotes around it, where the shell would take a `\` away.
fn for_this_shell(text: &str) -> String {
    let text = text
        .replace("exec /usr/bin/env -i", "clean_env")
        .replace("exec python ", "exec \"$SCRIPT_PYTHON\" ")
        .replace("/usr/bin:/bin", "/usr/bin:/bin:/cmd")
        .replace("echo $$ ", "echo $(/usr/bin/cat /proc/$$/winpid) ")
        // The program started last has its own pid only once it runs in the place of the shell's copy.
        .replace(
            "echo $! ",
            "echo $(/usr/bin/sleep 0.4; /usr/bin/cat /proc/$!/winpid) ",
        );
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut quote, mut at) = (String::new(), None, 0);
    while at < chars.len() {
        let c = chars[at];
        let starts_path = c.is_ascii_alphabetic()
            && chars.get(at + 1) == Some(&':')
            && matches!(chars.get(at + 2), Some('\\' | '/'))
            && !out.ends_with(|before: char| before.is_ascii_alphanumeric());
        let on_path = out.trim_end_matches(['\'', '"']).ends_with("PATH=");
        if starts_path && (on_path || quote.is_none()) {
            loop {
                if on_path {
                    out.extend(['/', chars[at].to_ascii_lowercase()]);
                } else {
                    out.extend([chars[at], ':']);
                }
                at += 2;
                while let Some(&c) = chars.get(at) {
                    let ends = matches!(c, ':' | ';' | '\'' | '"' | '\n');
                    if ends || (quote.is_none() && c == ' ') {
                        break;
                    }
                    out.push(if c == '\\' { '/' } else { c });
                    at += 1;
                }
                // A list as Windows writes it: the next folder is on the path too.
                let goes_on = chars.get(at) == Some(&';') && chars.get(at + 2) == Some(&':');
                if !(on_path && goes_on) {
                    break;
                }
                out.push(':');
                at += 1;
            }
            continue;
        }
        match quote {
            Some(open) if open == c => quote = None,
            None if c == '\'' || c == '"' => quote = Some(c),
            _ => {}
        }
        out.push(c);
        at += 1;
    }
    out
}

/// The python of the `PATH` this program was compiled with, which the one it runs with may not have. The one of the
/// Store's own folder only opens the Store.
fn python() -> PathBuf {
    std::env::split_paths(env!("PATH"))
        .filter(|dir| !dir.ends_with("WindowsApps"))
        .map(|dir| dir.join("python.exe"))
        .find(|path| path.is_file())
        .unwrap_or_else(|| "python".into())
}

/// `word` as one quoted argument of a command line.
fn quoted(word: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in word.chars() {
        if c == '"' {
            out.push_str(&"\\".repeat(slashes + 1));
        }
        slashes = if c == '\\' { slashes + 1 } else { 0 };
        out.push(c);
    }
    out.push_str(&"\\".repeat(slashes));
    out.push('"');
    out
}

/// `--detach <dir> <program> <arg>...`: starts itself again and ends, and that second one, whose parent is then gone,
/// runs the program with its output in `<dir>/out` and `<dir>/err`, and writes `<dir>/pid` and `<dir>/code`.
fn detach(args: &[String]) {
    if args[0] == "--detach" {
        let me = std::env::current_exe().unwrap();
        let mut again = Command::new(me);
        again.arg("--detached").arg(std::process::id().to_string());
        again
            .args(&args[1..])
            .creation_flags(NO_WINDOW)
            .spawn()
            .unwrap();
        return;
    }
    let (parent, dir, program) = (
        args[1].parse().unwrap(),
        PathBuf::from(&args[2]),
        &args[3..],
    );
    // SAFETY: plain calls; the handle is null when the parent has already gone.
    unsafe {
        let handle = OpenProcess(SYNCHRONIZE, 0, parent);
        if !handle.is_null() {
            WaitForSingleObject(handle, 60_000);
        }
    }
    let file = |name: &str| std::fs::File::create(dir.join(name)).unwrap();
    let put = |name: &str, value: String| {
        let fresh = dir.join(format!("{name}.tmp"));
        std::fs::write(&fresh, value).unwrap();
        std::fs::rename(fresh, dir.join(name)).unwrap();
    };
    let mut child = Command::new(&program[0])
        .args(&program[1..])
        .stdin(std::process::Stdio::null())
        .stdout(file("out"))
        .stderr(file("err"))
        .spawn()
        .unwrap();
    put("pid", child.id().to_string());
    put("code", child.wait().unwrap().code().unwrap().to_string());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args
        .first()
        .is_some_and(|word| word.starts_with("--detach"))
    {
        return detach(&args);
    }
    if std::env::args().nth(1).as_deref() == Some("--print-env") {
        return print_environment();
    }
    let script = std::env::current_exe().unwrap().with_extension("");
    let set = |job, flags| {
        let limits = Limits {
            flags,
            ..Limits::default()
        };
        // SAFETY: `Limits` has the layout of JOBOBJECT_EXTENDED_LIMIT_INFORMATION.
        unsafe {
            SetInformationJobObject(job, EXTENDED_LIMITS, &limits, size_of::<Limits>() as u32)
        }
    };
    // SAFETY: plain calls on this process and on a job made here, which stays open until the process ends.
    let job = unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        set(job, KILL_ON_CLOSE);
        AssignProcessToJobObject(job, GetCurrentProcess());
        job
    };
    let text = std::fs::read_to_string(&script).expect("the script is beside its launcher");
    if text.lines().next().unwrap_or("").contains("python") {
        let status = Command::new(python())
            .arg(&script)
            .args(std::env::args_os().skip(1))
            .status()
            .expect("python runs");
        set(job, 0);
        exit(status.code().unwrap_or(1));
    }
    if text.lines().next().unwrap_or("").contains("node") {
        let status = Command::new("node")
            .arg(&script)
            .args(std::env::args_os().skip(1))
            .status()
            .expect("node runs");
        set(job, 0);
        exit(status.code().unwrap_or(1));
    }
    let program_files = std::env::var_os("ProgramFiles").unwrap_or("C:\\Program Files".into());
    let sh = PathBuf::from(program_files).join("Git\\usr\\bin\\sh.exe");
    let mut command = Command::new(&sh);
    command.args(["-c", "IFS=; set -f; eval $SCRIPT_RUN"]);
    command.arg(script.to_str().unwrap().replace('\\', "/"));
    // Each argument in quotes: the shell expands a wildcard in one that has none, before the script sees it.
    for word in std::env::args().skip(1) {
        command.raw_arg(quoted(&word));
    }
    let status = command
        .env("SCRIPT_RUNNER", std::env::current_exe().unwrap())
        .env("SCRIPT_RUN", format!("{PRELUDE}{}", for_this_shell(&text)))
        .env("SCRIPT_PRELUDE", PRELUDE)
        .env("SCRIPT_PYTHON", python())
        .status()
        .unwrap_or_else(|error| {
            eprintln!("{} did not start: {error}", sh.display());
            exit(127)
        });
    // What the script left running goes on when the script has ended, as on Unix.
    set(job, 0);
    exit(status.code().unwrap_or(1));
}
