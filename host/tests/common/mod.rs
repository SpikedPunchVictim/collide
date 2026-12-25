//! Helpers the host's integration tests share: the repo root, scratch folders under `target/tmp`, and the built-in
//! packs bundle, built once per test binary and run by the repo's build script into a scratch folder (so no test
//! depends on a staged copy and none skips). The bundle is read-only, so it is unlocked and deleted when the last user
//! is done, also when a test panics: `rm -rf target/tmp` and `cargo clean` must work. Its users are counted with file
//! locks, not in memory: `cargo nextest` runs each test in a process of its own.

#![allow(dead_code)]

pub mod cache_clone;
pub mod config_fixture;
pub mod detached;
pub mod fake_gh;
pub mod fake_github;
pub mod fake_provider;
pub mod git_repo;
pub mod plan_rig;
pub mod procs;
pub mod remote;
pub mod scripts;
pub mod subscriber;

#[allow(unused_imports)]
pub use scripts::{
    PATH_SEPARATOR, PYTHON, SH, SYSTEM_PATH, make_executable, mode_of, open_to_others, owner_of,
    python, system_path_after, temp_base,
};

use collide_host::auth::{ProcessTree, SystemProcessTree};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("host/ sits directly under the repo root")
        .to_path_buf()
}

pub fn scratch(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// Writes an executable as a new file renamed over `path`. An executable rewritten in place, after it ran, can be
/// killed with SIGKILL when it runs again (macOS 26.3: ten runs in ten); a new file is not. A daemon restarted over
/// the same root writes its shell again, so the restart tests need this.
pub fn write_executable(path: &Path, contents: &str) {
    let name = path.file_name().expect("an executable has a file name");
    let fresh = path.with_file_name(format!(".{}.new", name.to_string_lossy()));
    fs::write(&fresh, contents).unwrap();
    collide_host::os::fs::rename(&fresh, path).unwrap();
    make_executable(path).unwrap();
}

/// A login shell that prints a cleared environment, as the capture asks: `HOME` and `COLLIDE_DAEMON_ROOT` of the
/// test's root and the `PATH` the tests run with, and nothing else of the test process's own.
pub fn clean_shell(root: &Path) -> String {
    let path = std::env::var("PATH").expect("the tests run with a PATH");
    clean_shell_printing(root, &path)
}

/// As [`clean_shell`], with `first` put first on the `PATH` the shell prints: a fake program the provider runs
/// instead of the real one (ts-0172-xc: a `gh` that logs its calls).
pub fn clean_shell_with_path(root: &Path, first: &Path) -> String {
    let path = std::env::var("PATH").expect("the tests run with a PATH");
    clean_shell_printing(root, &format!("{}{PATH_SEPARATOR}{path}", first.display()))
}

/// `text` with `/` between the folders of its paths, where Windows writes `\\`.
pub fn with_slashes(text: &str) -> String {
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.to_string()
    }
}

/// `path` as a permission rule names it after the first `/`: `/c/Users/a` for `C:/Users/a`.
pub fn in_a_rule(path: &str) -> String {
    match path.split_once(":/") {
        Some((drive, rest)) if cfg!(windows) => format!("/{}/{rest}", drive.to_lowercase()),
        _ => path.to_string(),
    }
}

/// As [`clean_shell`], with exactly `path` as the printed `PATH`.
pub fn clean_shell_printing(root: &Path, path: &str) -> String {
    let home = root.display();
    let script = format!(
        "#!/bin/sh\nexec /usr/bin/env -i HOME='{home}' COLLIDE_DAEMON_ROOT='{home}' PATH='{path}' /bin/sh -c \"$4\"\n"
    );
    let file = root.join("clean-shell");
    write_executable(&file, &script);
    file.to_str().unwrap().to_string()
}

/// The first executable file called `program` in a folder of `path`, as a shell finds it.
pub fn find_on_path(program: &str, path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path).find_map(|dir| collide_host::os::program_in(&dir, program))
}

/// What a test that needs `node` says when `path` has none: it names `node` and every folder searched. `None` when
/// `node` is there. A test must fail with this and not be skipped: a phase of a Collide run may have a `PATH` with no
/// `node` (ts-0074-cu).
pub fn node_missing_message(path: &OsStr) -> Option<String> {
    if find_on_path("node", path).is_some() {
        return None;
    }
    let searched: Vec<String> = std::env::split_paths(path)
        .map(|dir| dir.display().to_string())
        .collect();
    Some(format!(
        "this test needs `node` and it was not found on PATH (searched: {}); put the folder that holds `node` on the PATH the tests run with",
        searched.join(", ")
    ))
}

