//! A run's agent may not write a GitHub issue (ts-0175-gz; 0.2, Who is asking; 0.10, GitHub): every op on a task of the
//! `github` source is refused to it with `NOT_PERMITTED`, before the pack is asked, so the fake API sees no request at
//! all; the same request from the CLI is applied. The rule is one function in the daemon (`run_agent_on_issue`) and
//! these tests are all of it, so it can be widened or narrowed in one change.
//!
//! Who is asking is faked as `person_only.rs` does: this test's own process reads as the CLI, and a run's agent is a
//! child process of this binary, with a cleared environment, a temp `HOME` and `COLLIDE_DAEMON_ROOT` and the run
//! marker. The pack is the real built-in one, run by `node`; `gh` is a fake script and the API a fake on this
//! machine's loopback. Nothing here touches the user's home, keychain or a real daemon, or reaches GitHub.

mod common;

use collide_core::owner::{RpcError, TaskApplyParams, TaskApplyResult, TaskListResult, code};
use collide_core::provider::{ApplyParams, ApplyResult};
use collide_host::daemon::{DaemonOptions, DaemonPaths};
use collide_host::owner_client::{ClientError, OwnerClient};
use common::clean_shell_with_path;
use common::fake_gh::{self, Gh};
use common::fake_github::{FakeApi, issue};
use common::plan_rig::{EPIC, Rig, list_until, rig_with, rpc, task, trust};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const ORIGIN: &str = "https://github.com/acme/edge.git";
const BOARD_YAML: &str = "sources:\n  github:\n    repos: [acme/edge]\n";
const ONE: &str = "github:acme/edge#1";
const DEADLINE: Duration = Duration::from_secs(20);

fn with_fake_gh(options: &mut DaemonOptions) {
    let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
    let dir = fake_gh::install(&root, Gh::SignedIn);
    options.shell = clean_shell_with_path(&root, &dir);
}

fn github_keys(list: &TaskListResult) -> usize {
    list.tasks
        .iter()
        .filter(|task| task.key.starts_with("github:"))
        .count()
}

/// A trusted board whose github source reads the open issues #1..#3 of `acme/edge` from `api`, polled ten minutes
/// apart so that no poll comes during a test.
fn board(api: &FakeApi) -> (Rig, String) {
    api.state().repos.insert(
        "acme/edge".to_string(),
        (1..=3)
            .map(|n| issue("acme/edge", n, None, "OWNER", false))
            .collect(),
    );
    let rig = rig_with("daemon-github-run-agent", with_fake_gh);
    rig.write_user(
        "config.yaml",
        &format!(
            "config:\n  collide/github:\n    apiUrl: {}\n    pollSeconds: 600\n    reconcileSeconds: 3600\n",
            api.url()
        ),
    );
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(
        ".collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-work.md",
        &task("ts-0001-aa"),
    );
    rig.write(".collide/board.yaml", BOARD_YAML);
    rig.repo.git(&["remote", "add", "origin", ORIGIN]);
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);
    list_until(&rig, &board, "the github issues are listed", |list| {
        github_keys(list) == 3
    });
    (rig, board)
}

/// Whether the fake API saw any request about issue #1 itself, as a write's read before it makes. The watch's start
/// may list the repository in the background at any moment, so a count of every request would race it.
fn asked_about_issue_one(api: &FakeApi) -> bool {
    const ISSUE: &str = "/repos/acme/edge/issues/1";
    api.state().requests.iter().any(|request| {
        request.path == ISSUE
            || request.path.starts_with(&format!("{ISSUE}?"))
            || request.path.starts_with(&format!("{ISSUE}/"))
    })
}

/// The `task.apply` params of `op` on issue #1, as the CLI sends them: the key, and no source.
fn params(board: &str, op: &str, args: &[(&str, Value)]) -> TaskApplyParams {
    TaskApplyParams {
        board: board.to_string(),
        source: None,
        apply: ApplyParams {
            actor: None,
            op: op.to_string(),
            id: Some(ONE.to_string()),
            args: args
                .iter()
                .map(|(name, value)| (name.to_string(), value.clone()))
                .collect::<BTreeMap<_, _>>(),
            version: None,
            checkout: None,
        },
        commit: false,
    }
}

