//! Taking over a running headless phase in a terminal (0.11; ts-0410-tx).
//!
//! Uses a fake `claude` script over a real daemon, real shim, and real PTY so no test reaches a model:
//! - A running headless phase opens in a terminal in the same session, with `--resume <id>`, `--strict-mcp-config`,
//!   `--mcp-config`, `--settings <session_hook.json>`, no `--max-budget-usd`, no headless flags, and the agent scrub.
//! - The start says the terminal is outside Collide's whole-process profile.
//! - Closing the view detaches (`take_over: Detached`), and reopening (including after daemon restart) replays output.
//! - `run.end_take_over` ends the phase as `ended` and runs its gates.
//! - Exiting `claude` ends the phase as `ended` and runs its gates.
//! - After `/clear` (running the real `SessionStart` hook from `--settings`), a headless resume uses the new session id.

#![cfg(unix)]

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use collide_core::owner::{
    Ack, QueueAnswer, QueueAnswerParams, QueueAnswerResult, QueueKind, QueueListParams,
    QueueListResult, RunEndTakeOverParams, RunGetParams, RunGetResult, RunMode, RunStartParams,
    RunStartResult, RunTakeOverParams, RunTakeOverResult, RunTerminalInputParams, TakeOverState,
    TaskApplyParams, TaskApplyResult,
};
use collide_core::provider::{ApplyParams, ApplyResult};
use collide_core::state::{PhaseState, RunState};
use collide_host::daemon::DaemonOptions;
use collide_host::owner_client::{Incoming, OwnerClient};
use common::config_fixture::Fixture;
use common::{
    clean_shell_with_path, kill_child_of, signal_if_same, wait_until, write_executable,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ANSWER: Duration = Duration::from_secs(30);
const EXPECTED_NOTICE: &str = "This terminal runs outside Collide's whole-process profile.";

/// Fake `claude` that supports both headless (`-p` / `--print`) and interactive PTY modes:
/// - Writes `{ argv, env, cwd, mode }` to `$HOME/started-<n>.json`.
/// - In headless mode: emits the settings canary, reads the turn, and sleeps until stopped/interrupted.
/// - In interactive mode: writes `ready;` on the PTY, echoes `<line>;`, handles `clear` (runs the real
///   `SessionStart` hook command from `--settings` with a new session id), and handles `quit` (exits 0).
const FAKE_CLAUDE: &str = r#"#!/usr/bin/python3 -u
import json, os, signal, subprocess, sys, time

argv = sys.argv[1:]
if argv == ["--version"]:
    print("2.1.325 (Claude Code)")
    sys.exit(0)

home = os.environ["HOME"]
mode = "headless" if ("-p" in argv or "--print" in argv) else "interactive"
n = len([f for f in os.listdir(home) if f.startswith("started-")]) + 1
tmp = f"{home}/writing-{os.getpid()}"
with open(tmp, "w") as f:
    json.dump({"argv": argv, "env": dict(os.environ), "cwd": os.getcwd(), "mode": mode}, f)
os.rename(tmp, f"{home}/started-{n}.json")

if mode == "headless":
    def on_term(_signum, _frame):
        sys.exit(0)
    signal.signal(signal.SIGTERM, on_term)
    # Emit the canary SessionStart hook response so Collide knows settings were loaded.
    print(json.dumps({
        "type": "system",
        "subtype": "hook_response",
        "hook_event": "SessionStart",
        "hook_name": "SessionStart:startup",
        "outcome": "success",
        "exit_code": 0,
        "stderr": "collide-settings-canary",
    }), flush=True)
    # Read the first turn (one JSON line) and stay running until interrupted / terminated.
    sys.stdin.readline()
    if os.path.exists(f"{home}/ask-permission"):
        print(json.dumps({
            "type": "control_request",
            "request_id": "req-takeover-1",
            "request": {
                "subtype": "can_use_tool",
                "tool_name": "Bash",
                "display_name": "Bash",
                "input": {"command": "echo hi"},
                "description": "Run echo",
                "tool_use_id": "toolu_01",
            },
        }), flush=True)
    if os.path.exists(f"{home}/exit-on-interrupt"):
        while True:
            raw = sys.stdin.readline()
            if not raw:
                sys.exit(0)
            try:
                msg = json.loads(raw)
            except Exception:
                continue
            if msg.get("type") == "control_request" and msg.get("request", {}).get("subtype") == "interrupt":
                sys.exit(0)
    while True:
        time.sleep(0.05)

import tty
tty.setraw(0)
os.write(1, b"ready;")
line = b""
while True:
    byte = os.read(0, 1)
    if not byte:
        sys.exit(0)
    if byte != b"\n":
        line += byte
        continue
    if line == b"quit":
        os.write(1, b"bye;")
        sys.exit(0)
    if line == b"edit":
        open("taken.txt", "w").write("from take-over\n")
        os.write(1, b"edited;")
        line = b""
        continue
    if line.startswith(b"clear:"):
        new_id = line[len(b"clear:"):].decode()
        settings_path = None
        for i, arg in enumerate(argv):
            if arg == "--settings" and i + 1 < len(argv):
                settings_path = argv[i + 1]
                break
        assert settings_path is not None, f"missing --settings in {argv}"
        settings = json.load(open(settings_path))
        cmd = settings["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        payload = json.dumps({"session_id": new_id, "source": "clear"}).encode()
        subprocess.run(["/bin/sh", "-c", cmd], input=payload, check=True)
        os.write(1, b"cleared;")
        line = b""
        continue
    os.write(1, b"<" + line + b">;")
    line = b""
"#;

fn stripped() -> String {
    collide_host::adapters::claude::env_strip().names[0].clone()
}

fn configure() -> impl FnOnce(&mut DaemonOptions) + use<> {
    move |options| {
        let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        write_executable(&bin.join("claude"), FAKE_CLAUDE);
        let shell = clean_shell_with_path(&root, &bin);
        let text = fs::read_to_string(&shell).unwrap();
        write_executable(
            Path::new(&shell),
            &text.replace(
                " HOME=",
                &format!(" {}=not-a-key MY_API_TOKEN=secret-val HOME=", stripped()),
            ),
        );
        options.shell = shell;
        options.shim_exe = Some(PathBuf::from(env!("CARGO_BIN_EXE_collide")));
    }
}

#[derive(Default)]
struct Tracked(Vec<(u32, u64, PathBuf)>);

impl Drop for Tracked {
    fn drop(&mut self) {
        for (pid, started, dir) in &self.0 {
            signal_if_same(*pid, *started, collide_host::os::process::SIGKILL);
            kill_child_of(dir);
        }
    }
}

struct Rig {
    fixture: Fixture,
    board: String,
    gate_marker: PathBuf,
    tracked: Tracked,
}

impl Rig {
    fn new() -> Rig {
        let fixture = Fixture::with_options(configure());
        let board = fixture.board();
        fixture.write_user(
            "models.yaml",
            "tools:\n  claude:\n    fast: { name: haiku }\n    strong: { name: opus }\n",
        );
        let gate_marker = fixture.home().join("gate-ran");
        let pack = fixture.repo.work().join(".collide/packs/gated");
        fs::create_dir_all(pack.join("hooks")).unwrap();
        fs::create_dir_all(pack.join("prompts")).unwrap();
        let hook_body = format!(
            "#!/bin/sh\ntouch '{}'\nprintf '{{\"status\":\"ok\",\"message\":\"gate passed\"}}\\n' > \"$COLLIDE_RESULT\"\n",
            gate_marker.display()
        );
        write_executable(&pack.join("hooks/check.sh"), &hook_body);
        fs::write(pack.join("prompts/work.md"), "Do the work.\n").unwrap();
        fs::write(
            pack.join("pack.yaml"),
            r#"apiVersion: collide/v0
name: gated
version: 1.0.0
gates:
  check: { script: hooks/check.sh }
workflows:
  work:
    on_start: [{ op: setStatus, args: { category: active } }]
    on_end: [{ op: setStatus, args: { category: review } }]
    phases:
      work: { role: collide/builder, prompt: work, gates: [check], then: { end: done } }
"#,
        )
        .unwrap();
        fs::write(
            fixture.repo.work().join(".collide/board.yaml"),
            "packs:\n  - source: repo:.collide/packs/gated\n",
        )
        .unwrap();
        fixture.write("README.md", "hello\n");
        fixture.commit();
        let mut client = fixture.client();
        let review: Value = client
            .call(
                "board.trust_review",
                &serde_json::json!({ "board": board, "line": "main" }),
                Some(ANSWER),
            )
            .unwrap();
        let _: Value = client
            .call(
                "board.trust",
                &serde_json::json!({
                    "board": board,
                    "line": "main",
                    "hash": review["trust"]["hash"],
                }),
                Some(ANSWER),
            )
            .unwrap();
        Rig {
            fixture,
            board,
            gate_marker,
            tracked: Tracked::default(),
        }
    }

    fn restart(self) -> Rig {
        // Detach the tracked shims from dropping on the old rig so the restarted daemon can adopt them.
        let mut tracked = self.tracked;
        tracked.0.clear();
        Rig {
            fixture: self.fixture.restart(configure()),
            board: self.board,
            gate_marker: self.gate_marker,
            tracked,
        }
    }

    fn start_headless(&mut self) -> (String, String, Value) {
        let mut client = self.fixture.client();
        let created: TaskApplyResult = client
            .call(
                "task.apply",
                &TaskApplyParams {
                    board: self.board.clone(),
                    source: Some("scratch".to_string()),
                    apply: ApplyParams {
                        actor: None,
                        op: "create".to_string(),
                        id: None,
                        args: BTreeMap::from([(
                            "prompt".to_string(),
                            serde_json::json!("Work on take-over"),
                        )]),
                        version: None,
                        checkout: None,
                    },
                    commit: false,
                },
                Some(ANSWER),
            )
            .unwrap();
        let key = match created.result.expect("scratch task applied") {
            ApplyResult::Ok { task, .. } => task.key,
            other => panic!("unexpected apply result: {other:?}"),
        };
        let started: RunStartResult = client
            .call(
                "run.start",
                &RunStartParams {
                    approved_external: Vec::new(),
                    board: self.board.clone(),
                    tasks: vec![key],
                    workflow: Some("gated/work".to_string()),
                    line: None,
                    launch: BTreeMap::new(),
                    profile: None,
                    view: None,
                    mode: RunMode::Headless,
                    budget_usd: Some(5.0),
                    guard_mode: None,
                    presence: Default::default(),
                },
                Some(ANSWER),
            )
            .unwrap();
        let run = match started {
            RunStartResult::Started { run } => run,
            RunStartResult::Refused { problems } => panic!("refused: {problems:?}"),
        };
        let first = self.started(1);
        assert_eq!(first["mode"], "headless", "{first}");
        let got: RunGetResult = client
            .call("run.get", &RunGetParams { run: run.clone() }, Some(ANSWER))
            .unwrap();
        let phase = got.summary.phases[0].name.clone();
        self.track(&run, &phase);
        (run, phase, first)
    }

    fn track(&mut self, run: &str, phase: &str) {
        let key = collide_host::phases::PhaseKey::new(run, phase).unwrap();
        if let Some(pid) = self.fixture.daemon.phases().shim_pid(&key)
            && let Some(started) = collide_host::sysproc::start_time_us(pid)
        {
            let dir = self.fixture.daemon.paths().runs_dir.join(run).join(phase);
            self.tracked.0.push((pid, started, dir));
        }
    }

    fn started(&self, n: u32) -> Value {
        let path = self.fixture.home().join(format!("started-{n}.json"));
        wait_until(&format!("started-{n}.json"), ANSWER, || path.is_file());
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }
}

fn flag_value<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
    let idx = argv.iter().position(|a| a == flag)?;
    argv.get(idx + 1).map(String::as_str)
}

fn argv_of(info: &Value) -> Vec<String> {
    info["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

fn text_of(data: &str) -> String {
    String::from_utf8(BASE64.decode(data).unwrap()).unwrap()
}

struct Screen {
    client: OwnerClient,
    terminal: String,
    session_id: String,
    notice: Option<String>,
    shown: String,
}

impl Screen {
    fn open(rig: &Rig, run: &str, phase: &str) -> Screen {
        let mut client = rig.fixture.client();
        let opened: RunTakeOverResult = client
            .call(
                "run.take_over",
                &RunTakeOverParams {
                    run: run.to_string(),
                    phase: phase.to_string(),
                    cols: 90,
                    rows: 30,
                },
                Some(ANSWER),
            )
            .expect("run.take_over succeeds");
        Screen {
            client,
            terminal: opened.terminal,
            session_id: opened.session_id,
            notice: opened.notice,
            shown: text_of(&opened.replay),
        }
    }

    fn say(&mut self, line: &str) {
        let _: Ack = self
            .client
            .call(
                "run.terminal_input",
                &RunTerminalInputParams {
                    terminal: self.terminal.clone(),
                    data: BASE64.encode(format!("{line}\n")),
                },
                Some(ANSWER),
            )
            .unwrap();
    }

    fn until(&mut self, text: &str) {
        self.client
            .set_read_wait(Some(Duration::from_millis(200)))
            .unwrap();
        let limit = Instant::now() + ANSWER;
        while !self.shown.contains(text) {
            assert!(Instant::now() < limit, "{:?} does not contain {text:?}", self.shown);
            if let Ok(Incoming::Notice(notice)) = self.client.next_notice() {
                assert_eq!(notice.method, "run.terminal_output");
                assert_eq!(notice.params["terminal"], self.terminal.as_str());
                self.shown
                    .push_str(&text_of(notice.params["data"].as_str().unwrap()));
            }
        }
    }
}

#[test]
fn take_over_detaches_replays_across_restart_and_end_take_over_runs_gates() {
    let mut rig = Rig::new();
    let (run, phase, first) = rig.start_headless();
    let first_argv = argv_of(&first);
    let session_id = flag_value(&first_argv, "--session-id")
        .expect("headless start assigns --session-id")
        .to_string();

    // 1. Take over the running headless phase.
    let mut screen = Screen::open(&rig, &run, &phase);
    assert_eq!(screen.session_id, session_id);
    assert_eq!(screen.notice.as_deref(), Some(EXPECTED_NOTICE));

    let second = rig.started(2);
    let second_argv = argv_of(&second);
    assert_eq!(second["mode"], "interactive", "{second}");
    assert_eq!(flag_value(&second_argv, "--resume"), Some(session_id.as_str()));
    assert!(second_argv.contains(&"--strict-mcp-config".to_string()), "{second_argv:?}");
    assert!(second_argv.contains(&"--mcp-config".to_string()), "{second_argv:?}");
    assert!(second_argv.contains(&"--settings".to_string()), "{second_argv:?}");
    assert!(!second_argv.contains(&"--max-budget-usd".to_string()), "{second_argv:?}");
    assert!(!second_argv.contains(&"--setting-sources".to_string()), "{second_argv:?}");
    assert!(second["env"].get(stripped()).is_none(), "adapter strip removes {}", stripped());
    assert!(second["env"].get("MY_API_TOKEN").is_none(), "agent scrub removes MY_API_TOKEN");

    screen.until("ready;");
    screen.say("hello");
    screen.until("<hello>;");

    // While attached, `run.get` reports `take_over: attached`.
    let got: RunGetResult = screen
        .client
        .call("run.get", &RunGetParams { run: run.clone() }, Some(ANSWER))
        .unwrap();
    assert_eq!(got.summary.phases[0].take_over, Some(TakeOverState::Attached {}));

    // 2. Closing the view detaches; session keeps running.
    drop(screen);
    let mut client = rig.fixture.client();
    wait_until("take_over detached", ANSWER, || {
        let g: RunGetResult = client
            .call("run.get", &RunGetParams { run: run.clone() }, Some(ANSWER))
            .unwrap();
        matches!(g.summary.state, RunState::Running {})
            && g.summary.phases[0].take_over == Some(TakeOverState::Detached {})
    });

    // 3. Quitting/relaunching (even across a daemon restart) replays output in the same session.
    let mut rig = rig.restart();
    rig.track(&run, &phase);
    let mut reopened = Screen::open(&rig, &run, &phase);
    assert_eq!(reopened.session_id, session_id);
    assert_eq!(reopened.notice.as_deref(), Some(EXPECTED_NOTICE));
    assert!(
        reopened.shown.contains("<hello>;"),
        "replay should contain previous output, got {:?}",
        reopened.shown
    );
    reopened.say("edit");
    reopened.until("edited;");

    // 4. End take-over ends the phase as `ended` and runs its gates.
    let _: Ack = reopened
        .client
        .call(
            "run.end_take_over",
            &RunEndTakeOverParams {
                run: run.clone(),
                phase: phase.clone(),
            },
            Some(ANSWER),
        )
        .expect("run.end_take_over succeeds");

    wait_until("run ended after end_take_over", ANSWER, || {
        let g: RunGetResult = reopened
            .client
            .call("run.get", &RunGetParams { run: run.clone() }, Some(ANSWER))
            .unwrap();
        matches!(g.summary.state, RunState::Ended { .. })
            && matches!(g.summary.phases[0].instances[0].state, PhaseState::Ended {})
            && g.summary.phases[0].take_over.is_none()
    });
    assert!(rig.gate_marker.is_file(), "phase gate must run when End take-over ends the phase");
}

#[test]
fn exiting_claude_after_restart_settles_ended_clears_take_over_and_runs_gates() {
    let mut rig = Rig::new();
    let (run, phase, first) = rig.start_headless();
    let session_id = flag_value(&argv_of(&first), "--session-id")
        .expect("headless start assigns --session-id")
        .to_string();

    // Take over and detach before restarting the daemon.
    let mut screen = Screen::open(&rig, &run, &phase);
    assert_eq!(screen.session_id, session_id);
    screen.until("ready;");
    drop(screen);
    let mut client = rig.fixture.client();
    wait_until("take_over detached", ANSWER, || {
        let g: RunGetResult = client
            .call("run.get", &RunGetParams { run: run.clone() }, Some(ANSWER))
            .unwrap();
        matches!(g.summary.state, RunState::Running {})
            && g.summary.phases[0].take_over == Some(TakeOverState::Detached {})
    });

    // Restart mid-take-over, reopen the terminal, and exit `claude` cleanly without `run.end_take_over`.
    let mut rig = rig.restart();
    rig.track(&run, &phase);
    let mut reopened = Screen::open(&rig, &run, &phase);
    assert_eq!(reopened.session_id, session_id);
    reopened.say("quit");

    wait_until("run ended after post-restart claude exit", ANSWER, || {
        let g: RunGetResult = reopened
            .client
            .call("run.get", &RunGetParams { run: run.clone() }, Some(ANSWER))
            .unwrap();
        matches!(g.summary.state, RunState::Ended { .. })
            && matches!(g.summary.phases[0].instances[0].state, PhaseState::Ended {})
            && g.summary.phases[0].take_over.is_none()
    });
    assert!(
        rig.gate_marker.is_file(),
        "phase gate must run when claude exits cleanly after daemon restart"
    );
}

#[test]
fn take_over_returns_promptly_when_headless_exits_on_interrupt() {
    let mut rig = Rig::new();
    fs::write(rig.fixture.home().join("exit-on-interrupt"), b"1").unwrap();
    let (run, phase, _first) = rig.start_headless();

    let started = Instant::now();
    let mut screen = Screen::open(&rig, &run, &phase);
    let elapsed = started.elapsed();
    // Default interrupt_wait + close_wait is 10s; exiting on interrupt must return well before that.
    assert!(
        elapsed < Duration::from_secs(4),
        "run.take_over stalled for {elapsed:?} despite immediate interrupt exit"
    );
    screen.until("ready;");
    screen.say("quit");
}

#[test]
fn take_over_drops_pending_permission_queue_items() {
    let mut rig = Rig::new();
    fs::write(rig.fixture.home().join("ask-permission"), b"1").unwrap();
    let (run, phase, _first) = rig.start_headless();

    let mut client = rig.fixture.client();
    wait_until("permission queue item appears", ANSWER, || {
        let q: QueueListResult = client
            .call(
                "queue.list",
                &QueueListParams {
                    board: None,
                    run: Some(run.clone()),
                    kinds: vec![QueueKind::Permission],
                },
                Some(ANSWER),
            )
            .unwrap();
        q.items.iter().any(|item| item.kind == QueueKind::Permission)
    });

    let mut screen = Screen::open(&rig, &run, &phase);
    screen.until("ready;");

    let q: QueueListResult = client
        .call(
            "queue.list",
            &QueueListParams {
                board: None,
                run: Some(run.clone()),
                kinds: vec![QueueKind::Permission, QueueKind::NetworkHost],
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(
        q.items.is_empty(),
        "pending permission/network-host Queue items must be cleared on take-over: {:?}",
        q.items
    );
    screen.say("quit");
}

#[test]
fn exiting_claude_runs_gates_and_after_clear_headless_resume_uses_new_session_id() {
    let mut rig = Rig::new();
    let (run, phase, first) = rig.start_headless();
    let first_argv = argv_of(&first);
    let original_id = flag_value(&first_argv, "--session-id").unwrap().to_string();

    let mut screen = Screen::open(&rig, &run, &phase);
    assert_eq!(screen.session_id, original_id);
    assert_eq!(screen.notice.as_deref(), Some(EXPECTED_NOTICE));
    screen.until("ready;");

    // `/clear` fires the real SessionStart hook from `--settings` with a new session id.
    let new_id = "new-cleared-session-42";
    screen.say(&format!("clear:{new_id}"));
    screen.until("cleared;");

    // `run.get` immediately reports the updated session id.
    let got: RunGetResult = screen
        .client
        .call("run.get", &RunGetParams { run: run.clone() }, Some(ANSWER))
        .unwrap();
    assert_eq!(
        got.summary.phases[0].instances[0].session_id.as_deref(),
        Some(new_id)
    );

    // Exiting `claude` ends the phase and runs its gates.
    screen.say("quit");
    wait_until("run ended after claude exited", ANSWER, || {
        let g: RunGetResult = screen
            .client
            .call("run.get", &RunGetParams { run: run.clone() }, Some(ANSWER))
            .unwrap();
        matches!(g.summary.state, RunState::Ended { .. })
            && matches!(g.summary.phases[0].instances[0].state, PhaseState::Ended {})
            && g.summary.phases[0].take_over.is_none()
    });
    assert!(rig.gate_marker.is_file(), "phase gate must run when claude exits");

    // Re-prompting (a headless resume) must use the new session id from `/clear`.
    let queue: QueueListResult = screen
        .client
        .call(
            "queue.list",
            &QueueListParams {
                board: None,
                run: Some(run.clone()),
                kinds: Vec::new(),
            },
            Some(ANSWER),
        )
        .unwrap();
    let review = queue
        .items
        .iter()
        .find(|item| item.kind == QueueKind::Review)
        .expect("review item created");
    let answer: QueueAnswerResult = screen
        .client
        .call(
            "queue.answer",
            &QueueAnswerParams {
                item: review.id.clone(),
                answer: QueueAnswer::Reprompt {
                    prompt: "continue headless".to_string(),
                    budget_usd: None,
                    presence: None,
                },
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(answer, QueueAnswerResult::Done {});

    let third = rig.started(3);
    let third_argv = argv_of(&third);
    assert_eq!(third["mode"], "headless", "{third}");
    assert_eq!(
        flag_value(&third_argv, "--resume"),
        Some(new_id),
        "headless resume after /clear must use the new session id: {third_argv:?}"
    );
}