/// Runs `node scripts/build-packs.ts --out <out>` from the repo root. A leftover read-only `out` from an earlier run is
/// the build's own to replace.
pub fn build_packs(out: &Path) {
    if let Some(message) = node_missing_message(&std::env::var_os("PATH").unwrap_or_default()) {
        panic!("{message}");
    }
    // The build script rebuilds the SDK's `dist/` in place, so two builds must not overlap, in any process.
    let _building = locked("build-packs.lock");
    let status = Command::new("node")
        .args(["scripts/build-packs.ts", "--out"])
        .arg(out)
        .current_dir(repo_root())
        .status()
        .expect("node should run the build script");
    assert!(status.success(), "build-packs exited with {status}");
}

/// Takes the write bits back so that a read-only tree can be deleted (`rm -rf target/tmp`, `cargo clean`).
pub fn make_writable(path: &Path) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    let mut permissions = meta.permissions();
    #[cfg(unix)]
    std::os::unix::fs::PermissionsExt::set_mode(
        &mut permissions,
        std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) | 0o200,
    );
    #[cfg(windows)]
    #[allow(clippy::permissions_set_readonly_false)] // One flag there.
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions).unwrap();
    if meta.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            make_writable(&entry.unwrap().path());
        }
    }
}

pub fn remove_read_only(path: &Path) {
    make_writable(path);
    let _ = fs::remove_dir_all(path);
}

