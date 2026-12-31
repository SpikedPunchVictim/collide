//! End-to-end daemon tests for interactive session queues and `collide queue` commands (0.11; revision 35; ts-0463-jg).

mod common;

use collide_core::owner::{
    RunGetParams, RunGetResult, RunMode, RunStartParams, RunStartResult,
    SessionQueueAddParams, SessionQueueDoneParams, SessionQueueEntryResult,
    SessionQueueListParams, SessionQueueListResult, SessionQueueNextParams, SessionQueueNextResult,
    SessionQueueStatus, TaskApplyParams, TaskApplyResult, TaskGetParams, TaskGetResult, code,
};
use collide_core::provider::{ApplyParams, ApplyResult};
use collide_core::state::RunState;
use collide_host::auth::ProcessTree;
use collide_host::owner_client::ClientError;
use common::config_fixture::Fixture;
use common::{StopsAtThisTest, clean_shell_with_path, wait_until, write_executable};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(30);

const FAKE_CLAUDE: &str = r#"#!/usr/bin/python3 -u
import os, sys, time
if sys.argv[1:] == ["--version"]:
    print("2.1.325 (Claude Code)")
    sys.exit(0)
home = os.environ["HOME"]
if "-p" in sys.argv or "--print" in sys.argv:
    open(f"{home}/headless-started", "w").close()
    time.sleep(30)
    sys.exit(0)
open(f"{home}/interactive-started", "w").close()
import tty
tty.setraw(0)
os.write(1, b"ready;")
while True:
    b = os.read(0, 1)
    if not b:
        break
    if b == b"q":
        sys.exit(0)
"#;

#[derive(Default, Clone)]
struct Spoof {
    run: Option<String>,
    desk_session: Option<String>,
}

struct SessionTree {
    inner: StopsAtThisTest,
    spoof: Arc<Mutex<Spoof>>,
}

impl ProcessTree for SessionTree {
    fn parent(&self, pid: u32) -> Option<u32> {
        self.inner.parent(pid)
    }

    fn run_marker(&self, pid: u32) -> Option<String> {
        if pid == std::process::id() {
            return self.spoof.lock().unwrap().run.clone();
        }
        self.inner.run_marker(pid)
    }

    fn is_desk(&self, pid: u32) -> bool {
        if pid == std::process::id() && self.spoof.lock().unwrap().desk_session.is_some() {
            return true;
        }
        self.inner.is_desk(pid)
    }

    fn desk_session(&self, pid: u32) -> Option<String> {
        if pid == std::process::id() {
            return self.spoof.lock().unwrap().desk_session.clone();
        }
        self.inner.desk_session(pid)
    }

    fn is_app(&self, pid: u32) -> bool {
        self.inner.is_app(pid)
    }
}

fn setup() -> (Fixture, Arc<Mutex<Spoof>>) {
    let spoof = Arc::new(Mutex::new(Spoof::default()));
    let spoof_for_tree = spoof.clone();
    let fixture = Fixture::with_options(move |opts| {
        let root = PathBuf::from(opts.home.clone().expect("fixture sets home"));
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        write_executable(&bin.join("claude"), FAKE_CLAUDE);
        opts.shell = clean_shell_with_path(&root, &bin);
        opts.shim_exe = Some(PathBuf::from(env!("CARGO_BIN_EXE_collide")));
        opts.process_tree = Some(Arc::new(SessionTree {
            inner: StopsAtThisTest::new(),
            spoof: spoof_for_tree,
        }));
    });
    fixture.write_user(
        "models.yaml",
        "tools:\n  claude:\n    fast: { name: haiku }\n    strong: { name: opus }\n",
    );
    fixture.write("README.md", "hello\n");
    fixture.commit();
    (fixture, spoof)
}

fn create_scratch_task(fixture: &Fixture, prompt: &str) -> String {
    let mut client = fixture.client();
    let created: TaskApplyResult = client
        .call(
            "task.apply",
            &TaskApplyParams {
                board: fixture.board(),
                source: Some("scratch".to_string()),
                apply: ApplyParams {
                    actor: None,
                    op: "create".to_string(),
                    id: None,
                    args: BTreeMap::from([("prompt".to_string(), json!(prompt))]),
                    version: None,
                    checkout: None,
                },
                commit: false,
            },
            Some(ANSWER),
        )
        .unwrap();
    match created.result.expect("scratch task applied") {
        ApplyResult::Ok { task, .. } => task.key,
        other => panic!("unexpected apply result: {other:?}"),
    }
}

fn start_run(fixture: &Fixture, task_key: &str, mode: RunMode) -> String {
    let mut client = fixture.client();
    let started: RunStartResult = client
        .call(
            "run.start",
            &RunStartParams {
                approved_external: Vec::new(),
                board: fixture.board(),
                tasks: vec![task_key.to_string()],
                workflow: None,
                line: None,
                launch: BTreeMap::new(),
                profile: None,
                view: None,
                mode,
                budget_usd: None,
                guard_mode: None,
                presence: Default::default(),
            },
            Some(ANSWER),
        )
        .unwrap();
    match started {
        RunStartResult::Started { run } => run,
        RunStartResult::Refused { problems } => panic!("refused: {problems:?}"),
    }
}

