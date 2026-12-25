//! Files that a test can run, and their modes, on every system. The app's tests share this file (`#[path]`).

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

/// Lets `path` be run, as `chmod 755` does; a script (`#!`) gets its launcher on Windows.
pub fn make_executable(path: impl AsRef<Path>) -> std::io::Result<()> {
    let path = path.as_ref();
    collide_host::os::fs::set_mode(path, 0o755)?;
    #[cfg(windows)]
    if path.is_file() && fs::read(path)?.starts_with(b"#!") {
        make_script_runnable(path);
    }
    Ok(())
}

/// Puts the launcher of `script_runner.rs` beside the script `path`, as `<path>.exe`: Windows starts no script by its
/// `#!` line, and finds `<path>.exe` when it is asked for `path`.
#[cfg(windows)]
pub fn make_script_runnable(path: &Path) {
    // Git starts a hook through its own shell, by the script's name.
    if path
        .parent()
        .is_some_and(|folder| folder.ends_with("hooks"))
    {
        return;
    }
    let runner = script_runner();
    let mut name = path.as_os_str().to_owned();
    name.push(".exe");
    let target = PathBuf::from(name);
    let _ = fs::remove_file(&target);
    // The launcher that an earlier start still runs cannot be replaced, and is the same one.
    if fs::hard_link(&runner, &target).is_err() && !target.exists() {
        fs::copy(&runner, &target).unwrap();
    }
}

/// The program of `script_runner.rs`, compiled when it is not there or is another one.
#[cfg(windows)]
pub fn script_runner() -> PathBuf {
    let runner = Path::new(env!("CARGO_TARGET_TMPDIR")).join("script-runner.exe");
    let source = Path::new(env!("CARGO_TARGET_TMPDIR")).join("script-runner.rs");
    let building = fs::File::create(runner.with_extension("lock")).unwrap();
    building.lock().unwrap();
    let text = include_str!("script_runner.rs");
    if !runner.exists() || fs::read_to_string(&source).ok().as_deref() != Some(text) {
        fs::write(&source, text).unwrap();
        let status = std::process::Command::new("rustc")
            .args(["--edition", "2024", "-O", "-o"])
            .arg(&runner)
            .arg(&source)
            .status()
            .expect("rustc runs");
        assert!(status.success(), "the script launcher did not compile");
    }
    runner
}

/// The uid that owns `path`.
pub fn owner_of(path: impl AsRef<Path>) -> u32 {
    let path = path.as_ref();
    let meta = fs::symlink_metadata(path).unwrap();
    collide_host::os::fs::owner_and_mode(path, &meta).unwrap().0
}

/// The permission bits of `path`. On Windows they are the platform layer's reading of its access list and its
/// read-only flag, so only "private" (`0600`, `0700`) and "read-only" say something there.
pub fn mode_of(path: impl AsRef<Path>) -> u32 {
    let path = path.as_ref();
    let meta = fs::symlink_metadata(path).unwrap();
    let (_, mode) = collide_host::os::fs::owner_and_mode(path, &meta).unwrap();
    if cfg!(windows) && meta.is_file() && meta.permissions().readonly() {
        mode & !0o222
    } else {
        mode & 0o7777
    }
}

/// Where the test folders go: `/tmp`, and the user's own folder for it on Windows.
pub fn temp_base() -> PathBuf {
    if cfg!(windows) {
        collide_host::os::fs::canonicalize(std::env::temp_dir()).expect("a temp folder")
    } else {
        PathBuf::from("/tmp")
    }
}

/// Lets everyone read `path`, as mode `0644` does (`0755` for a folder).
pub fn open_to_others(path: impl AsRef<Path>) {
    let path = path.as_ref();
    #[cfg(unix)]
    collide_host::os::fs::set_mode(path, if path.is_dir() { 0o755 } else { 0o644 }).unwrap();
    #[cfg(windows)]
    {
        let status = std::process::Command::new(r"C:\Windows\System32\icacls.exe")
            .arg(path)
            .args(["/grant", "*S-1-1-0:R"]) // Everyone
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }
}

/// The shell that runs a test's script.
pub const SH: &str = if cfg!(windows) {
    r"C:\Program Files\Git\usr\bin\sh.exe"
} else {
    "/bin/sh"
};

/// The `PATH` with the system's own programs and `git`, and no agent or `gh`.
pub const SYSTEM_PATH: &str = if cfg!(windows) {
    r"C:\Program Files\Git\cmd;C:\Program Files\Git\usr\bin;C:\Windows\System32"
} else {
    "/usr/bin:/bin"
};

/// [`SYSTEM_PATH`] with `first` before it.
pub fn system_path_after(first: &Path) -> String {
    format!("{}{PATH_SEPARATOR}{SYSTEM_PATH}", first.display())
}

/// What is between two folders of a `PATH`.
pub const PATH_SEPARATOR: char = if cfg!(windows) { ';' } else { ':' };

/// Windows has no fixed place for it: it is found on the `PATH` the tests run with.
pub const PYTHON: &str = if cfg!(windows) {
    "python"
} else {
    "/usr/bin/python3"
};

/// [`PYTHON`] with its folder, for a child whose `PATH` may not have it.
pub fn python() -> &'static str {
    static FOUND: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&path)
            // The `python` of this folder only opens the Store.
            .filter(|dir| !dir.ends_with("WindowsApps"))
            .find_map(|dir| collide_host::os::program_in(&dir, PYTHON))
            .map_or(PYTHON.to_string(), |found| found.display().to_string())
    });
    if cfg!(windows) { &FOUND } else { PYTHON }
}
