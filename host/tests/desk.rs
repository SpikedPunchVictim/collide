//! The Desk's session over a real daemon and a real shim (ts-0459-nj). `claude` is a script of the test's own that
//! echoes what is typed and writes down how it was started, so no test here reaches a model.
//!
//! Every path is below the test's own root under `/tmp`, which is also the home.

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use collide_core::owner::{
    Ack, DeskOpenParams, DeskOpenResult, PlanOpenParams, RunTakeOverParams, RunTakeOverResult,
    RunTerminalInputParams, code,
};
use collide_core::state::PhaseState;
use collide_host::auth::{Desks, ProcessTree};
use collide_host::daemon::DaemonOptions;
use collide_host::owner_client::{ClientError, Incoming, OwnerClient};
use collide_host::phases::PhaseKey;
use common::config_fixture::Fixture;
use common::{
    StopsAtThisTest, clean_shell_with_path, kill_child_of, signal_if_same, wait_until,
    write_executable,
};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const ANSWER: Duration = Duration::from_secs(30);

/// What the Enter key types.
const ENTER: &str = if cfg!(windows) { "\r" } else { "\n" };

/// Writes its arguments and environment to `started-<n>.json` in the home, keeps a transcript once something is typed,
/// as Claude does, and echoes each line. `quit` ends it.
const FAKE_CLAUDE: &str = r#"#!/usr/bin/python3 -u
import json, os, re, sys
if sys.argv[1:] == ["--version"]:
    print("2.1.325 (Claude Code)")
    sys.exit(0)
home = os.environ["HOME"]
n = len([f for f in os.listdir(home) if f.startswith("started-")]) + 1
with open(f"{home}/writing", "w") as f:
    json.dump({"argv": sys.argv[1:], "env": dict(os.environ), "cwd": os.getcwd()}, f)
os.rename(f"{home}/writing", f"{home}/started-{n}.json")
folder = f"{home}/.claude/projects/" + re.sub("[^A-Za-z0-9]", "-", os.getcwd())
def lines():
    if os.name == "nt":
        while True:
            yield input().encode()
    import tty
    tty.setraw(0)
    os.write(1, b"ready;")
    line = b""
    while True:
        byte = os.read(0, 1)
        if byte != b"\n":
            line += byte
            continue
        yield line
        line = b""
if os.name == "nt":
    os.write(1, b"ready;\n")
for line in lines():
    if line == b"quit":
        sys.exit(0)
    if line == b"edit":
        open("session.txt", "w").write("from interactive session\n")
        os.write(1, b"edited;")
        continue
    os.makedirs(folder, exist_ok=True)
    open(f"{folder}/{sys.argv[2]}.jsonl", "a").close()
    os.write(1, b"<" + line + b">;" + (b"\n" if os.name == "nt" else b""))
"#;

/// The daemon's own list of Desks over the test's tree. While `as_desk` is set, this test's process reads as one.
struct DeskTree {
    inner: StopsAtThisTest,
    as_desk: Arc<AtomicBool>,
}

impl ProcessTree for DeskTree {
    fn parent(&self, pid: u32) -> Option<u32> {
        self.inner.parent(pid)
    }
    fn run_marker(&self, pid: u32) -> Option<String> {
        self.inner.run_marker(pid)
    }
    fn is_desk(&self, pid: u32) -> bool {
        pid == std::process::id() && self.as_desk.load(Ordering::SeqCst)
    }
    fn is_app(&self, pid: u32) -> bool {
        self.inner.is_app(pid)
    }
}

/// A name the scrub strips from every agent Collide starts.
fn stripped() -> String {
    collide_host::adapters::claude::env_strip().names[0].clone()
}

struct Rig {
    fixture: Fixture,
    desks: Arc<Desks>,
    as_desk: Arc<AtomicBool>,
    board: String,
    sessions: Sessions,
}

/// The shims and folders of the sessions a test opened, stopped when it ends.
#[derive(Default)]
struct Sessions(Vec<(u32, u64, PathBuf)>);

impl Drop for Sessions {
    fn drop(&mut self) {
        for (pid, started, dir) in &self.0 {
            signal_if_same(*pid, *started, collide_host::os::process::SIGKILL);
            kill_child_of(dir);
        }
    }
}

