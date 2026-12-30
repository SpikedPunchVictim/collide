//! Stopping a phase that retries before its first model answer (`ts-0347-ms`): runs fake Claude under the real shim
//! and daemon phases, checking a fake agent that only retries (with and without refused hosts), one that answers late
//! but in time, and one that retries after its first answer.

use super::common::procs::Guarded;
use super::common::{TempRoot, kill_child_of, signal_if_same, wait_until};
use super::fake::fake_claude_script;
use super::host_allows::stream_named;
use collide_core::adapter::AgentSession;
use collide_core::agent::SessionStart;
use collide_core::state::PhaseState;
use collide_host::adapters::claude::session::ClaudeSession;
use collide_host::agent_feed::AgentFeed;
use collide_host::base_env::CaptureOptions;
use collide_host::daemon::{Daemon, DaemonOptions, DaemonPaths};
use collide_host::phases::{
    PhaseKey, PhaseOptions, PhaseSpec, RETRY_BEFORE_ANSWER_WAIT, START_WAIT,
};
use collide_host::shim::{ChildStdio, files};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);

fn unique_run(name: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "test-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    )
}

struct Cleanup {
    dirs: Vec<PathBuf>,
    shims: Vec<(u32, u64)>,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for (pid, started) in &self.shims {
            signal_if_same(*pid, *started, collide_host::os::process::SIGCONT);
            signal_if_same(*pid, *started, collide_host::os::process::SIGKILL);
        }
        for dir in &self.dirs {
            kill_child_of(dir);
        }
    }
}

struct Rig {
    root: TempRoot,
    cleanup: Cleanup,
    daemon: Daemon,
}

impl Rig {
    fn new(retry_wait: Duration) -> Rig {
        let root = TempRoot::new();
        let paths = DaemonPaths::under(root.path());
        let shell = root
            .script("fake-shell", "#!/bin/sh\neval \"$4\"\n")
            .to_str()
            .unwrap()
            .to_string();
        let mut options = DaemonOptions::new(paths.clone(), shell, Box::new(std::io::sink()));
        options.process_tree = super::common::test_process_tree();
        options.capture = CaptureOptions {
            timeout: Duration::from_secs(10),
            cap_bytes: 1024 * 1024,
            fallback: BTreeMap::from([(
                "PATH".to_string(),
                super::common::SYSTEM_PATH.to_string(),
            )]),
        };
        options.shim_exe = Some(PathBuf::from(env!("CARGO_BIN_EXE_collide")));
        options.processes = Arc::new(Guarded::under(paths.runs_dir, Vec::new()));
        options.phases = PhaseOptions {
            retry_before_answer_wait: retry_wait,
            lost_grace: Duration::from_millis(200),
            poll: Duration::from_millis(25),
            ..PhaseOptions::default()
        };
        let daemon = Daemon::start(options).expect("the daemon starts");
        Rig {
            root,
            cleanup: Cleanup {
                dirs: Vec::new(),
                shims: Vec::new(),
            },
            daemon,
        }
    }

    fn phase_dir(&self, run: &str, phase: &str) -> PathBuf {
        DaemonPaths::under(self.root.path())
            .runs_dir
            .join(run)
            .join(phase)
    }

    fn start(&mut self, run: &str, phase: &str, steps: &[Value]) -> PhaseKey {
        let key = PhaseKey::new(run, phase).expect("a good name");
        let recording = stream_named(&self.root, &format!("{run}-{phase}.jsonl"), steps);
        let dir = self.phase_dir(run, phase);
        let session: Box<dyn AgentSession + Send> =
            Box::new(ClaudeSession::new(SessionStart::Assign {
                uuid: "7c1b0e52-9f3a-4d2e-8b61-0a5d3c9e4f17".into(),
            }));
        let feed = AgentFeed::new(session, &dir).close_after_turn();
        let spec = PhaseSpec {
            program: super::common::python().into(),
            args: vec![
                fake_claude_script().display().to_string(),
                recording.display().to_string(),
            ],
            env: BTreeMap::from([
                ("PATH".to_string(), super::common::SYSTEM_PATH.to_string()),
                ("HOME".to_string(), self.root.path().display().to_string()),
                (
                    "COLLIDE_DAEMON_ROOT".to_string(),
                    self.root.path().display().to_string(),
                ),
            ]),
            cwd: self.root.path().to_path_buf(),
            stdio: ChildStdio::Pipes,
        };
        let phases = self.daemon.phases();
        phases
            .start_agent_phase(&key, &spec, feed)
            .expect("the phase starts");
        self.cleanup.dirs.push(dir);
        let mut pid = None;
        wait_until("the shim's pid is known", PATIENCE, || {
            pid = phases.shim_pid(&key);
            pid.is_some()
        });
        if let Some(started) = collide_host::sysproc::start_time_us(pid.unwrap()) {
            self.cleanup.shims.push((pid.unwrap(), started));
        }
        phases.send_turn(&key, "go").expect("the turn is sent");
        key
    }