/// A built bundle that is unlocked and deleted when the guard drops, also when the test panics.
pub struct Scratch(pub PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        remove_read_only(&self.0);
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

/// The file `name` in the scratch folder, opened for its lock (made when missing, never truncated).
fn lock_file(name: &str) -> File {
    let path = scratch(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .unwrap_or_else(|error| panic!("opening the lock file {}: {error}", path.display()))
}

/// The lock file `name`, held exclusively until the returned file drops. Every open of the file is its own holder, so
/// two threads of one process wait for each other as two processes do.
pub fn locked(name: &str) -> File {
    let file = lock_file(name);
    file.lock().unwrap();
    file
}

/// The test run a bundle belongs to: nextest's id of the run, which each test process of the run carries, or this
/// process under `cargo test`, which runs a binary's tests in one process.
pub fn this_run() -> String {
    std::env::var("NEXTEST_RUN_ID").unwrap_or_else(|_| format!("process {}", std::process::id()))
}

/// The shared bundle of a test binary: built by the first test of the run that asks, and removed when the last one is
/// done. Each holder keeps a shared lock on `<name>.users`; a holder comes or goes only under the exclusive lock on
/// `<name>.lock`. `<name>.run` names the run the folder was built for, written once the build is whole, so a bundle
/// left by a run that was killed is built again.
pub struct Bundle(pub PathBuf, File);

/// The bundle in the scratch folder `name`. Each test binary uses one name.
pub fn bundle(name: &str) -> Bundle {
    let out = scratch(name);
    let _changing = locked(&format!("{name}.lock"));
    let marker = scratch(&format!("{name}.run"));
    let run = this_run();
    if !out.is_dir() || fs::read_to_string(&marker).ok().as_deref() != Some(run.as_str()) {
        build_packs(&out);
        fs::write(&marker, &run).unwrap();
    }
    let users = lock_file(&format!("{name}.users"));
    users.lock_shared().unwrap();
    Bundle(out, users)
}

impl Drop for Bundle {
    fn drop(&mut self) {
        let name = self.0.file_name().unwrap().to_str().unwrap().to_string();
        // No holder comes while this lock is held. A drop that cannot take it leaves the folder to the next run.
        let changing = lock_file(&format!("{name}.lock"));
        if changing.lock().is_err() {
            return;
        }
        let _ = self.1.unlock();
        if self.1.try_lock().is_ok() {
            remove_read_only(&self.0);
            let _ = fs::remove_file(scratch(&format!("{name}.run")));
        }
    }
}

impl std::ops::Deref for Bundle {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

/// Who is asking, as far as a test is concerned: the system's own answer for every process, except that the walk
/// stops at this test process and the process itself is not read. What is at or above it (cargo, a shell, a phase of a
/// Collide run with `COLLIDE_RUN` in its environment) is not the test's: the system's answer for a process is the
/// environment it was started with, which a test cannot change, so a client in this process, or a child of it, would
/// look like the agent of the run the tests are run in. A child that has its own marker (a run's agent a test starts)
/// is still read as one.
pub struct StopsAtThisTest(SystemProcessTree);

impl StopsAtThisTest {
    pub fn new() -> StopsAtThisTest {
        StopsAtThisTest(SystemProcessTree::new(None))
    }
}

impl ProcessTree for StopsAtThisTest {
    fn parent(&self, pid: u32) -> Option<u32> {
        if pid == std::process::id() {
            None
        } else {
            self.0.parent(pid)
        }
    }

    fn run_marker(&self, pid: u32) -> Option<String> {
        if pid == std::process::id() {
            None
        } else {
            self.0.run_marker(pid)
        }
    }

    fn is_desk(&self, pid: u32) -> bool {
        self.0.is_desk(pid)
    }

    fn is_app(&self, pid: u32) -> bool {
        self.0.is_app(pid)
    }
}

/// [`StopsAtThisTest`] for `DaemonOptions::process_tree`: every daemon a test runs in its own process gets it.
pub fn test_process_tree() -> Option<Arc<dyn ProcessTree + Send + Sync>> {
    Some(Arc::new(StopsAtThisTest::new()))
}

static TEMP_COUNTER: AtomicU32 = AtomicU32::new(0);

/// A folder `/tmp/cdt-<pid>-<n>` that one test makes and owns, short enough for a socket path (limited to 103 bytes;
/// `target/tmp` is longer). The daemon tests put every path the daemon uses below it, so none touches the user's own
/// daemon files. `Drop` makes the folders below it writable again and removes the folder by its own path.
pub struct TempRoot(PathBuf);

impl TempRoot {
    pub fn new() -> TempRoot {
        // A folder an earlier run left under this pid (pids are reused) is not ours: skip its name and take the next.
        loop {
            let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
            let dir = temp_base().join(format!("cdt-{}-{n}", std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => {
                    collide_host::os::fs::set_mode(&dir, 0o700).unwrap();
                    return TempRoot(dir);
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("cannot make {}: {error}", dir.display()),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Writes an executable script (mode 0755) and returns its path.
    pub fn script(&self, name: &str, body: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, body).unwrap();
        make_executable(&path).unwrap();
        path
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        assert!(
            self.0
                .strip_prefix(temp_base())
                .is_ok_and(|name| name.to_str().unwrap().starts_with("cdt-")),
            "a test folder"
        );
        open_up(&self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Gives back owner access to the folders below `dir`, so a test that made one unreadable still cleans up.
fn open_up(dir: &Path) {
    let Ok(meta) = fs::symlink_metadata(dir) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    let _ = collide_host::os::fs::set_mode(dir, 0o700);
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            open_up(&entry.path());
        }
    }
}

// ---- processes the link tests start ------------------------------------------------------------------------------

/// Python that defines `connect_unix(path)`, a connected `AF_UNIX` socket. Python has no such sockets on Windows, so
/// there it asks Winsock for one.
pub const CONNECT_UNIX_PY: &str = if cfg!(windows) {
    r"
import ctypes, socket
def connect_unix(path):
    winsock = ctypes.WinDLL('ws2_32')
    winsock.socket.restype = ctypes.c_size_t
    made = winsock.socket(1, 1, 0)
    address = (1).to_bytes(2, 'little') + path.encode().ljust(108, b'\0')
    if winsock.connect(ctypes.c_size_t(made), address, len(address)):
        raise OSError(winsock.WSAGetLastError(), 'connect')
    return socket.socket(1, 1, 0, fileno=made)
"
} else {
    r"
import socket
def connect_unix(path):
    s = socket.socket(socket.AF_UNIX)
    s.connect(path)
    return s
"
};

/// `script` for a python child whose output a test reads byte by byte: on Windows python would write `\r\n` for `\n`.
pub fn python_script(script: &str) -> String {
    if cfg!(windows) {
        format!(
            "import sys\nfor _s in (sys.stdin, sys.stdout, sys.stderr): _s.reconfigure(newline='\\n', encoding='utf-8')\n{script}"
        )
    } else {
        script.to_string()
    }
}

/// Polls `done` every 20 ms for up to `within`, and panics naming `what` when it never holds.
pub fn wait_until(what: &str, within: std::time::Duration, mut done: impl FnMut() -> bool) {
    let until = std::time::Instant::now() + within;
    while std::time::Instant::now() < until {
        if done() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(done(), "timed out after {within:?} waiting for: {what}");
}

/// Whether the pid names a live process (a zombie counts: it has not been reaped).
pub fn pid_alive(pid: u32) -> bool {
    // Signal 0 sends nothing; it only asks whether the pid exists.
    collide_host::os::process::send_signal(pid, 0).is_ok()
}

/// A grandchild a test's child starts in the background and writes the pid of to `pid_file` (`sleep 30 & echo $! >
/// file`). It stops the grandchild when the test ends, also on a panic, so no pipe it holds outlives the test.
pub struct Grandchild {
    pid_file: PathBuf,
    started: Option<(u32, u64)>,
}

impl Grandchild {
    pub fn new(pid_file: PathBuf) -> Grandchild {
        Grandchild {
            pid_file,
            started: None,
        }
    }

    /// The pid the child wrote, waited for up to `within`; its start time is kept for the stop.
    pub fn pid(&mut self, within: std::time::Duration) -> u32 {
        let file = self.pid_file.clone();
        let read = move || fs::read_to_string(&file).ok()?.trim().parse::<u32>().ok();
        wait_until("the grandchild's pid file", within, || read().is_some());
        let pid = read().expect("the pid file was read just above");
        let started = collide_host::sysproc::start_time_us(pid).expect("the grandchild is running");
        self.started = Some((pid, started));
        pid
    }
}

impl Drop for Grandchild {
    fn drop(&mut self) {
        if let Some((pid, started)) = self.started {
            signal_if_same(pid, started, collide_host::os::process::SIGKILL);
        } else if let Some(pid) = fs::read_to_string(&self.pid_file)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
        {
            // The test ended before it read the pid: the file is its own child's, written a moment ago.
            let _ = collide_host::os::process::send_signal(pid, collide_host::os::process::SIGKILL);
        }
    }
}

/// A `claude` in `dir` whose `--version` writes its pid to `dir/version.pid`, then waits for `dir/release` and prints a
/// version. It waits for up to 60 s and ends sooner only when something ends it: a test that reads the version of it
/// and ends the read early has ended it by that. `dir/ran` is written first, so a test sees whether it ever started.
pub fn claude_waiting_for_release(dir: &Path) {
    let body = format!(
        "#!/bin/sh\necho started > '{ran}'\necho $$ > '{pid}'\ni=0\n\
         while [ ! -f '{release}' ] && [ $i -lt 600 ]; do /bin/sleep 0.1; i=$((i+1)); done\n\
         echo '2.1.324 (Claude Code)'\n",
        ran = dir.join("ran").display(),
        pid = dir.join("version.pid").display(),
        release = dir.join("release").display(),
    );
    write_executable(&dir.join("claude"), &body);
}

/// The command lines of the processes whose command line names `root`, from the process table (read only).
pub fn processes_naming(root: &Path) -> Vec<String> {
    let mut ps = Command::new("/bin/ps");
    ps.env_clear().args(["-axo", "pid=,command="]);
    #[cfg(windows)]
    let mut ps = {
        drop(ps);
        let mut shell = Command::new("powershell.exe");
        shell.args([
            "-NoProfile",
            "-Command",
            "Get-CimInstance Win32_Process | ForEach-Object { \"$($_.ProcessId) $($_.CommandLine)\" }",
        ]);
        shell
    };
    let listing = ps.output().expect("ps runs");
    String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter(|line| line.contains(root.to_str().unwrap()))
        .map(|line| line.trim().to_string())
        .collect()
}

/// Sends `signal` to `pid` only when the process there started at `started_us`, so a pid that was reused is never hit.
pub fn signal_if_same(pid: u32, started_us: u64, signal: i32) {
    if collide_host::sysproc::start_time_us(pid) == Some(started_us) {
        let _ = collide_host::os::process::send_signal(pid, signal);
    }
}

/// Stops the child of a shim that a test started, by the identity file the shim wrote (`child.json`): its process
/// group first (the child is a session leader), then the pid, each only if the start time still matches.
pub fn kill_child_of(run_dir: &Path) {
    let Ok(text) = fs::read_to_string(run_dir.join("child.json")) else {
        return;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let Some(identity) = collide_host::shim::ChildIdentity::from_json(&value) else {
        return;
    };
    if collide_host::sysproc::start_time_us(identity.pid) == Some(identity.started_unix_us) {
        // The pid's start time matched the one the shim recorded, so it is that child, and it is a session leader (the
        // shim made it one), so its group id is its pid.
        let _ = collide_host::os::process::signal_group(
            identity.pid,
            collide_host::os::process::SIGKILL,
        );
        let _ = collide_host::os::process::send_signal(
            identity.pid,
            collide_host::os::process::SIGKILL,
        );
    }
}

/// A `collide shim` process that a test started in a folder of its own. `Drop` continues it (in case a test stopped it),
/// kills it, reaps it, and stops its child by `child.json`. It signals nothing else.
pub struct ShimProc {
    pub dir: PathBuf,
    child: Option<std::process::Child>,
}

impl ShimProc {
    /// Starts `collide shim <dir>` with an environment of the test's own (`HOME` and `COLLIDE_DAEMON_ROOT` in `root`).
    /// `spec.json` is already in `dir`.
    pub fn start(root: &TempRoot, dir: &Path) -> ShimProc {
        let child = collide_host::os::process::keep_system_env(
            Command::new(env!("CARGO_BIN_EXE_collide"))
                .env_clear()
                .arg("shim")
                .arg(dir)
                .env("PATH", "/usr/bin:/bin")
                .env("HOME", root.path())
                .env("COLLIDE_DAEMON_ROOT", root.path())
                // What a daemon gives each shim it starts: a stop never sweeps a runtime process.
                .env("COLLIDE_RUNTIME", "1")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null()),
        )
        .spawn()
        .expect("collide shim starts");
        ShimProc {
            dir: dir.to_path_buf(),
            child: Some(child),
        }
    }

    pub fn pid(&self) -> u32 {
        self.child.as_ref().expect("not reaped").id()
    }

    /// The shim's exit status once it has ended, within `within`.
    pub fn wait_exit(&mut self, within: std::time::Duration) -> Option<std::process::ExitStatus> {
        let until = std::time::Instant::now() + within;
        loop {
            if let Some(status) = self.child.as_mut()?.try_wait().unwrap() {
                return Some(status);
            }
            if std::time::Instant::now() >= until {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// Sends `signal` to this shim.
    pub fn signal(&self, signal: i32) {
        let _ = collide_host::os::process::send_signal(self.pid(), signal);
    }
}

impl Drop for ShimProc {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            #[cfg(unix)]
            let _ = collide_host::os::process::send_signal(child.id(), libc::SIGCONT);
            let _ = child.kill();
            let _ = child.wait();
        }
        kill_child_of(&self.dir);
    }
}

// ---- the daemon over its socket -----------------------------------------------------------------------------------

/// The daemon's `daemon.status` over its real socket, with the token from its token file. `None` when nothing answers.
pub fn daemon_status(paths: &collide_host::daemon::DaemonPaths) -> Option<serde_json::Value> {
    use std::io::{BufRead, BufReader, Write};
    let stream = collide_host::os::net::UnixStream::connect(&paths.socket).ok()?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .ok()?;
    let token = fs::read_to_string(&paths.token_file).ok()?;
    let mut writer = stream.try_clone().ok()?;
    let mut reader = BufReader::new(stream);
    let mut ask = |id: u64, method: &str, params: serde_json::Value| -> Option<serde_json::Value> {
        let request =
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writer.write_all(format!("{request}\n").as_bytes()).ok()?;
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        serde_json::from_str(&line).ok()
    };
    ask(
        1,
        "initialize",
        serde_json::json!({"protocol": 1, "token": token.trim()}),
    )?;
    Some(ask(2, "daemon.status", serde_json::json!({}))?["result"].clone())
}

/// Stops the daemon a `collide` command started under the test's own root, when the test ends: by the pid that daemon
/// reports on the test's own socket, and no other. It waits, up to ten seconds, for the process to be gone.
pub struct DaemonStop(pub collide_host::daemon::DaemonPaths);

impl Drop for DaemonStop {
    fn drop(&mut self) {
        let pid = daemon_status(&self.0)
            .and_then(|status| status["pid"].as_u64())
            .map(|pid| pid as u32);
        if let Some(pid) = pid {
            let _ = collide_host::os::process::send_signal(pid, collide_host::os::process::SIGTERM);
            wait_until(
                "the daemon ends",
                std::time::Duration::from_secs(10),
                || !pid_alive(pid),
            );
        }
    }
}