fn configure(
    desks: &Arc<Desks>,
    as_desk: &Arc<AtomicBool>,
) -> impl FnOnce(&mut DaemonOptions) + use<> {
    let (desks, as_desk) = (desks.clone(), as_desk.clone());
    move |options| {
        let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        write_executable(&bin.join("claude"), FAKE_CLAUDE);
        let shell = clean_shell_with_path(&root, &bin);
        // A name the scrub strips, as a person's own shell may set.
        let text = fs::read_to_string(&shell).unwrap();
        write_executable(
            Path::new(&shell),
            &text.replace(
                " HOME=",
                &format!(
                    " {}=not-a-key MY_API_TOKEN=secret-val COLLIDE_RUN=run-9 HOME=",
                    stripped()
                ),
            ),
        );
        options.shell = shell;
        options.shim_exe = Some(PathBuf::from(env!("CARGO_BIN_EXE_collide")));
        options.desks = desks;
        options.process_tree = Some(Arc::new(DeskTree {
            inner: StopsAtThisTest::new(),
            as_desk,
        }));
    }
}

fn rig() -> Rig {
    let desks: Arc<Desks> = Arc::default();
    let as_desk = Arc::new(AtomicBool::new(false));
    let fixture = Fixture::with_options(configure(&desks, &as_desk));
    let board = fixture.board();
    Rig {
        fixture,
        desks,
        as_desk,
        board,
        sessions: Sessions::default(),
    }
}

impl Rig {
    fn try_open(&self) -> Result<DeskOpenResult, ClientError> {
        let params = DeskOpenParams {
            board: self.board.clone(),
        };
        self.fixture
            .client()
            .call("desk.open", &params, Some(ANSWER))
    }

    fn open(&mut self) -> DeskOpenResult {
        let opened = self.try_open().expect("the Desk opens");
        self.keep(&opened);
        opened
    }

    /// Notes a session, so that it is stopped when the test ends.
    fn keep(&mut self, opened: &DeskOpenResult) {
        let pid = self.shim(opened);
        let started = collide_host::sysproc::start_time_us(pid).expect("the shim runs");
        let dir = self
            .fixture
            .daemon
            .paths()
            .runs_dir
            .join(&opened.run)
            .join(&opened.phase);
        self.sessions.0.push((pid, started, dir));
    }

    fn shim(&self, opened: &DeskOpenResult) -> u32 {
        let phases = self.fixture.daemon.phases();
        let mut pid = None;
        wait_until("the Desk's shim is known", ANSWER, || {
            pid = phases.shim_pid(&key(opened));
            pid.is_some()
        });
        pid.unwrap()
    }

    /// How the `n`th `claude` of this test was started.
    fn started(&self, n: u32) -> Value {
        let path = self.fixture.home().join(format!("started-{n}.json"));
        wait_until("claude started", ANSWER, || path.is_file());
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    /// Another daemon over the same folders, which knows nothing of the first but what it left on the disk.
    fn restart(self) -> Rig {
        let desks: Arc<Desks> = Arc::default();
        Rig {
            fixture: self.fixture.restart(configure(&desks, &self.as_desk)),
            desks,
            ..self
        }
    }
}

fn key(opened: &DeskOpenResult) -> PhaseKey {
    PhaseKey::new(&opened.run, &opened.phase).unwrap()
}

struct Screen {
    client: OwnerClient,
    terminal: String,
    shown: String,
}

fn text_of(data: &str) -> String {
    String::from_utf8(BASE64.decode(data).unwrap()).unwrap()
}

impl Screen {
    fn of(rig: &Rig, desk: &DeskOpenResult) -> Screen {
        let mut client = rig.fixture.client();
        let params = RunTakeOverParams {
            run: desk.run.clone(),
            phase: desk.phase.clone(),
            cols: 90,
            rows: 30,
        };
        let opened: RunTakeOverResult = client
            .call("run.take_over", &params, Some(ANSWER))
            .expect("the terminal opens");
        Screen {
            client,
            terminal: opened.terminal,
            shown: text_of(&opened.replay),
        }
    }

