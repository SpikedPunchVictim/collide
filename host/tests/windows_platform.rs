//! What the platform layer gives on Windows (`collide_host::os`), over real programs of the system, so that nothing here
//! needs a Unix shell: a child's tree, a terminal, a private file, the credential store, a listening socket. The same
//! promises are tested on Unix by the suites that run scripts (`shim_child`, `stop`, `auth`, `listeners`).
#![cfg(windows)]

mod common;

use collide_core::shim::ExitEnd;
use collide_host::auth::daemon_uid;
use collide_host::os::{self, fs as os_fs, process, system};
use collide_host::secret_store::{CredentialManager, Secret, SecretStore};
use collide_host::shim::{ChildStdio, Limits, Shim, ShimOutcome, ShimSpec, files};
use collide_host::sysproc;
use common::{TempRoot, mode_of, owner_of, pid_alive, wait_until};
use std::collections::BTreeMap;
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CMD: &str = r"C:\Windows\System32\cmd.exe";
const WAIT: Duration = Duration::from_secs(20);

fn shim_of(root: &Path, args: &[&str], stdio: ChildStdio) -> Shim {
    let spec = ShimSpec {
        program: CMD.into(),
        args: args.iter().map(|word| word.to_string()).collect(),
        // No system variable is given: the platform layer adds the few a program needs to start.
        env: BTreeMap::from([("COLLIDE_RUN".to_string(), "run-of-the-test".to_string())]),
        cwd: root.to_path_buf(),
        run_dir: root.to_path_buf(),
        stdio,
        daemon: None,
        containment: None,
    };
    Shim::start(&spec, Limits::default()).expect("the shim starts cmd")
}

fn finish(shim: Shim) -> ShimOutcome {
    shim.finish().expect("the child is reaped")
}

#[test]
fn a_childs_output_and_exit_code_come_through_its_pipes() {
    let root = TempRoot::new();
    let shim = shim_of(
        root.path(),
        &["/d", "/c", "echo %COLLIDE_RUN%& exit 7"],
        ChildStdio::Pipes,
    );
    let outcome = finish(shim);
    assert_eq!(outcome.keeper.record().end, ExitEnd::Exited { code: 7 });
    let out = fs::read_to_string(root.join(files::STDOUT_LOG)).unwrap();
    assert_eq!(out.trim_end(), "run-of-the-test");
}

#[test]
fn a_child_in_a_terminal_writes_to_it_and_its_exit_code_is_kept() {
    let root = TempRoot::new();
    let shim = shim_of(
        root.path(),
        &["/d", "/c", "echo in a terminal& exit 3"],
        ChildStdio::Pty { rows: 24, cols: 80 },
    );
    let outcome = finish(shim);
    assert_eq!(outcome.keeper.record().end, ExitEnd::Exited { code: 3 });
    let out = fs::read(root.join(files::STDOUT_LOG)).unwrap();
    let out = String::from_utf8_lossy(&out);
    assert!(out.contains("in a terminal"), "{out:?}");
}

#[test]
fn a_terminal_takes_another_size_until_its_child_is_gone() {
    let root = TempRoot::new();
    let shim = shim_of(
        root.path(),
        // `pause` waits for a key, so the size is changed before `mode` reads it.
        &["/d", "/c", "echo ready& pause >nul& mode con"],
        ChildStdio::Pty { rows: 24, cols: 80 },
    );
    let shown = || String::from_utf8_lossy(&shim.ring_snapshot()).into_owned();
    wait_until("the prompt", WAIT, || shown().contains("ready"));
    assert!(shim.resize(0, 50).is_err());
    shim.resize(132, 50).unwrap();
    shim.write_to_child(b"x").unwrap();
    wait_until("the size", WAIT, || shown().contains("132"));
    assert!(shown().contains("50"), "{}", shown());
    shim.finish().unwrap();
    assert!(shim.resize(80, 24).is_err());
}

/// The pids of the processes below `pid`.
fn below(pid: u32) -> Vec<u32> {
    let mut found = vec![pid];
    let all = system::all_pids().unwrap();
    loop {
        let more: Vec<u32> = all
            .iter()
            .copied()
            .filter(|p| !found.contains(p))
            .filter(|&p| sysproc::parent_pid(p).is_some_and(|parent| found.contains(&parent)))
            .collect();
        if more.is_empty() {
            return found[1..].to_vec();
        }
        found.extend(more);
    }
}