#[test]
fn interactive_session_and_desk_queues_are_isolated_leave_task_status_and_refuse_other_callers() {
    let (fixture, spoof) = setup();
    let task_key = create_scratch_task(&fixture, "Keep my status untouched");
    let queued_task = create_scratch_task(&fixture, "Referenced by queue entry only");
    let before_queued: TaskGetResult = fixture
        .client()
        .call(
            "task.get",
            &TaskGetParams {
                board: fixture.board(),
                id: queued_task.clone(),
                checkout: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let status_before = before_queued.task.expect("task exists").state.status.clone();

    // 1. CLI outside any session is refused with NOT_PERMITTED.
    let err = fixture
        .client()
        .call::<_, SessionQueueListResult>(
            "session_queue.list",
            &SessionQueueListParams {},
            Some(ANSWER),
        )
        .unwrap_err();
    assert!(
        matches!(err, ClientError::Rpc(ref e) if e.code == code::NOT_PERMITTED && e.message.contains("interactive session")),
        "{err:?}"
    );

    // 2. Desk session adds and lists on its own session; cannot pass a `session` field.
    let desk_session = format!("desk-{}", fixture.board());
    {
        let mut s = spoof.lock().unwrap();
        s.run = None;
        s.desk_session = Some(desk_session.clone());
    }
    let bad_params = fixture
        .client()
        .call::<_, SessionQueueEntryResult>(
            "session_queue.add",
            &json!({ "session": "other", "text": "nope" }),
            Some(ANSWER),
        )
        .unwrap_err();
    assert!(
        matches!(bad_params, ClientError::Rpc(ref e) if e.code == code::INVALID_PARAMS),
        "{bad_params:?}"
    );
    let desk_added: SessionQueueEntryResult = fixture
        .client()
        .call(
            "session_queue.add",
            &SessionQueueAddParams {
                task: Some(task_key.clone()),
                text: "desk entry".to_string(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(desk_added.entry.session, desk_session);
    assert_eq!(desk_added.entry.status, SessionQueueStatus::Queued);

    // 3. Start an interactive New session run; its agent has its own isolated queue.
    spoof.lock().unwrap().desk_session = None;
    let interactive_run = start_run(&fixture, &task_key, RunMode::Interactive);
    let interactive_started = PathBuf::from(fixture.home()).join("interactive-started");
    wait_until("interactive claude started", ANSWER, || {
        interactive_started.is_file()
    });
    spoof.lock().unwrap().run = Some(interactive_run.clone());

    // Cannot see the Desk's entry.
    let initial: SessionQueueListResult = fixture
        .client()
        .call(
            "session_queue.list",
            &SessionQueueListParams {},
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(initial.session, interactive_run);
    assert!(initial.entries.is_empty());

    // Cannot mark the Desk's entry done.
    let cross_err = fixture
        .client()
        .call::<_, SessionQueueEntryResult>(
            "session_queue.done",
            &SessionQueueDoneParams {
                id: Some(desk_added.entry.id.clone()),
            },
            Some(ANSWER),
        )
        .unwrap_err();
    assert!(
        matches!(cross_err, ClientError::Rpc(ref e) if e.code == code::NOT_FOUND),
        "{cross_err:?}"
    );

    // Interactive session adds, takes next, marks done (task status stays unchanged!).
    let run_added: SessionQueueEntryResult = fixture
        .client()
        .call(
            "session_queue.add",
            &SessionQueueAddParams {
                task: Some(queued_task.clone()),
                text: "interactive entry".to_string(),
            },
            Some(ANSWER),
        )
        .unwrap();
    let started: SessionQueueNextResult = fixture
        .client()
        .call(
            "session_queue.next",
            &SessionQueueNextParams {},
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        started.entry.as_ref().map(|e| (e.id.as_str(), e.status)),
        Some((run_added.entry.id.as_str(), SessionQueueStatus::InProgress))
    );
    let finished: SessionQueueEntryResult = fixture
        .client()
        .call(
            "session_queue.done",
            &SessionQueueDoneParams {
                id: Some(run_added.entry.id.clone()),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(finished.entry.status, SessionQueueStatus::Done);

    // Queue is now empty of queued work; calling next returns None and does NOT end the session.
    let empty: SessionQueueNextResult = fixture
        .client()
        .call(
            "session_queue.next",
            &SessionQueueNextParams {},
            Some(ANSWER),
        )
        .unwrap();
    assert!(empty.entry.is_none());
    let run_state: RunGetResult = fixture
        .client()
        .call(
            "run.get",
            &RunGetParams {
                run: interactive_run.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(
        matches!(run_state.summary.state, RunState::Running { .. }),
        "empty queue must not end session: {:?}",
        run_state.summary.state
    );

    // Task status is completely untouched by `done`.
    let after_task: TaskGetResult = fixture
        .client()
        .call(
            "task.get",
            &TaskGetParams {
                board: fixture.board(),
                id: queued_task.clone(),
                checkout: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        after_task.task.expect("task exists").state.status,
        status_before
    );

    // Stop the interactive run cleanly as CLI (not as the run's own agent).
    spoof.lock().unwrap().run = None;
    let _: serde_json::Value = fixture
        .client()
        .call(
            "run.stop",
            &json!({ "run": interactive_run, "grace_secs": 1 }),
            Some(ANSWER),
        )
        .expect("stop interactive run");
    wait_until("interactive run stopped", ANSWER, || {
        let g: RunGetResult = fixture
            .client()
            .call(
                "run.get",
                &RunGetParams {
                    run: interactive_run.clone(),
                },
                Some(ANSWER),
            )
            .unwrap();
        !matches!(
            g.summary.state,
            RunState::Running { .. } | RunState::Paused { .. }
        )
    });

    // A stopped interactive run is retained in memory for review, but may no longer use the session queue.
    spoof.lock().unwrap().run = Some(interactive_run.clone());
    let stopped_err = fixture
        .client()
        .call::<_, SessionQueueListResult>(
            "session_queue.list",
            &SessionQueueListParams {},
            Some(ANSWER),
        )
        .unwrap_err();
    assert!(
        matches!(stopped_err, ClientError::Rpc(ref e) if e.code == code::NOT_PERMITTED && e.message.contains("not a live interactive session")),
        "stopped interactive run must be refused: {stopped_err:?}"
    );
    spoof.lock().unwrap().run = None;

    // 4. Workflow (headless) run's agent is refused for add, done, list, and next.
    let task_key_2 = create_scratch_task(&fixture, "Headless task");
    let headless_run = start_run(&fixture, &task_key_2, RunMode::Headless);
    spoof.lock().unwrap().run = Some(headless_run.clone());
    for (method, params) in [
        ("session_queue.add", json!({ "text": "from headless" })),
        ("session_queue.list", json!({})),
        ("session_queue.next", json!({})),
        ("session_queue.done", json!({ "id": desk_added.entry.id })),
    ] {
        let err = fixture
            .client()
            .call::<_, serde_json::Value>(method, &params, Some(ANSWER))
            .unwrap_err();
        assert!(
            matches!(err, ClientError::Rpc(ref e) if e.code == code::NOT_PERMITTED && e.message.contains("workflow run")),
            "{method}: {err:?}"
        );
    }
    spoof.lock().unwrap().run = None;
    let _: serde_json::Value = fixture
        .client()
        .call(
            "run.stop",
            &json!({ "run": headless_run }),
            Some(ANSWER),
        )
        .expect("stop headless run");

    // 5. CLI rejects `--session` for queue subcommands.
    let bin = env!("CARGO_BIN_EXE_collide");
    for args in [
        vec!["queue", "add", "--session", "desk-1", "hi"],
        vec!["queue", "done", "--session", "desk-1"],
        vec!["queue", "list", "--session", "desk-1"],
        vec!["queue", "next", "--session", "desk-1"],
    ] {
        let output = Command::new(bin)
            .args(&args)
            .env("HOME", fixture.home())
            .output()
            .expect("run collide binary");
        assert!(!output.status.success(), "{args:?} should fail");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("--session"),
            "{args:?} stderr missing --session: {stderr}"
        );
    }

    // 6. Queue survives a daemon restart.
    let spoof_after = Arc::new(Mutex::new(Spoof {
        run: None,
        desk_session: Some(desk_session.clone()),
    }));
    let spoof_for_restart = spoof_after.clone();
    let restarted = fixture.restart(move |opts| {
        let root = PathBuf::from(opts.home.clone().expect("fixture sets home"));
        let bin = root.join("bin");
        opts.shell = clean_shell_with_path(&root, &bin);
        opts.shim_exe = Some(PathBuf::from(env!("CARGO_BIN_EXE_collide")));
        opts.process_tree = Some(Arc::new(SessionTree {
            inner: StopsAtThisTest::new(),
            spoof: spoof_for_restart,
        }));
    });
    let after_restart: SessionQueueListResult = restarted
        .client()
        .call(
            "session_queue.list",
            &SessionQueueListParams {},
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(after_restart.session, desk_session);
    assert_eq!(after_restart.entries.len(), 1);
    assert_eq!(after_restart.entries[0].id, desk_added.entry.id);
    assert_eq!(after_restart.entries[0].text, "desk entry");
    assert_eq!(after_restart.entries[0].status, SessionQueueStatus::Queued);
}