    fn say(&mut self, line: &str) {
        let params = RunTerminalInputParams {
            terminal: self.terminal.clone(),
            data: BASE64.encode(format!("{line}{ENTER}")),
        };
        let _: Ack = self
            .client
            .call("run.terminal_input", &params, Some(ANSWER))
            .unwrap();
    }

    /// Whether the last thing shown is `text`. A console of Windows draws with its own sequences between the words, so
    /// there each word has only to be shown.
    fn shows(&self, text: &str) -> bool {
        if cfg!(windows) {
            text.split_inclusive(';')
                .all(|word| self.shown.contains(word))
        } else {
            self.shown.ends_with(text)
        }
    }

    fn until(&mut self, text: &str) {
        self.client
            .set_read_wait(Some(Duration::from_millis(200)))
            .unwrap();
        let limit = Instant::now() + ANSWER;
        while !self.shows(text) {
            assert!(Instant::now() < limit, "{:?} has no {text}", self.shown);
            if let Incoming::Notice(notice) = self.client.next_notice().unwrap()
                && notice.method == "run.terminal_output"
            {
                self.shown
                    .push_str(&text_of(notice.params["data"].as_str().unwrap()));
            }
        }
    }
}

#[test]
fn the_desk_starts_in_the_board_with_a_scrubbed_environment_and_no_run_marker() {
    let mut rig = rig();
    let desk = rig.open();
    let started = rig.started(1);
    let argv: Vec<&str> = started["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|arg| arg.as_str().unwrap())
        .collect();
    assert_eq!(argv[..2], ["--session-id", desk.session_id.as_str()]);
    let env = started["env"].as_object().unwrap();
    assert!(!env.contains_key(&stripped()), "{env:?}");
    assert!(!env.contains_key("COLLIDE_RUN"), "{env:?}");
    let first = std::env::split_paths(env["PATH"].as_str().unwrap())
        .next()
        .unwrap();
    let collide = format!("collide{}", std::env::consts::EXE_SUFFIX);
    assert!(first.join(collide).exists(), "{}", first.display());
    let root = collide_host::os::fs::canonicalize(rig.fixture.repo.work()).unwrap();
    assert_eq!(started["cwd"].as_str(), root.to_str());
}

#[test]
fn one_session_is_shown_in_every_place_that_opens_it() {
    let mut rig = rig();
    let desk = rig.open();
    assert_eq!(rig.try_open().unwrap(), desk);
    let mut dock = Screen::of(&rig, &desk);
    let mut comms = Screen::of(&rig, &desk);
    dock.until("ready;");
    dock.say("from the dock");
    comms.until("<from the dock>;");
    comms.say("from Comms");
    dock.until("<from Comms>;");
}

#[test]
fn the_desk_outlives_its_client_and_a_daemon_that_restarts_and_is_still_known() {
    let mut rig = rig();
    let desk = rig.open();
    let shim = rig.shim(&desk);
    assert!(rig.desks.has(shim));
    let mut screen = Screen::of(&rig, &desk);
    screen.until("ready;");
    screen.say("before");
    screen.until("<before>;");
    drop(screen);

    let mut rig = rig.restart();
    let again = rig.open();

    assert_eq!(again, desk);
    assert_eq!(rig.shim(&again), shim);
    assert!(rig.desks.has(shim), "its calls are judged as a person's");
    let mut screen = Screen::of(&rig, &again);
    screen.until("ready;<before>;");
    screen.say("after");
    screen.until("<after>;");
}

#[test]
fn the_desk_is_no_run_that_a_stop_of_every_run_would_find() {
    let mut rig = rig();
    let desk = rig.open();
    let mut screen = Screen::of(&rig, &desk);
    screen.until("ready;");
    let mut client = rig.fixture.client();
    let runs: Value = client
        .call("run.list", &serde_json::json!({}), Some(ANSWER))
        .unwrap();
    assert_eq!(runs["runs"], serde_json::json!([]));
    let status: Value = client
        .call("daemon.status", &serde_json::json!({}), Some(ANSWER))
        .unwrap();
    assert_eq!(status["live_runs"], 0);
}

#[test]
fn a_session_that_ended_goes_on_with_the_same_conversation() {
    let mut rig = rig();
    let first = rig.open();
    let mut screen = Screen::of(&rig, &first);
    screen.until("ready;");
    screen.say("remember this");
    screen.until("<remember this>;");
    end(&rig, &first, screen);

    let second = rig.open();

    assert_eq!(second.session_id, first.session_id);
    assert_ne!(second.phase, first.phase);
    assert_eq!(rig.started(2)["argv"][0], "--resume");
}

#[test]
fn a_session_that_ended_before_a_word_was_said_is_a_new_one() {
    let mut rig = rig();
    let first = rig.open();
    let mut screen = Screen::of(&rig, &first);
    screen.until("ready;");
    end(&rig, &first, screen);

    let second = rig.open();

    assert_ne!(second.session_id, first.session_id);
    assert_eq!(rig.started(2)["argv"][0], "--session-id");
}

fn end(rig: &Rig, desk: &DeskOpenResult, mut screen: Screen) {
    screen.say("quit");
    let phases = rig.fixture.daemon.phases();
    wait_until("the session ended", ANSWER, || {
        !matches!(
            phases.state(&key(desk)),
            Some(PhaseState::Pending {} | PhaseState::Running {})
        )
    });
}

#[test]
fn the_desk_may_not_open_itself() {
    let rig = rig();
    rig.as_desk.store(true, Ordering::SeqCst);
    let refused = rig.try_open();
    assert!(
        matches!(&refused, Err(ClientError::Rpc(error)) if error.code == code::NOT_PERMITTED),
        "{refused:?}"
    );
}

#[test]
fn a_planning_session_is_its_own_and_starts_with_the_persons_words() {
    let mut rig = rig();
    let desk = rig.open();
    let params = PlanOpenParams {
        board: rig.board.clone(),
        proposal: "pr-0001-aa".to_string(),
        words: Some("--search ranking".to_string()),
        agent: None,
    };
    let plan: DeskOpenResult = rig
        .fixture
        .client()
        .call("desk.plan", &params, Some(ANSWER))
        .expect("the planning session opens");
    rig.keep(&plan);

    assert_ne!(plan.run, desk.run);
    let argv = rig.started(2)["argv"].as_array().unwrap().clone();
    assert_eq!(argv[argv.len() - 2], "--");
    assert_eq!(argv[argv.len() - 1], "--search ranking");
    let charter = |argv: &[Value]| {
        let at = argv
            .iter()
            .position(|a| a == "--append-system-prompt")
            .expect("a system prompt");
        argv[at + 1].as_str().unwrap().to_string()
    };
    let first = charter(&argv);
    for named in [
        "planning session for proposal `pr-0001-aa`",
        "accept, defer, reject, resolve, reopen",
        "`collide guide plan`",
    ] {
        assert!(first.contains(named), "{named}: {first}");
    }

    // `/compact` goes to the same process, whose system prompt is an argument of it. A resume is a new process, and
    // carries the charter again.
    let mut screen = Screen::of(&rig, &plan);
    screen.until("ready;");
    screen.say("/compact");
    screen.until("</compact>;");
    screen.say("quit");
    wait_until("the session ended", ANSWER, || {
        let again: DeskOpenResult = rig
            .fixture
            .client()
            .call("desk.plan", &params, Some(ANSWER))
            .expect("the planning session opens");
        again.phase != plan.phase && {
            rig.keep(&again);
            true
        }
    });
    let resumed = rig.started(3)["argv"].as_array().unwrap().clone();
    assert_eq!(resumed[0], "--resume");
    assert_eq!(charter(&resumed), first);
    assert!(!resumed.iter().any(|a| a == "--"), "{resumed:?}");

    let bad = PlanOpenParams {
        proposal: "../x".to_string(),
        ..params.clone()
    };
    let refused: Result<DeskOpenResult, _> =
        rig.fixture.client().call("desk.plan", &bad, Some(ANSWER));
    assert!(refused.is_err(), "{refused:?}");

    let bad_agent = PlanOpenParams {
        agent: Some("unknown-agent".to_string()),
        ..params
    };
    let refused_agent: Result<DeskOpenResult, _> = rig
        .fixture
        .client()
        .call("desk.plan", &bad_agent, Some(ANSWER));
    assert!(refused_agent.is_err(), "{refused_agent:?}");
}

#[test]
fn a_new_session_opens_in_a_worktree_and_exiting_puts_its_diff_in_review() {
    use collide_core::owner::{
        QueueKind, QueueListParams, QueueListResult, RunDiffParams, RunDiffResult, RunGetParams,
        RunGetResult, RunMode, RunRecordParams, RunRecordResult, RunStartParams, RunStartResult,
        TaskApplyParams, TaskApplyResult,
    };
    use collide_core::provider::{ApplyParams, ApplyResult};
    use collide_core::state::RunState;
    use std::collections::BTreeMap;

    let mut rig = rig();
    rig.fixture.write_user(
        "models.yaml",
        "tools:\n  claude:\n    fast: { name: haiku }\n    strong: { name: opus }\n",
    );
    let repo = rig.fixture.repo.work().to_path_buf();
    rig.fixture.write("README.md", "hello\n");
    rig.fixture.commit();

    let mut client = rig.fixture.client();
    let created: TaskApplyResult = client
        .call(
            "task.apply",
            &TaskApplyParams {
                board: rig.board.clone(),
                source: Some("scratch".to_string()),
                apply: ApplyParams {
                    actor: None,
                    op: "create".to_string(),
                    id: None,
                    args: BTreeMap::from([(
                        "prompt".to_string(),
                        serde_json::json!("Explore interactively"),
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
                board: rig.board.clone(),
                tasks: vec![key],
                workflow: None,
                line: None,
                launch: BTreeMap::new(),
                profile: None,
                view: None,
                mode: RunMode::Interactive,
                budget_usd: None,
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

    let home = PathBuf::from(rig.fixture.home());
    let started_path = home.join("started-1.json");
    wait_until("interactive claude started", ANSWER, || {
        started_path.is_file()
    });
    let info = rig.started(1);
    let argv: Vec<&str> = info["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(argv.contains(&"--strict-mcp-config"), "{argv:?}");
    assert!(argv.contains(&"--mcp-config"), "{argv:?}");
    assert!(argv.contains(&"--session-id"), "{argv:?}");
    for forbidden in ["-p", "--print", "--input-format", "--output-format"] {
        assert!(!argv.contains(&forbidden), "{forbidden} in {argv:?}");
    }
    let cwd = PathBuf::from(info["cwd"].as_str().unwrap());
    assert_ne!(cwd, repo, "runs in its own worktree, not the main repo");
    assert!(
        info["env"].get(stripped()).is_none(),
        "adapter strip removes {}",
        stripped()
    );
    assert!(
        info["env"].get("MY_API_TOKEN").is_none(),
        "agent scrub removes MY_API_TOKEN"
    );

    let got: RunGetResult = client
        .call("run.get", &RunGetParams { run: run.clone() }, Some(ANSWER))
        .unwrap();
    let phase = got.summary.phases[0].name.clone();
    let session = DeskOpenResult {
        run: run.clone(),
        phase: phase.clone(),
        session_id: String::new(),
    };
    let mut screen = Screen::of(&rig, &session);
    screen.until("ready;");
    screen.say("edit");
    screen.until("edited;");
    screen.say("quit");

    wait_until("interactive run ended", ANSWER, || {
        let g: RunGetResult = client
            .call("run.get", &RunGetParams { run: run.clone() }, Some(ANSWER))
            .unwrap();
        matches!(g.summary.state, RunState::Ended { .. })
    });
    let queue: QueueListResult = client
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
    assert!(
        queue
            .items
            .iter()
            .any(|item| item.kind == QueueKind::Review),
        "review item created: {:?}",
        queue.items
    );
    let diff: RunDiffResult = client
        .call(
            "run.diff",
            &RunDiffParams {
                run: run.clone(),
                path: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        diff.files
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        ["session.txt"]
    );
    let record: RunRecordResult = client
        .call("run.record", &RunRecordParams { run }, Some(ANSWER))
        .unwrap();
    assert!(
        record.env_removed.contains(&"MY_API_TOKEN".to_string()),
        "env_removed records stripped secret name: {:?}",
        record.env_removed
    );
}