#[test]
fn a_signal_to_a_group_ends_the_whole_tree_and_names_the_signal() {
    let mut command = Command::new(CMD);
    command
        .args(["/d", "/c", "ping -n 60 127.0.0.1 >nul & rem"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = process::spawn_in_session(&mut command).unwrap();
    let pid = child.id();
    wait_until("ping starts", WAIT, || !below(pid).is_empty());
    let tree = below(pid);

    process::signal_group(pid, process::SIGTERM).unwrap();

    let status = child.wait().unwrap();
    assert_eq!(process::ending_signal(&status), Some(process::SIGTERM));
    wait_until("the tree ends", WAIT, || {
        tree.iter().all(|&pid| !pid_alive(pid))
    });
    process::forget_group(pid);
}

#[test]
fn a_childs_environment_parent_and_start_time_are_read_from_the_process() {
    let mut command = Command::new(CMD);
    command
        .args(["/d", "/c", "ping -n 60 127.0.0.1 >nul & rem"])
        .env("COLLIDE_RUN", "marked")
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    let mut child = process::spawn_in_session(&mut command).unwrap();
    let pid = child.id();
    let record = sysproc::record_of(pid).expect("a record");
    assert_eq!(record.parent, std::process::id());
    assert_eq!(record.uid, daemon_uid());
    assert_eq!(sysproc::start_time_us(pid), Some(record.started_us));
    let vars = format!("{:?}", sysproc::env_vars_of(pid, &["COLLIDE_RUN"]));
    assert!(vars.contains("marked"), "{vars}");
    process::kill_group(pid);
    child.wait().unwrap();
    process::forget_group(pid);
}

#[test]
fn a_private_file_lets_in_nobody_else_and_the_check_sees_one_that_does() {
    let root = TempRoot::new();
    let file = root.join("token");
    fs::write(&file, "secret").unwrap();
    os_fs::set_mode(&file, 0o600).unwrap();
    assert_eq!(mode_of(&file), 0o600);
    assert_eq!(owner_of(&file), daemon_uid());

    // Everyone (S-1-1-0) may read it now.
    let status = Command::new(r"C:\Windows\System32\icacls.exe")
        .arg(&file)
        .args(["/grant", "*S-1-1-0:R"])
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    assert_ne!(mode_of(&file) & 0o077, 0);
}

#[test]
fn a_rename_replaces_a_file_that_is_open() {
    let root = TempRoot::new();
    let (new, old) = (root.join("new"), root.join("old"));
    fs::write(&new, "new").unwrap();
    fs::write(&old, "old").unwrap();
    let _open = fs::File::open(&old).unwrap();
    os_fs::rename(&new, &old).unwrap();
    assert_eq!(fs::read_to_string(&old).unwrap(), "new");
}

#[test]
fn a_secret_is_kept_read_and_removed_in_the_credential_manager() {
    // A service of the test's own: nothing of the person's is under it.
    let store = CredentialManager::with_service(&format!("collide-test-{}", std::process::id()));
    assert!(!store.contains("item").unwrap());
    store
        .set("item", &Secret::new("välue".to_string()))
        .unwrap();
    let kept = store.get("item").map(|secret| secret.expose().to_string());
    store.delete("item").unwrap();
    assert_eq!(kept.unwrap(), "välue");
    assert!(!store.contains("item").unwrap());
    store.delete("item").unwrap();
}

#[test]
fn a_listening_port_is_found_by_the_pid_that_holds_it() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let found = system::listening_ports(std::process::id()).unwrap();
    assert!(
        found
            .iter()
            .any(|(address, p)| *p == port && address.is_loopback()),
        "{found:?}"
    );
}

#[test]
fn the_persons_environment_has_a_path_and_a_home() {
    let own = BTreeMap::from([("PATH".to_string(), r"C:\first".to_string())]);
    let env = system::user_environment(&own);
    assert!(env["PATH"].starts_with(r"C:\first;"), "{}", env["PATH"]);
    assert!(Path::new(&env["HOME"]).is_dir());
    assert!(
        env.keys()
            .any(|name| name.eq_ignore_ascii_case("SystemRoot"))
    );
}

#[test]
fn the_clocks_go_forward_and_random_bytes_differ() {
    let (awake, all) = (system::awake_nanos(), system::continuous_nanos());
    let until = Instant::now() + Duration::from_millis(60);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(system::awake_nanos() > awake);
    assert!(system::continuous_nanos() > all);
    let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
    os::random_bytes(&mut a).unwrap();
    os::random_bytes(&mut b).unwrap();
    assert_ne!(a, b);
}