    fn wait_state(&self, key: &PhaseKey, want: fn(&PhaseState) -> bool, what: &str) {
        let phases = self.daemon.phases();
        wait_until(what, PATIENCE, || {
            phases.state(key).is_some_and(|state| want(&state))
        });
    }

    fn failure_of(&self, key: &PhaseKey) -> Option<String> {
        self.daemon
            .store()
            .phase_record(&key.run, &key.phase)
            .expect("phase record reads")
            .and_then(|record| record.failure)
    }
}

fn retry_step(attempt: u64) -> Value {
    json!({
        "say": {
            "type": "system",
            "subtype": "api_retry",
            "attempt": attempt,
            "max_retries": 10,
            "error": "unknown"
        }
    })
}

#[test]
fn retry_before_answer_wait_is_longer_than_start_wait() {
    assert!(RETRY_BEFORE_ANSWER_WAIT > START_WAIT);
}

#[test]
fn a_phase_that_only_retries_is_stopped_with_host_failure_message() {
    let mut rig = Rig::new(Duration::from_millis(400));
    let run = unique_run("only-retries");
    let key = rig.start(
        &run,
        "work",
        &[
            json!({ "init": true }),
            retry_step(1),
            json!({ "sleep": 0.1 }),
            retry_step(2),
            json!({ "sleep": 30 }),
        ],
    );
    rig.wait_state(
        &key,
        |s| matches!(s, PhaseState::Failed { .. }),
        "the phase fails",
    );
    let failure = rig.failure_of(&key).expect("failure message is stored");
    assert!(
        failure.contains("profile") && failure.contains("hosts list"),
        "unexpected failure message: {failure}"
    );
    assert!(
        !failure.contains("refused hosts"),
        "should not list refused hosts when there are none: {failure}"
    );
}

#[test]
fn a_phase_that_only_retries_names_refused_hosts_from_egress_log() {
    let mut rig = Rig::new(Duration::from_millis(800));
    let run = unique_run("refused-hosts");
    let phase_dir = rig.phase_dir(&run, "work");
    let key = rig.start(
        &run,
        "work",
        &[
            json!({ "init": true }),
            retry_step(1),
            json!({ "sleep": 30 }),
        ],
    );
    fs::write(
        phase_dir.join(files::EGRESS_LOG),
        concat!(
            r#"{"host":"allowed.example.com","outcome":"allowed","unix_ms":10}"#,
            "\n",
            r#"{"host":"api.anthropic.com","outcome":"denied","reason":"not allowed","unix_ms":11}"#,
            "\n",
            r#"{"host":"auth.example.com","outcome":"daemon_down","reason":"daemon down","unix_ms":12}"#,
            "\n",
            r#"{"host":"api.anthropic.com","outcome":"denied","reason":"not allowed","unix_ms":13}"#,
            "\n",
        ),
    )
    .unwrap();
    rig.wait_state(
        &key,
        |s| matches!(s, PhaseState::Failed { .. }),
        "the phase fails",
    );
    let failure = rig.failure_of(&key).expect("failure message is stored");
    assert!(
        failure.contains("profile") && failure.contains("hosts list"),
        "unexpected failure message: {failure}"
    );
    assert!(
        failure.contains("api.anthropic.com") && failure.contains("auth.example.com"),
        "missing refused hosts in: {failure}"
    );
    assert!(
        !failure.contains("allowed.example.com"),
        "should not name allowed host in: {failure}"
    );
}

#[test]
fn a_phase_that_answers_late_but_in_time_ends_cleanly() {
    let mut rig = Rig::new(Duration::from_millis(1500));
    let run = unique_run("answers-late");
    let key = rig.start(
        &run,
        "work",
        &[
            json!({ "init": true }),
            retry_step(1),
            json!({ "sleep": 0.2 }),
            json!({ "assistant": "finally answered" }),
            json!({ "sleep": 1.8 }),
            json!({ "result": { "subtype": "success", "text": "done" } }),
            json!({ "wait_eof": true }),
        ],
    );
    rig.wait_state(
        &key,
        |s| matches!(s, PhaseState::Ended {}),
        "the phase ends cleanly",
    );
    assert_eq!(rig.failure_of(&key), None);
}

#[test]
fn a_phase_that_retries_after_its_first_answer_never_triggers_the_rule() {
    let mut rig = Rig::new(Duration::from_millis(400));
    let run = unique_run("retry-after-answer");
    let key = rig.start(
        &run,
        "work",
        &[
            json!({ "init": true }),
            json!({ "assistant": "first answer" }),
            retry_step(1),
            json!({ "sleep": 0.8 }),
            retry_step(2),
            json!({ "result": { "subtype": "success", "text": "done" } }),
            json!({ "wait_eof": true }),
        ],
    );
    rig.wait_state(
        &key,
        |s| matches!(s, PhaseState::Ended {}),
        "the phase ends cleanly",
    );
    assert_eq!(rig.failure_of(&key), None);
}