/// Makes `calls` (`(method, params)`) from a child process of this test whose environment has the run marker, as a
/// run's agent has, and returns what each came back as: `"ok"`, or the error as `{code, message}`.
fn as_a_run_agent(rig: &Rig, run: &str, calls: &[(&str, Value)]) -> Vec<Value> {
    let root = rig.home();
    let spec = json!({
        "root": root,
        "calls": calls
            .iter()
            .map(|(method, params)| json!({"method": method, "params": params}))
            .collect::<Vec<_>>(),
    });
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "agent_client_child",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env_clear()
        .env("HOME", root)
        .env("COLLIDE_DAEMON_ROOT", root)
        .env(collide_host::auth::RUN_MARKER, run)
        .env(AGENT_CALLS, spec.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the child starts");
    let output = Reaped(Some(child)).wait();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
        .lines()
        // The harness prints the test's name on the same line as the first output.
        .filter_map(|line| line.split_once(AGENT_REPLY).map(|(_, reply)| reply))
        .map(|reply| serde_json::from_str(reply).unwrap())
        .collect()
}

/// A child process that is killed and reaped when this goes out of scope, so a test that fails first leaves none.
struct Reaped(Option<Child>);

impl Reaped {
    /// Waits for the child, which has [`DEADLINE`] to end, and returns what it printed.
    fn wait(mut self) -> std::process::Output {
        let mut child = self.0.take().expect("the child is there");
        let until = Instant::now() + DEADLINE;
        while child.try_wait().expect("the child can be asked").is_none() {
            if Instant::now() > until {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the child did not end within {DEADLINE:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        child
            .wait_with_output()
            .expect("the child's output is read")
    }
}

impl Drop for Reaped {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Set in the environment of the child that plays a run's agent: the daemon root and the calls it makes, as JSON.
const AGENT_CALLS: &str = "COLLIDE_TEST_GITHUB_RUN_AGENT_CALLS";
const AGENT_REPLY: &str = "AGENT-REPLY ";

/// Not a test on its own: it is the client that [`as_a_run_agent`] starts in a child process of this test binary,
/// whose environment carries the run marker, so the daemon sees a run's agent at the other end of the socket. Run on
/// its own (no `AGENT_CALLS`) it does nothing.
#[test]
fn agent_client_child() {
    let Ok(text) = std::env::var(AGENT_CALLS) else {
        return;
    };
    collide_host::os::init();
    let spec: Value = serde_json::from_str(&text).unwrap();
    let paths = DaemonPaths::under(Path::new(spec["root"].as_str().unwrap()));
    let mut client = OwnerClient::connect(&paths, "agent-child").expect("the child connects");
    for call in spec["calls"].as_array().unwrap() {
        let answer = client.call::<_, Value>(
            call["method"].as_str().unwrap(),
            &call["params"],
            Some(Duration::from_secs(30)),
        );
        let reply = match answer {
            Ok(_) => json!("ok"),
            Err(ClientError::Rpc(error)) => json!({"code": error.code, "message": error.message}),
            Err(other) => json!({"code": 0, "message": format!("{other}")}),
        };
        println!("{AGENT_REPLY}{reply}");
    }
}

#[test]
fn a_run_agents_every_op_on_an_issue_is_refused_and_the_fake_api_sees_no_request() {
    let api = FakeApi::start();
    let (rig, board) = board(&api);
    let refused = json!(code::NOT_PERMITTED);

    let answers = as_a_run_agent(
        &rig,
        "run-7",
        &[
            (
                "task.apply",
                json!(params(&board, "setStatus", &[("status", json!("closed"))])),
            ),
            (
                "task.apply",
                json!(params(&board, "comment", &[("body", json!("Done."))])),
            ),
            ("task.apply", json!(params(&board, "frobnicate", &[]))),
        ],
    );

    assert_eq!(answers.len(), 3, "{answers:?}");
    for answer in &answers {
        assert_eq!(answer["code"], refused, "{answers:?}");
        assert!(
            answer["message"]
                .as_str()
                .is_some_and(|text| text.contains("run run-7 may not write github:")),
            "{answers:?}"
        );
    }
    assert!(!asked_about_issue_one(&api), "the pack was never asked");
    assert_eq!(api.state().writes(), Vec::<String>::new());
}

#[test]
fn the_same_request_from_the_cli_is_applied() {
    let api = FakeApi::start();
    let (rig, board) = board(&api);

    let result: Result<TaskApplyResult, RpcError> = rpc(
        &rig,
        "task.apply",
        &params(&board, "setStatus", &[("status", json!("closed"))]),
    );

    let result = result.expect("the CLI may write an issue");
    assert!(
        matches!(result.result, Some(ApplyResult::Ok { .. })),
        "{result:?}"
    );
    assert_eq!(api.state().writes(), ["PATCH /repos/acme/edge/issues/1"]);
}

#[test]
fn a_run_agents_op_that_names_no_issue_is_refused_too() {
    let api = FakeApi::start();
    let (rig, board) = board(&api);
    // A create names no task: the rule is the source's, so a future create op of the pack is covered as well.
    let mut create = params(&board, "create", &[("title", json!("New"))]);
    create.source = Some("github".to_string());
    create.apply.id = None;

    let answers = as_a_run_agent(&rig, "run-8", &[("task.apply", json!(create))]);

    assert_eq!(answers.len(), 1, "{answers:?}");
    assert_eq!(
        answers[0]["code"],
        json!(code::NOT_PERMITTED),
        "{answers:?}"
    );
    assert!(
        answers[0]["message"]
            .as_str()
            .is_some_and(|text| text.contains("run run-8 may not write to github")),
        "{answers:?}"
    );
    assert_eq!(
        api.state().writes(),
        Vec::<String>::new(),
        "the pack was never asked"
    );
}
