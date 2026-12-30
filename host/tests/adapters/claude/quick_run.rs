//! A prompt run of `collide/quick` through the daemon, up to review (ts-0078-ye; Stage 3c): `run.start` on a board
//! and a scratch task makes a worktree on `collide/<run>`, runs the builder under a shim with fake Claude as
//! `claude`, moves the task by category and ends in a `Review` Queue item; `run.diff` shows what the branch changed
//! since the commit recorded at start. Each test has a daemon of its own under a temp root (`Fixture`): git reads no
//! configuration, every command the test runs clears its environment, and nothing here reads the owner's files.

use super::accept::at_any_time;
use super::common::{TempRoot, wait_until};
use super::fake::recording;
use super::file_run::{Fixture, Setup, no_result_recording};
use super::pause::{edited, written};
use collide_core::agent::PermissionReply;
use collide_core::events::EventBody;
use collide_core::item::Category;
use collide_core::owner::{
    AnswerKind, BoardOpenParams, BoardOpenResult, CollapsedFolder, DiffFile, DiffStatus,
    ExternalEffectWire, GrantAuthorizeParams, GrantAuthorizeResult, QueueAnswer, QueueAnswerResult,
    QueueItem, QueueKind, RunDiffParams, RunDiffResult, RunGetParams, RunGetResult, RunListParams,
    RunListResult, RunPreviewResult, RunRecordParams, RunRecordResult, RunStartParams,
    RunStartResult, RunStopParams, RunStopResult, TaskApplyParams, TaskApplyResult, TaskGetParams,
    TaskGetResult, code,
};
use collide_core::provider::{ApplyParams, ApplyResult, Task};
use collide_core::state::{PauseCause, PhaseState, RunState, WorkspaceState};
use collide_host::owner_client::ClientError;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

// ---- helpers ------------------------------------------------------------------------------------------------------

pub(super) const PROMPT: &str = "Rename the widget";

/// Runs git in `dir` with a cleared environment and returns what it printed.
pub(super) fn git_out(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", super::common::SYSTEM_PATH)
        .env("HOME", "/nonexistent")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

pub(super) fn call<P: Serialize, R: DeserializeOwned>(
    fx: &mut Fixture,
    method: &str,
    params: &P,
) -> R {
    fx.client
        .call(method, params, Some(Duration::from_secs(60)))
        .unwrap_or_else(|error| panic!("{method}: {error}"))
}

/// The code and message of the error the daemon answers `method` with.
pub(super) fn rpc_error<P: Serialize>(fx: &mut Fixture, method: &str, params: &P) -> (i64, String) {
    let answer: Result<Value, ClientError> =
        fx.client
            .call(method, params, Some(Duration::from_secs(60)));
    match answer {
        Err(ClientError::Rpc(error)) => (error.code, error.message),
        other => panic!("{method} should be refused, and gave {other:?}"),
    }
}

pub(super) fn open(fx: &mut Fixture, folder: &Path) -> String {
    let opened: BoardOpenResult = call(
        fx,
        "board.open",
        &BoardOpenParams {
            root: folder.to_str().unwrap().to_string(),
            init_git: false,
        },
    );
    opened.board.expect("the folder opens as a board").id
}

/// A board rooted at `folder` itself, as a build before ts-0191-nv stored one for a linked worktree. `board.open` now
/// roots a worktree's board at the main checkout, so a test of a board rooted at a worktree stores its board this way.
pub(super) fn stored_board(fx: &Fixture, folder: &Path) -> String {
    collide_host::store::Store::open(&fx.paths().store_dir)
        .unwrap()
        .open_board(folder.to_str().unwrap(), &|_| false)
        .unwrap()
}

pub(super) fn apply(
    fx: &mut Fixture,
    board: &str,
    op: &str,
    id: Option<&str>,
    args: Value,
) -> ApplyResult {
    let params = TaskApplyParams {
        board: board.to_string(),
        source: Some("scratch".to_string()),
        apply: ApplyParams {
            actor: None,
            op: op.to_string(),
            id: id.map(str::to_string),
            args: serde_json::from_value::<BTreeMap<String, Value>>(args).unwrap(),
            version: None,
            checkout: None,
        },
        commit: false,
    };
    call::<_, TaskApplyResult>(fx, "task.apply", &params)
        .result
        .expect("a scratch write is applied, never queued")
}

/// A scratch task with `prompt`, and its key.
pub(super) fn create(fx: &mut Fixture, board: &str, prompt: &str) -> String {
    match apply(fx, board, "create", None, json!({"prompt": prompt})) {
        ApplyResult::Ok { task, .. } => task.key,
        other => panic!("create should work: {other:?}"),
    }
}

pub(super) fn task(fx: &mut Fixture, board: &str, key: &str) -> Task {
    call::<_, TaskGetResult>(
        fx,
        "task.get",
        &TaskGetParams {
            board: board.to_string(),
            id: key.to_string(),
            checkout: None,
        },
    )
    .task
    .expect("the task is there")
}

pub(super) fn start_params(board: &str, tasks: &[&str], workflow: Option<&str>) -> RunStartParams {
    RunStartParams {
        board: board.to_string(),
        tasks: tasks.iter().map(ToString::to_string).collect(),
        workflow: workflow.map(str::to_string),
        line: None,
        launch: BTreeMap::new(),
        profile: None,
        view: None,
        mode: Default::default(),
        budget_usd: None,
        guard_mode: None,
        presence: Default::default(),
        approved_external: Vec::new(),
    }
}

pub(super) fn start(fx: &mut Fixture, params: &RunStartParams) -> RunStartResult {
    call(fx, "run.start", params)
}

pub(super) fn started(fx: &mut Fixture, board: &str, key: &str) -> String {
    match start(fx, &start_params(board, &[key], None)) {
        RunStartResult::Started { run } => run,
        RunStartResult::Refused { problems } => panic!("refused: {problems:?}"),
    }
}

pub(super) fn refusal(result: RunStartResult) -> Vec<String> {
    match result {
        RunStartResult::Refused { problems } => problems
            .into_iter()
            .map(|problem| problem.message)
            .collect(),
        other => panic!("the start should be refused, and gave {other:?}"),
    }
}

pub(super) fn run_get(fx: &mut Fixture, run: &str) -> RunGetResult {
    call(
        fx,
        "run.get",
        &RunGetParams {
            run: run.to_string(),
        },
    )
}

pub(super) fn wait_state(
    fx: &mut Fixture,
    run: &str,
    want: impl Fn(&RunState) -> bool,
) -> RunState {
    let until = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let state = run_get(fx, run).summary.state;
        if want(&state) {
            return state;
        }
        assert!(
            std::time::Instant::now() < until,
            "the run stayed {state:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub(super) fn wait_ended(fx: &mut Fixture, run: &str) -> RunState {
    wait_state(fx, run, |state| matches!(state, RunState::Ended { .. }))
}

pub(super) fn wait_item(fx: &mut Fixture, run: &str, kind: QueueKind) -> QueueItem {
    let until = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(item) = fx.queue(run).into_iter().find(|item| item.kind == kind) {
            return item;
        }
        assert!(
            std::time::Instant::now() < until,
            "no {kind:?} item for {run}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub(super) fn answer(fx: &mut Fixture, item: &QueueItem, answer: QueueAnswer) -> QueueAnswerResult {
    call(
        fx,
        "queue.answer",
        &collide_core::owner::QueueAnswerParams {
            item: item.id.clone(),
            answer,
        },
    )
}

pub(super) fn diff(fx: &mut Fixture, run: &str, path: Option<&str>) -> RunDiffResult {
    call(
        fx,
        "run.diff",
        &RunDiffParams {
            run: run.to_string(),
            path: path.map(str::to_string),
        },
    )
}

/// `report.jsonl` with `steps` after the turn it waits for, in `root`.
pub(super) fn report_with(root: &TempRoot, steps: &[Value]) -> PathBuf {
    report_named(root, "quick.jsonl", PROMPT_TURN, steps)
}

/// The turn of `PROMPT`, which `report.jsonl` waits for.
pub(super) const PROMPT_TURN: &str = r#"{"expect":{"type":"user","message":{"role":"user"}}}"#;

/// `report.jsonl` as `name` in `root`, with `turn` in place of the turn it waits for and `steps` after it.
pub(super) fn report_named(root: &TempRoot, name: &str, turn: &str, steps: &[Value]) -> PathBuf {
    let text = fs::read_to_string(recording("report")).unwrap();
    let mut lines = Vec::new();
    let mut inserted = false;
    for line in text.lines() {
        if !inserted && line.starts_with("{\"expect\"") {
            lines.push(turn.to_string());
            lines.extend(steps.iter().map(Value::to_string));
            inserted = true;
        } else {
            lines.push(line.to_string());
        }
    }
    let path = root.join(name);
    fs::write(&path, lines.join("\n")).unwrap();
    path
}

pub(super) fn write_file(path: &str, text: &str) -> Value {
    json!({"write_file": {"path": path, "text": text}})
}

/// A fixture whose agent does `steps`, a board on its repository, and one scratch task with `PROMPT`.
pub(super) fn quick(root: &TempRoot, steps: &[Value]) -> (Fixture, String, String) {
    quick_in(Fixture::new(&report_with(root, steps), Setup::default()))
}

/// `fx`, a board on its repository, and one scratch task with `PROMPT`.
pub(super) fn quick_in(mut fx: Fixture) -> (Fixture, String, String) {
    let repo = fx.repo.clone();
    // The identity of the merge commits that accept makes in the checkout: the daemon's git reads no global one.
    git_out(&repo, &["config", "user.name", "test"]);
    git_out(&repo, &["config", "user.email", "test@example.invalid"]);
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, PROMPT);
    (fx, board, key)
}

pub(super) fn file(path: &str, status: DiffStatus, additions: u32, deletions: u32) -> DiffFile {
    DiffFile {
        path: path.to_string(),
        old_path: None,
        status,
        additions: Some(additions),
        deletions: Some(deletions),
    }
}

pub(super) fn status_moves(events: &[EventBody]) -> Vec<String> {
    events
        .iter()
        .filter_map(|body| match body {
            EventBody::TaskChanged { task, .. } => {
                task.to.as_ref().map(|state| state.status.clone())
            }
            _ => None,
        })
        .collect()
}

pub(super) fn workspace_moves(events: &[EventBody]) -> Vec<WorkspaceState> {
    events
        .iter()
        .filter_map(|body| match body {
            EventBody::WorkspaceTransition { to, .. } => Some(*to),
            _ => None,
        })
        .collect()
}

// ---- the run ------------------------------------------------------------------------------------------------------

#[test]
fn a_prompt_runs_in_a_fresh_worktree_on_its_own_branch_and_ends_in_a_review_item() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let start_commit = git_out(&fx.repo, &["rev-parse", "HEAD"]);

    let run = started(&mut fx, &board, &key);
    let item = wait_item(&mut fx, &run, QueueKind::Review);
    let ended = wait_ended(&mut fx, &run);
    assert!(matches!(&ended, RunState::Ended { outcome } if outcome.as_str() == "done"));

    // The worktree is on `collide/<run>`, made from the commit the checkout was at.
    let tree = fx.workspace_dir(&run);
    assert_eq!(
        git_out(&tree, &["rev-parse", "--abbrev-ref", "HEAD"]),
        format!("collide/{run}")
    );
    assert_eq!(git_out(&tree, &["rev-parse", "HEAD"]), start_commit);

    // The task is active while the phase runs and review after it, moved by category.
    assert_eq!(status_moves(&fx.events()), ["ready", "active", "review"]);
    let held = task(&mut fx, &board, &key);
    assert_eq!(held.state.category, Category::Review);
    assert_eq!(held.body.as_deref(), Some(PROMPT));

    // One item, in Collide's words, with the three answers.
    let items = fx.queue(&run);
    assert_eq!(at_any_time(items), at_any_time(vec![item.clone()]));
    assert_eq!(item.task.as_deref(), Some(key.as_str()));
    assert_eq!(item.phase, None);
    assert_eq!(
        item.answers,
        [
            AnswerKind::Accept,
            AnswerKind::Reprompt,
            AnswerKind::Discard
        ]
    );
    assert!(!item.title.contains(PROMPT), "{}", item.title);

    // The run is in the index with its board, task, line and workflow, and its worktree is idle.
    let got = run_get(&mut fx, &run);
    assert_eq!(got.summary.workflow, "collide/quick");
    assert_eq!(got.summary.line, "main");
    assert_eq!(got.summary.tasks.len(), 1);
    assert_eq!(got.summary.tasks[0].key, key);
    assert_eq!(got.summary.tasks[0].status, "ready");
    assert_eq!(got.implementations["workspace"], "builtin");
    let listed: RunListResult = call(
        &mut fx,
        "run.list",
        &RunListParams {
            board: Some(board.clone()),
            scope: Default::default(),
            task: Some(key.clone()),
            limit: None,
            cursor: None,
        },
    );
    assert_eq!(listed.runs.len(), 1);
    let asked: TaskGetResult = call(
        &mut fx,
        "task.get",
        &TaskGetParams {
            board: board.clone(),
            id: key.clone(),
            checkout: None,
        },
    );
    assert_eq!(asked.runs, std::slice::from_ref(&run));
    wait_until("the workspace goes idle", Duration::from_secs(10), || {
        workspace_moves(&fx.events()).last() == Some(&WorkspaceState::Idle)
    });
}

#[test]
fn the_prompt_is_the_first_turn() {
    let root = TempRoot::new();
    let turn = json!({"expect": {"type": "user", "message": {"role": "user",
        "content": [{"type": "text", "text": PROMPT}]}}});
    let mut steps = vec![turn];
    steps.extend(
        fs::read_to_string(recording("report"))
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("{\"say\""))
            .map(|line| serde_json::from_str::<Value>(line).unwrap()),
    );
    let path = written(&root, "turn.jsonl", &steps);
    let mut fx = Fixture::new(&path, Setup::default());
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, PROMPT);
    let run = started(&mut fx, &board, &key);
    // Fake Claude ends with 97 on a turn that is not the one it expects, so a phase that ended saw exactly this one.
    assert_eq!(fx.wait_final(&run), PhaseState::Ended {});
}

#[test]
fn the_workflow_may_be_named() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let result = start(
        &mut fx,
        &start_params(&board, &[&key], Some("collide/quick")),
    );
    assert!(
        matches!(result, RunStartResult::Started { .. }),
        "{result:?}"
    );
}

// ---- run.diff -----------------------------------------------------------------------------------------------------

pub(super) fn changes_and_commits() -> Vec<Value> {
    vec![
        write_file("src/a.rs", "fn a() {}\n"),
        write_file("README", "hello\nmore\n"),
        write_file("node_modules/pkg/index.js", "module.exports = 1;\n"),
        write_file("node_modules/pkg/package.json", "{}\n"),
        write_file("node_modules/pkg/yarn.lock", "# yarn\n"),
        write_file("packages/web/node_modules/dep/x.js", "x"),
        write_file("target/debug/out", "binary\n"),
        write_file("pnpm-lock.yaml", "lockfileVersion: 9\n"),
        json!({"git_commit": "Add the pieces"}),
    ]
}

#[test]
fn run_diff_lists_the_files_with_counts_collapses_folders_and_gives_one_patch() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &changes_and_commits());
    let start_commit = git_out(&fx.repo, &["rev-parse", "HEAD"]);
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);

    let listed = diff(&mut fx, &run, None);
    assert_eq!(listed.base, start_commit);
    assert_eq!(
        listed.head,
        git_out(&fx.repo, &["rev-parse", &format!("collide/{run}")])
    );
    assert_eq!(
        listed.files,
        [
            file("README", DiffStatus::Modified, 1, 0),
            file("node_modules/pkg/yarn.lock", DiffStatus::Added, 1, 0),
            file("pnpm-lock.yaml", DiffStatus::Added, 1, 0),
            file("src/a.rs", DiffStatus::Added, 1, 0),
        ],
        "lock files are shown even under a collapsed folder"
    );
    assert_eq!(
        listed.collapsed,
        [
            CollapsedFolder {
                path: "node_modules".to_string(),
                files: 2,
                bytes: 20 + 3,
            },
            CollapsedFolder {
                path: "packages/web/node_modules".to_string(),
                files: 1,
                bytes: 1,
            },
            CollapsedFolder {
                path: "target".to_string(),
                files: 1,
                bytes: 7,
            },
        ]
    );
    assert_eq!(listed.more, 0);
    assert_eq!(listed.patch, None);

    let one = diff(&mut fx, &run, Some("src/a.rs"))
        .patch
        .expect("a patch");
    assert_eq!(one.path, "src/a.rs");
    assert!(one.text.contains("+++ b/src/a.rs"), "{}", one.text);
    assert!(one.text.contains("+fn a() {}"), "{}", one.text);
    assert!(!one.truncated);
    assert_eq!(one.bytes, one.text.len() as u64);
    let readme = diff(&mut fx, &run, Some("README")).patch.expect("a patch");
    assert!(readme.text.contains("+more"), "{}", readme.text);
    assert!(!readme.text.contains("a.rs"), "{}", readme.text);
}

#[test]
fn a_file_with_no_change_has_no_patch() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "a\n")]);
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);
    let (error_code, message) = rpc_error(
        &mut fx,
        "run.diff",
        &RunDiffParams {
            run: run.clone(),
            path: Some("README".to_string()),
        },
    );
    assert_eq!(error_code, code::NOT_FOUND);
    assert!(message.contains("README"), "{message}");
}

#[test]
fn a_run_the_daemon_never_heard_of_has_no_diff() {
    let root = TempRoot::new();
    let (mut fx, _, _) = quick(&root, &[]);
    let (error_code, _) = rpc_error(
        &mut fx,
        "run.diff",
        &RunDiffParams {
            run: "run-0-0".to_string(),
            path: None,
        },
    );
    assert_eq!(error_code, code::NOT_FOUND);
}

#[test]
fn a_file_task_run_has_no_review_diff() {
    let root = TempRoot::new();
    let (mut fx, _, _) = quick(&root, &[]);
    let run = fx.started();
    fx.wait_final(&run);
    let (error_code, message) = rpc_error(&mut fx, "run.diff", &RunDiffParams { run, path: None });
    assert_eq!(error_code, code::NOT_FOUND);
    assert!(message.contains("prompt run"), "{message}");
}

#[test]
fn the_diff_is_against_the_commit_recorded_at_start_when_the_checkout_moves_on_during_the_run() {
    let root = TempRoot::new();
    let mark = root.join("mark");
    let (mut fx, board, key) = quick(
        &root,
        &[
            write_file("a.txt", "a\n"),
            json!({"touch": mark.to_str().unwrap()}),
            json!({"sleep": 2}),
        ],
    );
    let start_commit = git_out(&fx.repo, &["rev-parse", "HEAD"]);
    let run = started(&mut fx, &board, &key);
    wait_until("the agent has written", Duration::from_secs(30), || {
        mark.exists()
    });
    // The checkout moves on: a commit on `main` while the run is going.
    fs::write(fx.repo.join("later.txt"), "later\n").unwrap();
    git_out(&fx.repo, &["add", "."]);
    git_out(&fx.repo, &["commit", "-q", "-m", "later"]);
    assert_ne!(git_out(&fx.repo, &["rev-parse", "HEAD"]), start_commit);
    wait_item(&mut fx, &run, QueueKind::Review);

    let listed = diff(&mut fx, &run, None);
    assert_eq!(listed.base, start_commit);
    let paths: Vec<&str> = listed.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["a.txt"]);
}

// ---- what the agent left uncommitted ------------------------------------------------------------------------------

#[test]
fn what_the_agent_left_uncommitted_is_committed_by_collide_in_a_commit_that_says_so() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(
        &root,
        &[
            write_file("a.txt", "a\n"),
            json!({"git_commit": "Add a"}),
            write_file("b.txt", "b\n"),
            write_file("README", "hello\nmore\n"),
        ],
    );
    let start_commit = git_out(&fx.repo, &["rev-parse", "HEAD"]);
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);
    let tree = fx.workspace_dir(&run);

    assert_eq!(git_out(&tree, &["status", "--porcelain"]), "");
    let log = git_out(
        &tree,
        &["log", "--format=%an|%s", &format!("{start_commit}..HEAD")],
    );
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        [
            "Collide|Commit what the agent left uncommitted",
            "Fake Claude|Add a"
        ]
    );
    let listed = diff(&mut fx, &run, None);
    let paths: Vec<&str> = listed.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["README", "a.txt", "b.txt"]);
}

#[test]
fn a_phase_that_left_nothing_uncommitted_gets_no_commit_of_collides() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(
        &root,
        &[write_file("a.txt", "a\n"), json!({"git_commit": "Add a"})],
    );
    let start_commit = git_out(&fx.repo, &["rev-parse", "HEAD"]);
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);
    let count = git_out(
        &fx.workspace_dir(&run),
        &["rev-list", "--count", &format!("{start_commit}..HEAD")],
    );
    assert_eq!(count, "1");
}

// ---- permission requests ------------------------------------------------------------------------------------------

#[test]
fn a_permission_request_in_a_quick_run_is_a_queue_item_and_allow_lets_the_phase_go_on() {
    let mut fx = Fixture::new(&recording("permission-request"), Setup::default());
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, PROMPT);
    let run = started(&mut fx, &board, &key);

    let item = wait_item(&mut fx, &run, QueueKind::Permission);
    assert_eq!(
        fx.phases.state(&Fixture::key(&run)),
        Some(PhaseState::Running {}),
        "the phase waits, it is not paused"
    );
    let result = answer(
        &mut fx,
        &item,
        QueueAnswer::Permission {
            reply: PermissionReply::Allow {},
        },
    );
    assert_eq!(result, QueueAnswerResult::Done {});
    let review = wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(review.answers[0], AnswerKind::Accept);
    assert_eq!(fx.queue(&run), [review], "the request left the Queue");
}

#[test]
fn a_deny_in_a_quick_run_is_told_to_the_agent_and_the_phase_goes_on() {
    let root = TempRoot::new();
    let denied = edited(&root, "permission-request", |line| {
        if line.starts_with("{\"expect\": {\"type\": \"control_response\"")
            || line.starts_with("{\"expect\":{\"type\":\"control_response\"")
        {
            Some(
                json!({"expect": {"type": "control_response", "response": {"subtype": "success",
                    "request_id": "req-01", "response": {"behavior": "deny", "message": "Not now."}}}})
                .to_string(),
            )
        } else {
            Some(line.to_string())
        }
    });
    let mut fx = Fixture::new(&denied, Setup::default());
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, PROMPT);
    let run = started(&mut fx, &board, &key);
    let item = wait_item(&mut fx, &run, QueueKind::Permission);
    let result = answer(
        &mut fx,
        &item,
        QueueAnswer::Permission {
            reply: PermissionReply::Deny {
                message: Some("Not now.".to_string()),
            },
        },
    );
    assert_eq!(result, QueueAnswerResult::Done {});
    // Fake Claude ends with 97 on an answer that does not match, so a phase that ended saw the deny and its message.
    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(fx.wait_final(&run), PhaseState::Ended {});
}

// ---- a run that does not end well ---------------------------------------------------------------------------------

#[test]
fn a_phase_that_fails_gets_a_review_item_with_only_reprompt_and_discard() {
    let root = TempRoot::new();
    let mut fx = Fixture::new(&no_result_recording(&root), Setup::default());
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, PROMPT);
    let run = started(&mut fx, &board, &key);

    let item = wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(item.answers, [AnswerKind::Reprompt, AnswerKind::Discard]);
    assert_eq!(item.task.as_deref(), Some(key.as_str()));
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Failed {}));
    assert_eq!(task(&mut fx, &board, &key).state.category, Category::Review);
    assert_eq!(status_moves(&fx.events()), ["ready", "active", "review"]);
}

#[test]
fn a_run_that_is_stopped_gets_a_review_item_with_only_reprompt_and_discard() {
    let root = TempRoot::new();
    let hang = written(
        &root,
        "hang.jsonl",
        &[json!({"expect": {"type": "user"}}), json!({"sleep": 60})],
    );
    let mut fx = Fixture::new(&hang, Setup::default());
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, PROMPT);
    let run = started(&mut fx, &board, &key);
    let stopped: RunStopResult = call(
        &mut fx,
        "run.stop",
        &RunStopParams {
            run: run.clone(),
            grace_secs: Some(1),
        },
    );
    assert!(matches!(
        stopped.state,
        RunState::Stopped {} | RunState::Running {}
    ));

    let item = wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(item.answers, [AnswerKind::Reprompt, AnswerKind::Discard]);
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Stopped {}));
    assert_eq!(task(&mut fx, &board, &key).state.category, Category::Review);
}

// ---- the budget ---------------------------------------------------------------------------------------------------

/// The amount after `--max-budget-usd` on the launch line of `claude` that began the run's phase.
fn budget_flag(fx: &Fixture) -> Option<String> {
    let launch = fx
        .claude
        .calls()
        .into_iter()
        .find(|call| call.contains("--session-id"))?;
    let words: Vec<&str> = launch.split_whitespace().collect();
    let at = words.iter().position(|word| *word == "--max-budget-usd")?;
    Some(words[at + 1].to_string())
}

pub(super) fn record_of(fx: &mut Fixture, run: &str) -> RunRecordResult {
    call(
        fx,
        "run.record",
        &RunRecordParams {
            run: run.to_string(),
        },
    )
}

/// What the run's record gives as its cost: the sum of its calls' costs.
pub(super) fn cost_of(record: &RunRecordResult) -> f64 {
    record
        .calls
        .iter()
        .filter_map(|call| call.cost.as_ref())
        .map(|cost| cost.amount)
        .sum()
}

pub(super) fn start_with_budget(
    fx: &mut Fixture,
    board: &str,
    key: &str,
    budget_usd: Option<f64>,
) -> RunStartResult {
    let mut params = start_params(board, &[key], None);
    params.budget_usd = budget_usd;
    start(fx, &params)
}

#[test]
fn a_prompt_started_with_a_budget_passes_it_to_claude_and_its_record_has_the_cap_and_the_cost() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let RunStartResult::Started { run } = start_with_budget(&mut fx, &board, &key, Some(2.5))
    else {
        panic!("the start is refused");
    };
    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(budget_flag(&fx).as_deref(), Some("2.5"));
    let record = record_of(&mut fx, &run);
    assert_eq!(record.budget_usd, Some(2.5));
    // The recording's one turn cost 0.0041, and that is the run's cost.
    assert!((cost_of(&record) - 0.0041).abs() < 1e-9, "{record:?}");
}

#[test]
fn a_prompt_started_with_no_budget_has_no_cap() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(budget_flag(&fx), None);
    assert_eq!(record_of(&mut fx, &run).budget_usd, None);
}

#[test]
fn a_budget_that_is_not_above_zero_is_refused_and_starts_nothing() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    for budget in [0.0, -1.0] {
        let problems = refusal(start_with_budget(&mut fx, &board, &key, Some(budget)));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("budget"), "{}", problems[0]);
    }
    nothing_started(&mut fx, &board, &key);
}

#[test]
fn a_phase_that_reaches_its_budget_stops_the_run_and_leaves_its_work_for_review() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick_in(Fixture::new(&recording("error-result"), Setup::default()));
    let RunStartResult::Started { run } = start_with_budget(&mut fx, &board, &key, Some(0.003))
    else {
        panic!("the start is refused");
    };
    let item = wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(item.answers, [AnswerKind::Reprompt, AnswerKind::Discard]);
    assert!(
        item.title.contains("stopped at its budget"),
        "{}",
        item.title
    );
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Stopped {}));
    // Nothing waits on the person to stop it, and the worktree and the task are as any finished run's are.
    assert!(
        fx.queue(&run)
            .iter()
            .all(|each| each.kind == QueueKind::Review)
    );
    assert!(fx.workspace_dir(&run).is_dir());
    assert_eq!(task(&mut fx, &board, &key).state.category, Category::Review);
    let record = record_of(&mut fx, &run);
    assert_eq!(record.failure.as_deref(), Some("budget"));
    assert_eq!(record.budget_usd, Some(0.003));
    assert!((cost_of(&record) - 0.00353).abs() < 1e-9, "{record:?}");
    drop(root);
}

// ---- what is refused ----------------------------------------------------------------------------------------------

fn nothing_started(fx: &mut Fixture, board: &str, key: &str) {
    let listed: RunListResult = call(
        fx,
        "run.list",
        &RunListParams {
            board: Some(board.to_string()),
            scope: Default::default(),
            task: None,
            limit: None,
            cursor: None,
        },
    );
    assert!(listed.runs.is_empty(), "{:?}", listed.runs);
    assert_eq!(task(fx, board, key).state.category, Category::Ready);
    assert!(fx.queue_all().is_empty());
}

#[test]
fn a_checkout_with_a_detached_head_is_refused_in_collides_words() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    git_out(&fx.repo, &["checkout", "-q", "--detach"]);
    let problems = refusal(start(&mut fx, &start_params(&board, &[&key], None)));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("not on a branch"), "{}", problems[0]);
    assert!(problems[0].contains("detached"), "{}", problems[0]);
    nothing_started(&mut fx, &board, &key);
}

#[test]
fn an_unknown_workflow_is_refused_in_collides_words() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let problems = refusal(start(
        &mut fx,
        &start_params(&board, &[&key], Some("collide/nonexistent")),
    ));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("collide/nonexistent"),
        "{}",
        problems[0]
    );
    assert!(problems[0].contains("not known"), "{}", problems[0]);
    nothing_started(&mut fx, &board, &key);
}

#[test]
fn a_task_that_is_not_there_or_not_ready_or_not_scratch_is_refused_with_its_key() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let missing = refusal(start(&mut fx, &start_params(&board, &["scratch:99"], None)));
    assert!(missing[0].contains("scratch:99"), "{}", missing[0]);
    let other = refusal(start(&mut fx, &start_params(&board, &["plan:ts-1"], None)));
    assert!(other[0].contains("plan:ts-1"), "{}", other[0]);
    let two = refusal(start(
        &mut fx,
        &start_params(&board, &[&key, "scratch:2"], None),
    ));
    assert!(two[0].contains("one task"), "{}", two[0]);
    apply(
        &mut fx,
        &board,
        "setStatus",
        Some(&key),
        json!({"status": "done"}),
    );
    let done = refusal(start(&mut fx, &start_params(&board, &[&key], None)));
    assert!(done[0].contains(&key), "{}", done[0]);
    assert!(done[0].contains("ready"), "{}", done[0]);
}

#[test]
fn a_task_with_a_run_going_cannot_be_started_again() {
    let root = TempRoot::new();
    let hang = written(
        &root,
        "hang.jsonl",
        &[json!({"expect": {"type": "user"}}), json!({"sleep": 60})],
    );
    let mut fx = Fixture::new(&hang, Setup::default());
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, PROMPT);
    let run = started(&mut fx, &board, &key);
    let again = refusal(start(&mut fx, &start_params(&board, &[&key], None)));
    assert!(again[0].contains("active"), "{}", again[0]);
    let _: RunStopResult = call(
        &mut fx,
        "run.stop",
        &RunStopParams {
            run,
            grace_secs: Some(1),
        },
    );
}

#[test]
fn a_run_that_will_not_start_leaves_its_task_ready() {
    let mut fx = Fixture::new(&recording("report"), Setup::default());
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, PROMPT);
    // The claude binary is gone from the path of the base environment, so the phase cannot start.
    fs::remove_file(fx.root.join("bin/claude")).unwrap();
    let problems = refusal(start(&mut fx, &start_params(&board, &[&key], None)));
    assert!(problems[0].contains("claude"), "{}", problems[0]);
    assert_eq!(task(&mut fx, &board, &key).state.category, Category::Ready);
    assert_eq!(status_moves(&fx.events()), ["ready", "active", "ready"]);
}

// ---- a board that is a linked worktree ----------------------------------------------------------------------------

#[test]
fn a_board_whose_root_is_a_linked_worktree_runs_from_the_branch_it_is_on() {
    let root = TempRoot::new();
    let (mut fx, _, _) = quick(&root, &[write_file("a.txt", "a\n")]);
    let linked = fx.root.join("linked");
    git_out(
        &fx.repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            linked.to_str().unwrap(),
        ],
    );
    fs::write(linked.join("feature.txt"), "f\n").unwrap();
    git_out(&linked, &["add", "."]);
    git_out(&linked, &["commit", "-q", "-m", "feature work"]);
    let feature_head = git_out(&linked, &["rev-parse", "HEAD"]);
    let linked = collide_host::os::fs::canonicalize(linked).unwrap();

    let board = stored_board(&fx, &linked);
    let key = create(&mut fx, &board, PROMPT);
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);

    assert_eq!(run_get(&mut fx, &run).summary.line, "feature");
    let listed = diff(&mut fx, &run, None);
    assert_eq!(listed.base, feature_head);
    let paths: Vec<&str> = listed.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["a.txt"]);
    let tree = fx.workspace_dir(&run);
    assert!(
        tree.join("feature.txt").is_file(),
        "it started from `feature`"
    );
    assert_eq!(
        git_out(&tree, &["rev-parse", "--abbrev-ref", "HEAD"]),
        format!("collide/{run}")
    );
}

// ---- Stage 9a: run.preview and collide/review launch --------------------------------------------------------------

#[test]
fn run_preview_resolves_workflow_phases_and_task_readiness() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);

    let quick_preview: RunPreviewResult =
        call(&mut fx, "run.preview", &start_params(&board, &[&key], None));
    assert_eq!(quick_preview.workflow, "collide/quick");
    assert_eq!(
        quick_preview
            .phases
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["build"]
    );
    assert_eq!(
        quick_preview
            .implementations
            .get("workspace")
            .map(String::as_str),
        Some("builtin")
    );
    assert_eq!(
        quick_preview
            .implementations
            .get("integrate")
            .map(String::as_str),
        Some("collide/merge-local")
    );
    assert_eq!(quick_preview.tasks.len(), 1);
    assert!(quick_preview.tasks[0].accepted);
    assert!(quick_preview.tasks[0].lacks.is_none());

    let review_preview: RunPreviewResult = call(
        &mut fx,
        "run.preview",
        &start_params(&board, &[&key], Some("collide/review")),
    );
    assert_eq!(review_preview.workflow, "collide/review");
    assert_eq!(
        review_preview
            .phases
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        [
            "build",
            "review",
            "adjudicate",
            "fix",
            "closing_fix",
            "acceptance"
        ]
    );
    assert!(review_preview.tasks[0].accepted);

    // Non-ready task is reported as not accepted with a clear `lacks` reason.
    apply(
        &mut fx,
        &board,
        "setStatus",
        Some(&key),
        json!({"status": "done"}),
    );
    let not_ready: RunPreviewResult =
        call(&mut fx, "run.preview", &start_params(&board, &[&key], None));
    assert!(!not_ready.tasks[0].accepted);
    assert!(
        not_ready.tasks[0]
            .lacks
            .as_deref()
            .unwrap_or("")
            .contains("ready")
    );

    // Unknown workflow fails with CONFLICT.
    let (err_code, err_msg) = rpc_error(
        &mut fx,
        "run.preview",
        &start_params(&board, &[&key], Some("collide/nope")),
    );
    assert_eq!(err_code, code::CONFLICT);
    assert!(err_msg.contains("collide/nope"), "{err_msg}");
}

/// Commits the board's own pack `mine`, whose `workflows:` is `workflows`.
pub(super) fn own_pack(fx: &Fixture, workflows: &str) {
    let pack = fx.repo.join(".collide/packs/mine");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(
        pack.join("pack.yaml"),
        format!("apiVersion: collide/v0\nname: mine\nversion: 1.0.0\nworkflows:\n{workflows}"),
    )
    .unwrap();
    std::fs::write(
        fx.repo.join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/mine\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "a pack"]);
}

pub(super) fn trust_the_line(fx: &mut Fixture, board: &str) {
    let line = git_out(&fx.repo, &["symbolic-ref", "--short", "HEAD"])
        .trim()
        .to_string();
    let review: Value = call(
        fx,
        "board.trust_review",
        &json!({ "board": board, "line": line }),
    );
    let _: Value = call(
        fx,
        "board.trust",
        &json!({ "board": board, "line": line, "hash": review["trust"]["hash"] }),
    );
}

const ONE_PHASE: &str =
    "  careful:\n    phases:\n      make: { role: collide/builder, prompt: make }\n";

const ASKS_TO_PUSH: &str = "  ship:\n    external:\n      - { host: github.com, target: owner/repo, effect: push, sign_in: github, branches: [feat/a] }\n    phases:\n      make: { role: collide/builder, prompt: make }\n";

fn push_check(fx: &mut Fixture, run: &str, target: &str, branch: &str) -> GrantAuthorizeResult {
    let params = GrantAuthorizeParams {
        launch_id: run.to_string(),
        host: "github.com".to_string(),
        target: target.to_string(),
        effect: ExternalEffectWire::Push,
        branch: Some(branch.to_string()),
        force: false,
    };
    call(fx, "grant.authorize", &params)
}

#[test]
fn a_run_holds_only_the_external_actions_approved_with_its_start_and_only_while_it_lasts() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("made.txt", "ok\n")]);
    own_pack(&fx, ASKS_TO_PUSH);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/ship"));
    let preview: RunPreviewResult = call(&mut fx, "run.preview", &params);
    assert_eq!(preview.external.len(), 1);

    // More than the workflow asks for is refused.
    params.approved_external = preview.external.clone();
    params.approved_external[0]
        .branches
        .push("main".to_string());
    let refused = refusal(start(&mut fx, &params));
    assert!(refused[0].contains("approved"), "{refused:?}");

    params.approved_external = preview.external;
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("the run starts");
    };
    let review = wait_item(&mut fx, &run, QueueKind::Review);
    let answered = answer(&mut fx, &review, QueueAnswer::Accept {});
    assert!(
        matches!(answered, QueueAnswerResult::Merged { .. }),
        "{answered:?}"
    );
    let after = push_check(&mut fx, &run, "owner/repo", "feat/a");
    assert!(!after.permitted, "{after:?}");
    assert!(after.reason.contains("ended"), "{after:?}");
}

#[test]
fn a_live_run_is_permitted_what_was_approved_and_nothing_else() {
    let root = TempRoot::new();
    let hang = [json!({"expect": {"type": "user"}}), json!({"sleep": 60})];
    let (mut fx, board, key) = quick(&root, &hang);
    own_pack(&fx, ASKS_TO_PUSH);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/ship"));
    let preview: RunPreviewResult = call(&mut fx, "run.preview", &params);
    params.approved_external = preview.external;
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("the run starts");
    };
    assert!(push_check(&mut fx, &run, "owner/repo", "feat/a").permitted);
    assert!(!push_check(&mut fx, &run, "owner/repo", "main").permitted);
    assert!(!push_check(&mut fx, &run, "other/repo", "feat/a").permitted);
    let _: RunStopResult = call(
        &mut fx,
        "run.stop",
        &RunStopParams {
            run: run.clone(),
            grace_secs: Some(1),
        },
    );
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Stopped {}));
    assert!(!push_check(&mut fx, &run, "owner/repo", "feat/a").permitted);
}

#[test]
fn a_workflow_of_the_boards_own_pack_is_previewed_and_run_once_its_line_is_trusted() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("made.txt", "ok\n")]);
    own_pack(&fx, ONE_PHASE);
    let params = start_params(&board, &[&key], Some("mine/careful"));

    let refused = refusal(start(&mut fx, &params));
    assert!(refused[0].contains("not trusted"), "{refused:?}");

    trust_the_line(&mut fx, &board);
    let preview: RunPreviewResult = call(&mut fx, "run.preview", &params);
    let names: Vec<&str> = preview.phases.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["make"]);
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("the run starts");
    };
    let review = wait_item(&mut fx, &run, QueueKind::Review);
    let got = run_get(&mut fx, &run);
    assert_eq!(got.summary.workflow, "mine/careful");
    let phases: Vec<&str> = got.summary.phases.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(phases, ["make"]);
    // Accept compares the branch with where the phase ended, so it has to find the phase by its own name.
    let answered = answer(&mut fx, &review, QueueAnswer::Accept {});
    assert!(
        matches!(answered, QueueAnswerResult::Merged { .. }),
        "{answered:?}"
    );
}

#[test]
fn a_workflow_that_starts_with_what_the_daemon_cannot_run_yet_is_refused_by_name() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    own_pack(
        &fx,
        "  odd:\n    phases:\n      look: { role: tester, prompt: look }\n",
    );
    trust_the_line(&mut fx, &board);

    let refused = refusal(start(
        &mut fx,
        &start_params(&board, &[&key], Some("mine/odd")),
    ));

    assert!(refused[0].contains("tester"), "{refused:?}");
}

#[test]
fn a_workflow_with_a_phase_name_no_folder_can_hold_is_refused_before_the_task_moves() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    own_pack(
        &fx,
        "  odd:\n    phases:\n      \"code review\": { role: collide/builder, prompt: look }\n  \
         clash:\n    phases:\n      fix: { role: collide/builder, prompt: fix }\n      \
         fix.2: { role: collide/builder, prompt: fix }\n",
    );
    trust_the_line(&mut fx, &board);

    for (workflow, phase) in [("mine/odd", "code review"), ("mine/clash", "fix.2")] {
        let refused = refusal(start(
            &mut fx,
            &start_params(&board, &[&key], Some(workflow)),
        ));
        assert!(refused[0].contains(phase), "{refused:?}");
    }
}

#[test]
fn a_built_in_workflow_starts_on_a_board_whose_own_files_do_not_load() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("made.txt", "ok\n")]);
    std::fs::create_dir_all(fx.repo.join(".collide")).unwrap();
    std::fs::write(fx.repo.join(".collide/board.yaml"), "packs: 7\n").unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "a broken board"]);

    let run = started(&mut fx, &board, &key);

    wait_item(&mut fx, &run, QueueKind::Review);
}

#[test]
fn collide_review_workflow_runs_and_records_its_workflow_name() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("reviewed.txt", "ok\n")]);
    let run = match start(
        &mut fx,
        &start_params(&board, &[&key], Some("collide/review")),
    ) {
        RunStartResult::Started { run } => run,
        RunStartResult::Refused { problems } => panic!("refused: {problems:?}"),
    };
    // Fake Claude writes no `findings.md` during `review`, so the daemon retries the reviewer once and then pauses
    // cleanly at `QueueKind::AskHuman` (`ask_incomplete_report`).
    let until = std::time::Instant::now() + Duration::from_secs(30);
    let ask = loop {
        if let Some(item) = fx
            .queue(&run)
            .into_iter()
            .find(|item| item.kind == QueueKind::AskHuman)
        {
            break item;
        }
        if std::time::Instant::now() >= until {
            let log_path = fx.paths().log_file;
            let log_text = fs::read_to_string(&log_path).unwrap_or_default();
            panic!(
                "no AskHuman item for {run}\nevents={:?}\nqueue={:?}\nlog={log_text}",
                fx.events(),
                fx.queue(&run),
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(ask.detail.as_deref(), Some("ask_incomplete_report"));
    let got = run_get(&mut fx, &run);
    assert_eq!(got.summary.workflow, "collide/review");
    assert_eq!(
        got.summary.state,
        RunState::Paused {
            cause: PauseCause::AskHuman
        }
    );
    let spans = collide_host::store::Store::open(&fx.paths().store_dir)
        .unwrap()
        .spans(&run)
        .unwrap();
    assert!(
        spans
            .iter()
            .any(|span| span.item.as_deref() == Some(&ask.id)),
        "the wait on the person is recorded: {spans:?}"
    );
    let listed = diff(&mut fx, &run, None);
    let paths: Vec<&str> = listed.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["reviewed.txt"]);
}

#[test]
fn a_run_whose_agent_was_never_told_its_task_failed_at_its_start_and_was_not_stopped() {
    let setup = Setup {
        start_wait: Some(Duration::ZERO),
        ..Setup::default()
    };
    let (mut fx, board, key) = quick_in(Fixture::new(&recording("report"), setup));
    let run = started(&mut fx, &board, &key);

    let item = wait_item(&mut fx, &run, QueueKind::Review);
    fx.wait_final(&run);
    std::thread::sleep(Duration::from_millis(300)); // The phase's own end comes after the run's.

    assert_eq!(run_get(&mut fx, &run).summary.state, RunState::Failed {});
    assert_eq!(fx.queue(&run)[0].title, item.title);
    let record = fx.record(&run).unwrap();
    assert_eq!(record.failure.as_deref(), Some("start"));
    assert!(
        record
            .failure_evidence
            .unwrap()
            .contains("sending the task")
    );
}

#[test]
fn preview_refuses_missing_accepts_source_field_and_operation() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    own_pack(
        &fx,
        "  need_source:\n    accepts: { sources: [plan] }\n    phases:\n      make: { role: collide/builder, prompt: make }\n  \
         need_field:\n    accepts: { fields: [labelId] }\n    phases:\n      make: { role: collide/builder, prompt: make }\n  \
         need_op:\n    on_start: [{ op: comment }]\n    phases:\n      make: { role: collide/builder, prompt: make }\n",
    );
    trust_the_line(&mut fx, &board);

    for (wf, expected) in [
        ("mine/need_source", "source `scratch`"),
        ("mine/need_field", "field `labelId`"),
        ("mine/need_op", "operation `comment`"),
    ] {
        let preview: RunPreviewResult =
            call(&mut fx, "run.preview", &start_params(&board, &[&key], Some(wf)));
        assert!(!preview.tasks[0].accepted, "{wf}: {preview:?}");
        let lacks = preview.tasks[0].lacks.as_deref().unwrap_or("");
        assert!(lacks.contains(expected), "{wf}: {lacks}");
    }
}

#[test]
fn workflow_using_task_field_is_refused_for_several_tasks_in_preview_and_start() {
    let root = TempRoot::new();
    let (mut fx, board, key1) = quick(&root, &[]);
    let key2 = create(&mut fx, &board, "Second task");
    own_pack(
        &fx,
        "  labeled:\n    phases:\n      make:\n        role: collide/builder\n        prompt: make\n        env: { LABEL: \"{{ task.labelId }}\" }\n",
    );
    trust_the_line(&mut fx, &board);

    let params = start_params(&board, &[&key1, &key2], Some("mine/labeled"));
    let (err_code, err_msg) = rpc_error(&mut fx, "run.preview", &params);
    assert_eq!(err_code, code::CONFLICT);
    assert!(err_msg.contains("task.labelId"), "{err_msg}");

    let refused = refusal(start(&mut fx, &params));
    assert!(
        refused.iter().any(|msg| msg.contains("task.labelId")),
        "{refused:?}"
    );
}

#[test]
fn concurrent_launches_of_a_task_with_no_on_start_move_refuse_the_second() {
    use collide_host::owner_client::OwnerClient;
    use std::sync::{Arc, Barrier};

    let root = TempRoot::new();
    let hang = [json!({"expect": {"type": "user"}}), json!({"sleep": 60})];
    let (mut fx, board, key) = quick(&root, &hang);
    own_pack(
        &fx,
        "  no_move:\n    phases:\n      make: { role: collide/builder, prompt: make }\n",
    );
    trust_the_line(&mut fx, &board);

    let paths = fx.paths();
    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let paths = paths.clone();
        let barrier = barrier.clone();
        let params = start_params(&board, &[&key], Some("mine/no_move"));
        handles.push(std::thread::spawn(move || {
            let mut client = OwnerClient::connect(&paths, "concurrent-test").unwrap();
            barrier.wait();
            client
                .call::<_, RunStartResult>("run.start", &params, Some(Duration::from_secs(60)))
                .unwrap()
        }));
    }
    let results: Vec<RunStartResult> = handles
        .into_iter()
        .map(|h| h.join().unwrap())
        .collect();
    let started: Vec<&str> = results
        .iter()
        .filter_map(|r| match r {
            RunStartResult::Started { run } => Some(run.as_str()),
            _ => None,
        })
        .collect();
    let refused: Vec<_> = results
        .iter()
        .filter_map(|r| match r {
            RunStartResult::Refused { problems } => Some(problems),
            _ => None,
        })
        .collect();
    assert_eq!(started.len(), 1, "{results:?}");
    assert_eq!(refused.len(), 1, "{results:?}");
    assert!(
        refused[0][0].message.contains("live run"),
        "{:?}",
        refused[0]
    );

    let _: RunStopResult = call(
        &mut fx,
        "run.stop",
        &RunStopParams {
            run: started[0].to_string(),
            grace_secs: Some(1),
        },
    );
}

#[test]
fn on_start_and_on_end_fire_task_before_status_bindings_and_gate_refusal_blocks_apply() {
    use collide_core::hook::HookStatus;
    use collide_core::points::Point;

    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("done.txt", "ok\n")]);
    let pack = fx.repo.join(".collide/packs/gated");
    fs::create_dir_all(pack.join("hooks")).unwrap();
    let ok_hook = "#!/bin/sh\nprintf '{\"status\":\"ok\",\"message\":\"allowed\"}\\n' > \"$COLLIDE_RESULT\"\n";
    let deny_hook = "#!/bin/sh\nprintf '{\"status\":\"refused\",\"message\":\"denied by gate\"}\\n' > \"$COLLIDE_RESULT\"\n";
    for (name, body) in [("allow.sh", ok_hook), ("deny.sh", deny_hook)] {
        let path = pack.join("hooks").join(name);
        fs::write(&path, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    fs::write(
        pack.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: gated
version: 1.0.0
gates:
  allow_move: { script: hooks/allow.sh }
  deny_move: { script: hooks/deny.sh }
bindings:
  - { point: task.before_status, match: [active], gate: allow_move }
  - { point: task.before_status, match: [review], gate: allow_move }
workflows:
  go:
    on_start: [{ op: setStatus, args: { category: active } }]
    on_end: [{ op: setStatus, args: { category: review }, when: 'outcome == "closed"' }]
    phases:
      make: { role: collide/builder, prompt: make, then: { end: closed } }
  blocked:
    on_start: [{ op: setStatus, args: { category: active } }]
    phases:
      make: { role: collide/builder, prompt: make }
"#,
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/gated\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "gated pack"]);
    trust_the_line(&mut fx, &board);

    let RunStartResult::Started { run } =
        start(&mut fx, &start_params(&board, &[&key], Some("gated/go")))
    else {
        panic!("expected gated/go to start");
    };
    let _review = wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(task(&mut fx, &board, &key).state.category, Category::Review);
    let verdicts: Vec<_> = fx
        .events()
        .into_iter()
        .filter_map(|e| match e {
            EventBody::GateVerdict {
                run: Some(r),
                point: Some(Point::TaskBeforeStatus),
                status,
                ..
            } if r == run => Some(status),
            _ => None,
        })
        .collect();
    assert_eq!(verdicts, [HookStatus::Ok, HookStatus::Ok]);

    // Now swap the active binding to `deny_move` and verify `on_start` is refused without moving the task.
    let yaml = fs::read_to_string(pack.join("pack.yaml")).unwrap();
    fs::write(
        pack.join("pack.yaml"),
        yaml.replace(
            "match: [active], gate: allow_move",
            "match: [active], gate: deny_move",
        ),
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "deny active"]);
    trust_the_line(&mut fx, &board);

    let key2 = create(&mut fx, &board, "Should stay ready");
    let refused = refusal(start(
        &mut fx,
        &start_params(&board, &[&key2], Some("gated/blocked")),
    ));
    assert!(
        refused.iter().any(|m| m.contains("denied by gate")),
        "{refused:?}"
    );
    assert_eq!(task(&mut fx, &board, &key2).state.category, Category::Ready);
}

#[test]
fn plan_provider_on_start_and_on_end_move_by_category_and_record_only_touched_file() {
    let node_bin = std::env::var_os("PATH")
        .and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|dir| dir.join("node"))
                .find(|candidate| candidate.is_file())
        })
        .expect("node must be installed on PATH to run the real collide/plan provider");
    let root = TempRoot::new();
    let (mut fx, board, _scratch_key) = quick(&root, &[write_file("change.txt", "ok\n")]);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&node_bin, fx.root.join("bin/node")).unwrap();
    #[cfg(not(unix))]
    fs::copy(&node_bin, fx.root.join("bin/node")).unwrap();
    let epic_dir = fx.repo.join(".collide/planning/epics/ep-001-aa-alpha");
    fs::create_dir_all(epic_dir.join("tasks")).unwrap();
    fs::create_dir_all(epic_dir.join("proposals")).unwrap();
    fs::write(
        epic_dir.join("epic.md"),
        "---\nid: ep-001-aa\nkind: epic\nstatus: active\ntitle: \"Alpha\"\nowners: []\nlinks: []\n---\n",
    )
    .unwrap();
    let task_rel = ".collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-first.md";
    fs::write(
        fx.repo.join(task_rel),
        "---\nid: ts-0001-aa\nkind: task\nstatus: ready\ntitle: \"First plan task\"\nowners: []\nlinks: []\n---\n\n## Goal\nShip it.\n",
    )
    .unwrap();
    fs::write(
        epic_dir.join("proposals/pr-0001-aa-prop.md"),
        "---\nid: pr-0001-aa\nkind: proposal\nstatus: draft\ntitle: \"A proposal\"\nowners: []\nlinks: []\n---\n\n## Features\n",
    )
    .unwrap();
    own_pack(
        &fx,
        r#"  flow:
    accepts: { sources: [plan] }
    on_start: [{ op: setStatus, args: { category: active } }]
    on_end: [{ op: setStatus, args: { category: review }, when: 'outcome == "closed"' }]
    phases:
      make: { role: collide/builder, prompt: make, then: { end: closed } }
  need_field:
    accepts: { sources: [plan], fields: [labelId] }
    phases:
      make: { role: collide/builder, prompt: make }
  need_op:
    on_start: [{ op: comment }]
    phases:
      make: { role: collide/builder, prompt: make }
"#,
    );
    trust_the_line(&mut fx, &board);

    // Wait for plan source to index both items.
    wait_until("plan source indexes items", Duration::from_secs(30), || {
        let res: TaskGetResult = call(
            &mut fx,
            "task.get",
            &TaskGetParams {
                board: board.clone(),
                id: "plan:ts-0001-aa".into(),
                checkout: None,
            },
        );
        res.task.is_some()
    });

    // Preview accepts the plan task for `mine/flow`.
    let ok_preview: RunPreviewResult = call(
        &mut fx,
        "run.preview",
        &start_params(&board, &["plan:ts-0001-aa"], Some("mine/flow")),
    );
    assert!(ok_preview.tasks[0].accepted, "{ok_preview:?}");

    // Preview refuses the plan task when it lacks a required field or operation.
    for (wf, expected) in [
        ("mine/need_field", "field `labelId`"),
        ("mine/need_op", "operation `comment`"),
    ] {
        let preview: RunPreviewResult = call(
            &mut fx,
            "run.preview",
            &start_params(&board, &["plan:ts-0001-aa"], Some(wf)),
        );
        assert!(!preview.tasks[0].accepted, "{wf}: {preview:?}");
        let lacks = preview.tasks[0].lacks.as_deref().unwrap_or("");
        assert!(lacks.contains(expected), "{wf}: {lacks}");
    }

    // Preview refuses a plan proposal because its `setStatus` takes `status`, not `category`.
    let prop_preview: RunPreviewResult = call(
        &mut fx,
        "run.preview",
        &start_params(&board, &["plan:pr-0001-aa"], Some("mine/flow")),
    );
    assert!(!prop_preview.tasks[0].accepted, "{prop_preview:?}");
    let prop_lacks = prop_preview.tasks[0].lacks.as_deref().unwrap_or("");
    assert!(prop_lacks.contains("category"), "{prop_lacks}");

    // Leave an unrelated dirty file in the board root; `record` must NOT commit it.
    fs::write(fx.repo.join("unrelated.txt"), "leave me dirty\n").unwrap();

    let RunStartResult::Started { run } = start(
        &mut fx,
        &start_params(&board, &["plan:ts-0001-aa"], Some("mine/flow")),
    ) else {
        panic!("expected mine/flow to start on plan:ts-0001-aa");
    };
    let _review = wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(
        task(&mut fx, &board, "plan:ts-0001-aa").state.category,
        Category::Review
    );

    let log = git_out(&fx.repo, &["log", "-n", "2", "--name-only", "--pretty=format:%s"]);
    assert!(log.contains("Apply `setStatus` to plan:ts-0001-aa"), "{log}");
    assert!(log.contains(task_rel), "{log}");
    assert!(!log.contains("unrelated.txt"), "{log}");

    let status = git_out(&fx.repo, &["status", "--porcelain"]);
    assert!(status.contains("unrelated.txt"), "{status}");
}

#[test]
fn plan_provider_on_start_refuses_without_enqueueing_when_checkout_is_busy() {
    let node_bin = std::env::var_os("PATH")
        .and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|dir| dir.join("node"))
                .find(|candidate| candidate.is_file())
        })
        .expect("node must be installed on PATH to run the real collide/plan provider");
    let root = TempRoot::new();
    let (mut fx, board, _scratch_key) = quick(&root, &[write_file("change.txt", "ok\n")]);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&node_bin, fx.root.join("bin/node")).unwrap();
    #[cfg(not(unix))]
    fs::copy(&node_bin, fx.root.join("bin/node")).unwrap();
    let epic_dir = fx.repo.join(".collide/planning/epics/ep-001-aa-alpha");
    fs::create_dir_all(epic_dir.join("tasks")).unwrap();
    fs::write(
        epic_dir.join("epic.md"),
        "---\nid: ep-001-aa\nkind: epic\nstatus: active\ntitle: \"Alpha\"\nowners: []\nlinks: []\n---\n",
    )
    .unwrap();
    fs::write(
        epic_dir.join("tasks/ts-0001-aa-first.md"),
        "---\nid: ts-0001-aa\nkind: task\nstatus: ready\ntitle: \"First plan task\"\nowners: []\nlinks: []\n---\n\n## Goal\nShip it.\n",
    )
    .unwrap();
    fs::write(
        epic_dir.join("tasks/ts-0002-aa-second.md"),
        "---\nid: ts-0002-aa\nkind: task\nstatus: ready\ntitle: \"Second plan task\"\nowners: []\nlinks: []\n---\n\n## Goal\nDrain trigger.\n",
    )
    .unwrap();
    own_pack(
        &fx,
        r#"  flow:
    accepts: { sources: [plan] }
    on_start: [{ op: setStatus, args: { category: active } }]
    phases:
      make: { role: collide/builder, prompt: make }
"#,
    );
    trust_the_line(&mut fx, &board);

    wait_until("plan source indexes tasks", Duration::from_secs(30), || {
        ["plan:ts-0001-aa", "plan:ts-0002-aa"].iter().all(|id| {
            let res: TaskGetResult = call(
                &mut fx,
                "task.get",
                &TaskGetParams {
                    board: board.clone(),
                    id: (*id).into(),
                    checkout: None,
                },
            );
            res.task.is_some()
        })
    });

    // Simulate a merge in progress in the board checkout.
    let head = git_out(&fx.repo, &["rev-parse", "HEAD"]);
    let merge_head = fx.repo.join(".git/MERGE_HEAD");
    fs::write(&merge_head, format!("{head}\n")).unwrap();

    let problems = refusal(start(
        &mut fx,
        &start_params(&board, &["plan:ts-0001-aa"], Some("mine/flow")),
    ));
    assert!(
        problems.iter().any(|m| m.contains("merge")),
        "expected merge refusal, got {problems:?}"
    );
    assert!(
        fx.queue_all().is_empty(),
        "WriteGuard must not enqueue an on_start write: {:?}",
        fx.queue_all()
    );
    assert_eq!(
        task(&mut fx, &board, "plan:ts-0001-aa").state.category,
        Category::Ready
    );

    // Clear the merge and trigger `drain_checkout` on the board checkout via a separate plan write.
    fs::remove_file(&merge_head).unwrap();
    let drain_task = task(&mut fx, &board, "plan:ts-0002-aa");
    let drain_res: TaskApplyResult = call(
        &mut fx,
        "task.apply",
        &TaskApplyParams {
            board: board.clone(),
            source: Some("plan".to_string()),
            apply: ApplyParams {
                actor: None,
                op: "setStatus".to_string(),
                id: Some("ts-0002-aa".to_string()),
                args: serde_json::from_value::<BTreeMap<String, Value>>(json!({"status": "ready"}))
                    .unwrap(),
                version: Some(drain_task.version),
                checkout: None,
            },
            commit: false,
        },
    );
    assert!(drain_res.result.is_some(), "{drain_res:?}");

    assert_eq!(
        task(&mut fx, &board, "plan:ts-0001-aa").state.category,
        Category::Ready
    );
    let log = git_out(&fx.repo, &["log", "-n", "5", "--pretty=format:%s"]);
    assert!(
        !log.contains("Apply `setStatus` to plan:ts-0001-aa"),
        "unexpected commit for refused on_start: {log}"
    );
    assert!(fx.queue_all().is_empty(), "{:?}", fx.queue_all());
}

#[test]
fn interactive_prompt_run_defaults_outcome_to_done_and_explicit_end_keeps_its_outcome() {
    use collide_core::owner::RunMode;

    let workflows = r#"  interactive_wf:
    on_start: [{ op: setStatus, args: { category: active } }]
    on_end: [{ op: setStatus, args: { category: review }, when: 'outcome == "done"' }]
    phases:
      make: { role: collide/builder, prompt: make }
  closed_wf:
    on_start: [{ op: setStatus, args: { category: active } }]
    on_end: [{ op: setStatus, args: { category: review }, when: 'outcome == "closed"' }]
    phases:
      make: { role: collide/builder, prompt: make, then: { end: closed } }
"#;

    // (a) RunMode::Interactive skips `go_to_next_phase`; prompt run must default outcome to "done".
    {
        let root = TempRoot::new();
        let (mut fx, board, key) = quick(&root, &[]);
        let claude = fx.root.join("bin/claude");
        fs::write(
            &claude,
            "#!/bin/sh\ncase \"$1\" in --version) echo \"2.1.323 (Claude Code)\" ;; esac\nexit 0\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
        }
        own_pack(&fx, workflows);
        trust_the_line(&mut fx, &board);

        let mut params = start_params(&board, &[&key], Some("mine/interactive_wf"));
        params.mode = RunMode::Interactive;
        let run = match start(&mut fx, &params) {
            RunStartResult::Started { run } => run,
            RunStartResult::Refused { problems } => {
                panic!("expected mine/interactive_wf to start: {problems:?}")
            }
        };
        let _review = wait_item(&mut fx, &run, QueueKind::Review);
        wait_state(&mut fx, &run, |state| {
            matches!(state, RunState::Ended { outcome } if outcome.as_str() == "done")
        });
        assert_eq!(task(&mut fx, &board, &key).state.category, Category::Review);
    }

    // (b) Explicit `then: { end: closed }` must preserve outcome "closed".
    {
        let root = TempRoot::new();
        let (mut fx, board, key) = quick(&root, &[write_file("done.txt", "ok\n")]);
        own_pack(&fx, workflows);
        trust_the_line(&mut fx, &board);

        let RunStartResult::Started { run } = start(
            &mut fx,
            &start_params(&board, &[&key], Some("mine/closed_wf")),
        ) else {
            panic!("expected mine/closed_wf to start");
        };
        let _review = wait_item(&mut fx, &run, QueueKind::Review);
        wait_state(&mut fx, &run, |state| {
            matches!(state, RunState::Ended { outcome } if outcome.as_str() == "closed")
        });
        assert_eq!(task(&mut fx, &board, &key).state.category, Category::Review);
    }
}

#[test]
fn lifecycle_ops_with_missing_outcome_match_core_cel_semantics() {
    let workflows = r#"  outcome_eq_closed:
    on_start: [{ op: setStatus, args: { category: active }, when: 'outcome == "closed"' }]
    phases:
      make: { role: collide/builder, prompt: make }
  launch_outcome_mode:
    params: [outcome_mode]
    on_start: [{ op: setStatus, args: { category: active }, when: 'launch.outcome_mode == "fast"' }]
    phases:
      make: { role: collide/builder, prompt: make }
  outcome_neq_closed:
    on_start: [{ op: setStatus, args: { category: active }, when: 'outcome != "closed"' }]
    phases:
      make: { role: collide/builder, prompt: make }
"#;
    let write_pack = |fx: &Fixture| {
        let pack = fx.repo.join(".collide/packs/mine");
        fs::create_dir_all(&pack).unwrap();
        fs::write(
            pack.join("pack.yaml"),
            format!(
                "apiVersion: collide/v0\nname: mine\nversion: 1.0.0\nlaunch:\n  outcome_mode: {{ type: string, default: slow }}\nworkflows:\n{workflows}"
            ),
        )
        .unwrap();
        fs::write(
            fx.repo.join(".collide/board.yaml"),
            "packs:\n  - source: repo:.collide/packs/mine\n",
        )
        .unwrap();
        git_out(&fx.repo, &["add", ".collide"]);
        git_out(&fx.repo, &["commit", "-q", "-m", "a pack"]);
    };

    // (a) `outcome == "closed"` skips without error when `outcome` is `None`.
    {
        let root = TempRoot::new();
        let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);
        write_pack(&fx);
        trust_the_line(&mut fx, &board);

        let RunStartResult::Started { run } = start(
            &mut fx,
            &start_params(&board, &[&key], Some("mine/outcome_eq_closed")),
        ) else {
            panic!("expected mine/outcome_eq_closed to start");
        };
        assert_eq!(task(&mut fx, &board, &key).state.category, Category::Ready);
        let _review = wait_item(&mut fx, &run, QueueKind::Review);
        wait_state(&mut fx, &run, |state| matches!(state, RunState::Ended { .. }));
    }

    // (b) `launch.outcome_mode == "fast"` is evaluated (not suppressed by substring matching on `"outcome"`).
    {
        let root = TempRoot::new();
        let (mut fx, board, key) = quick(&root, &[write_file("b.txt", "ok\n")]);
        write_pack(&fx);
        trust_the_line(&mut fx, &board);

        let mut params = start_params(&board, &[&key], Some("mine/launch_outcome_mode"));
        params
            .launch
            .insert("outcome_mode".into(), serde_json::json!("fast"));
        let RunStartResult::Started { run } = start(&mut fx, &params) else {
            panic!("expected mine/launch_outcome_mode to start");
        };
        assert_eq!(task(&mut fx, &board, &key).state.category, Category::Active);
        let _review = wait_item(&mut fx, &run, QueueKind::Review);
        wait_state(&mut fx, &run, |state| matches!(state, RunState::Ended { .. }));
    }

    // (c) `outcome != "closed"` evaluates to `true` when `outcome` is `None`, matching core.
    {
        let root = TempRoot::new();
        let (mut fx, board, key) = quick(&root, &[write_file("c.txt", "ok\n")]);
        write_pack(&fx);
        trust_the_line(&mut fx, &board);

        let RunStartResult::Started { run } = start(
            &mut fx,
            &start_params(&board, &[&key], Some("mine/outcome_neq_closed")),
        ) else {
            panic!("expected mine/outcome_neq_closed to start");
        };
        assert_eq!(task(&mut fx, &board, &key).state.category, Category::Active);
        let _review = wait_item(&mut fx, &run, QueueKind::Review);
        wait_state(&mut fx, &run, |state| matches!(state, RunState::Ended { .. }));
    }
}

#[test]
fn profile_layer_order_preview_and_unknown_refusal() {
    let root = TempRoot::new();
    let (mut fx, board, _plain_key) = quick(&root, &[write_file("a.txt", "ok\n")]);
    let urgent_key = create(&mut fx, &board, "urgent fix");
    let plain_key = create(&mut fx, &board, "plain fix");

    let profiles_dir = fx.repo.join(".collide/profiles");
    let views_dir = fx.repo.join(".collide/views");
    let pack_dir = fx.repo.join(".collide/packs/wfpack");
    fs::create_dir_all(&profiles_dir).unwrap();
    fs::create_dir_all(&views_dir).unwrap();
    fs::create_dir_all(&pack_dir).unwrap();
    fs::write(
        pack_dir.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: wfpack
version: 1.0.0
launch:
  rounds: { type: integer, minimum: 1, default: 3 }
workflows:
  base_wf:
    phases:
      make: { role: collide/builder, prompt: make }
  rule_wf:
    phases:
      make: { role: collide/builder, prompt: make }
  view_wf:
    phases:
      make: { role: collide/builder, prompt: make }
  picked_wf:
    phases:
      make: { role: collide/builder, prompt: make }
"#,
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        r#"packs:
  - source: repo:.collide/packs/wfpack
profiles:
  default: base
  rules:
    - when: 'title.contains("urgent")'
      profile: rule
"#,
    )
    .unwrap();
    fs::write(
        profiles_dir.join("base.yaml"),
        "workflow: wfpack/base_wf\nlaunch: { rounds: 1 }\n",
    )
    .unwrap();
    fs::write(
        profiles_dir.join("rule.yaml"),
        "workflow: wfpack/rule_wf\nmodels: { balanced: haiku }\n",
    )
    .unwrap();
    fs::write(
        profiles_dir.join("viewp.yaml"),
        "workflow: wfpack/view_wf\nroles:\n  collide/builder: { compact_at: 120000 }\n",
    )
    .unwrap();
    fs::write(
        profiles_dir.join("picked.yaml"),
        "workflow: wfpack/picked_wf\npacks: { off: [wfpack] }\nroles:\n  collide/builder: { compact_at: 140000 }\n",
    )
    .unwrap();
    fs::write(
        views_dir.join("v.yaml"),
        "name: v\nprofile: viewp\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "profiles and view"]);
    trust_the_line(&mut fx, &board);

    let setting_of = |preview: &RunPreviewResult, key: &str| {
        preview
            .settings
            .iter()
            .find(|s| s.key == key)
            .cloned()
            .unwrap_or_else(|| panic!("missing setting `{key}` in {:?}", preview.settings))
    };

    // 4. board default
    let p_default: RunPreviewResult = call(&mut fx, "run.preview", &start_params(&board, &[&plain_key], None));
    assert_eq!(
        p_default.profile.as_ref().map(|p| (p.name.as_str(), p.reason)),
        Some(("base", collide_core::owner::ProfileReason::BoardDefault))
    );
    assert_eq!(p_default.workflow, "wfpack/base_wf");
    assert_eq!(p_default.launch.get("rounds"), Some(&json!(1)));
    assert_eq!(setting_of(&p_default, "workflow").layer, collide_core::owner::SettingLayer::Profile);
    assert_eq!(setting_of(&p_default, "launch.rounds").layer, collide_core::owner::SettingLayer::Profile);

    // 3. board rule over task
    let p_rule: RunPreviewResult = call(&mut fx, "run.preview", &start_params(&board, &[&urgent_key], None));
    assert_eq!(
        p_rule.profile.as_ref().map(|p| (p.name.as_str(), p.reason)),
        Some(("rule", collide_core::owner::ProfileReason::Rule))
    );
    assert_eq!(p_rule.workflow, "wfpack/rule_wf");
    assert_eq!(setting_of(&p_rule, "models.balanced").value, json!("haiku"));
    assert_eq!(setting_of(&p_rule, "models.balanced").layer, collide_core::owner::SettingLayer::Profile);
    assert_eq!(setting_of(&p_rule, "launch.rounds").layer, collide_core::owner::SettingLayer::Default);

    // 2. view's `profile:` beats rule
    let mut view_params = start_params(&board, &[&urgent_key], None);
    view_params.view = Some("v".into());
    let p_view: RunPreviewResult = call(&mut fx, "run.preview", &view_params);
    assert_eq!(
        p_view.profile.as_ref().map(|p| (p.name.as_str(), p.reason)),
        Some(("viewp", collide_core::owner::ProfileReason::View))
    );
    assert_eq!(p_view.workflow, "wfpack/view_wf");
    assert_eq!(
        setting_of(&p_view, "roles.collide/builder.compact_at").value,
        json!(120_000)
    );
    assert_eq!(
        setting_of(&p_view, "roles.collide/builder.compact_at").layer,
        collide_core::owner::SettingLayer::Profile
    );

    // 1. picked (`--profile`) beats view
    let mut picked_params = view_params.clone();
    picked_params.profile = Some("picked".into());
    let p_picked: RunPreviewResult = call(&mut fx, "run.preview", &picked_params);
    assert_eq!(
        p_picked.profile.as_ref().map(|p| (p.name.as_str(), p.reason)),
        Some(("picked", collide_core::owner::ProfileReason::Picked))
    );
    assert_eq!(p_picked.workflow, "wfpack/picked_wf");
    assert_eq!(setting_of(&p_picked, "packs.off").value, json!(["wfpack"]));

    // Unknown profile is refused with the known names.
    let mut bad_params = start_params(&board, &[&plain_key], None);
    bad_params.profile = Some("no-such-profile".into());
    let (err_code, err_msg) = rpc_error(&mut fx, "run.preview", &bad_params);
    assert_eq!(err_code, code::CONFLICT);
    assert!(err_msg.contains("no-such-profile"), "{err_msg}");
    for known in ["base", "picked", "rule", "viewp"] {
        assert!(err_msg.contains(known), "missing `{known}` in: {err_msg}");
    }
    let RunStartResult::Refused { problems } = start(&mut fx, &bad_params) else {
        panic!("unknown profile must be refused on run.start");
    };
    let msg = problems
        .iter()
        .map(|p| p.message.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    assert!(msg.contains("no-such-profile"), "{msg}");
    for known in ["base", "picked", "rule", "viewp"] {
        assert!(msg.contains(known), "missing `{known}` in: {msg}");
    }
}

#[test]
fn profile_switches_gate_pack_off_and_sets_compact_at() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    // Wrap the fake claude executable to record CLAUDE_CODE_AUTO_COMPACT_WINDOW for each phase launch.
    let env_log = root.path().join("compact-env.log");
    let orig = fs::read_to_string(&fx.claude.path).unwrap();
    let wrapped = orig.replacen(
        "#!/bin/sh\n",
        &format!(
            "#!/bin/sh\nif [ \"$*\" != \"--version\" ]; then echo \"${{CLAUDE_CODE_AUTO_COMPACT_WINDOW:-UNSET}}\" >> '{}'; fi\n",
            env_log.display()
        ),
        1,
    );
    let tmp = fx.claude.path.with_extension("new");
    fs::write(&tmp, wrapped).unwrap();
    #[cfg(unix)]
    crate::common::make_executable(&tmp).unwrap();
    fs::rename(&tmp, &fx.claude.path).unwrap();

    // Fixture gate pack that marks a file and refuses whenever its phase gate or point hook fires.
    let gate_marker = root.path().join("gate-fired.log");
    let gate_pack = fx.repo.join(".collide/packs/gatepack");
    fs::create_dir_all(&gate_pack).unwrap();
    let gate_script = gate_pack.join("block.sh");
    fs::write(
        &gate_script,
        format!(
            "#!/bin/sh\necho fired >> '{}'\necho '{{\"status\":\"refused\",\"message\":\"fixture gate blocked\"}}'\n",
            gate_marker.display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    crate::common::make_executable(&gate_script).unwrap();
    fs::write(
        gate_pack.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: gatepack
version: 1.0.0
gates:
  block: { script: block.sh }
bindings:
  - point: phase.before_start
    gate: block
"#,
    )
    .unwrap();

    // Workflow pack referencing gatepack/block as a phase gate as well.
    let wf_pack = fx.repo.join(".collide/packs/mine");
    fs::create_dir_all(&wf_pack).unwrap();
    fs::write(
        wf_pack.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: mine
version: 1.0.0
workflows:
  gated:
    phases:
      make:
        role: collide/builder
        prompt: make
        gates: [gatepack/block]
"#,
    )
    .unwrap();

    let profiles_dir = fx.repo.join(".collide/profiles");
    fs::create_dir_all(&profiles_dir).unwrap();
    fs::write(
        profiles_dir.join("fast.yaml"),
        r#"packs: { off: [gatepack] }
workflow: mine/gated
roles:
  collide/builder: { compact_at: 120000 }
"#,
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        r#"packs:
  - source: repo:.collide/packs/gatepack
  - source: repo:.collide/packs/mine
"#,
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "gate pack and profile"]);
    trust_the_line(&mut fx, &board);

    // Without the profile, the gate pack fires and blocks the run.
    let blocked_key = create(&mut fx, &board, "blocked without profile");
    let RunStartResult::Started { run: blocked_run } =
        start(&mut fx, &start_params(&board, &[&blocked_key], Some("mine/gated")))
    else {
        panic!("expected blocked_run to start before gatepack refuses");
    };
    let _blocked_review = wait_item(&mut fx, &blocked_run, QueueKind::Review);
    assert!(gate_marker.exists(), "fixture gatepack should have fired without profile");
    fs::remove_file(&gate_marker).unwrap();
    fs::remove_file(&env_log).ok();

    // With profile `fast`, the gate pack does NOT fire and the launch carries `compact_at: 120000`.
    let mut params = start_params(&board, &[&key], None);
    params.profile = Some("fast".into());
    let preview: RunPreviewResult = call(&mut fx, "run.preview", &params);
    assert_eq!(
        preview.profile.as_ref().map(|p| (p.name.as_str(), p.reason)),
        Some(("fast", collide_core::owner::ProfileReason::Picked))
    );
    assert_eq!(preview.workflow, "mine/gated");
    assert!(preview.settings.iter().any(|s| {
        s.key == "packs.off"
            && s.value == json!(["gatepack"])
            && s.layer == collide_core::owner::SettingLayer::Profile
    }));
    assert!(preview.settings.iter().any(|s| {
        s.key == "roles.collide/builder.compact_at"
            && s.value == json!(120_000)
            && s.layer == collide_core::owner::SettingLayer::Profile
    }));

    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("expected run to start under profile `fast`");
    };
    let _review = wait_item(&mut fx, &run, QueueKind::Review);
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Ended { .. }));
    assert!(
        !gate_marker.exists(),
        "fixture gatepack must NOT fire under profile `fast`"
    );
    let env_seen = fs::read_to_string(&env_log).unwrap_or_default();
    assert!(
        env_seen.lines().any(|line| line.trim() == "120000"),
        "expected CLAUDE_CODE_AUTO_COMPACT_WINDOW=120000 on launch, got: {env_seen:?}"
    );
}

#[test]
fn user_profile_cannot_switch_off_repo_or_builtin_pack() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    let gate_pack = fx.repo.join(".collide/packs/gatepack");
    fs::create_dir_all(&gate_pack).unwrap();
    fs::write(
        gate_pack.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: gatepack
version: 1.0.0
"#,
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/gatepack\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "add repo gatepack"]);
    trust_the_line(&mut fx, &board);

    let user_profiles = fx.root.path().join("home/.config/collide/profiles");
    fs::create_dir_all(&user_profiles).unwrap();
    fs::write(
        user_profiles.join("off-repo.yaml"),
        "packs: { off: [gatepack] }\n",
    )
    .unwrap();
    fs::write(
        user_profiles.join("off-builtin.yaml"),
        "packs: { off: [collide] }\n",
    )
    .unwrap();

    for (profile_name, pack_name) in [("off-repo", "gatepack"), ("off-builtin", "collide")] {
        let mut params = start_params(&board, &[&key], None);
        params.profile = Some(profile_name.into());
        let (err_code, err_msg) = rpc_error(&mut fx, "run.preview", &params);
        assert_eq!(err_code, code::CONFLICT);
        assert!(
            err_msg.contains("may not switch off") && err_msg.contains(pack_name),
            "preview refusal for `{profile_name}` must forbid switching off `{pack_name}`: {err_msg}"
        );
        let RunStartResult::Refused { problems } = start(&mut fx, &params) else {
            panic!("run.start must refuse user profile `{profile_name}` disabling `{pack_name}`");
        };
        let msg = problems
            .iter()
            .map(|p| p.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        assert!(
            msg.contains("may not switch off") && msg.contains(pack_name),
            "start refusal for `{profile_name}` must forbid switching off `{pack_name}`: {msg}"
        );
    }
}

#[test]
fn profile_config_disallowed_and_invalid_settings_are_refused() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    let cfg_pack = fx.repo.join(".collide/packs/cfgpack");
    fs::create_dir_all(&cfg_pack).unwrap();
    fs::write(
        cfg_pack.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: cfgpack
version: 1.0.0
config:
  repo_flag:
    type: boolean
    repoOnly: true
"#,
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/cfgpack\n",
    )
    .unwrap();
    let repo_profiles = fx.repo.join(".collide/profiles");
    fs::create_dir_all(&repo_profiles).unwrap();
    fs::write(
        repo_profiles.join("repo-per-user.yaml"),
        "config:\n  ask: { agent: claude }\n",
    )
    .unwrap();
    fs::write(
        repo_profiles.join("repo-agents.yaml"),
        "config:\n  agents: { bad: {} }\n",
    )
    .unwrap();
    fs::write(
        repo_profiles.join("repo-bad-schema.yaml"),
        "config:\n  ask: { timeout_s: 1 }\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "cfgpack and repo profiles"]);
    trust_the_line(&mut fx, &board);

    let user_profiles = fx.root.path().join("home/.config/collide/profiles");
    fs::create_dir_all(&user_profiles).unwrap();
    fs::write(
        user_profiles.join("user-non-overridable.yaml"),
        "config:\n  ask: { budget_usd: 2.0 }\n",
    )
    .unwrap();
    fs::write(
        user_profiles.join("user-repo-only.yaml"),
        "config:\n  cfgpack: { repo_flag: true }\n",
    )
    .unwrap();

    for (profile_name, expected_key) in [
        ("user-non-overridable", "ask.budget_usd"),
        ("user-repo-only", "cfgpack.repo_flag"),
        ("repo-per-user", "ask.agent"),
        ("repo-agents", "agents"),
        ("repo-bad-schema", "ask.timeout_s"),
    ] {
        let mut params = start_params(&board, &[&key], None);
        params.profile = Some(profile_name.into());
        let (err_code, err_msg) = rpc_error(&mut fx, "run.preview", &params);
        assert_eq!(err_code, code::CONFLICT);
        assert!(
            err_msg.contains(expected_key),
            "preview refusal for `{profile_name}` must name `{expected_key}`: {err_msg}"
        );
        let RunStartResult::Refused { problems } = start(&mut fx, &params) else {
            panic!("run.start must refuse profile `{profile_name}`");
        };
        let msg = problems
            .iter()
            .map(|p| p.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        assert!(
            msg.contains(expected_key),
            "start refusal for `{profile_name}` must name `{expected_key}`: {msg}"
        );
    }
}

#[test]
fn profile_fast_alias_override_does_not_poison_builder_or_reviewer_models() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    // Override models.yaml with distinct names for fast, balanced, and strong.
    let models_path = fx.root.path().join("home/.config/collide/models.yaml");
    fs::write(
        &models_path,
        "tools:\n  claude:\n    fast: { name: fast-default }\n    balanced: { name: sonnet }\n    strong: { name: opus }\n",
    )
    .unwrap();

    // Wrap the fake claude executable to log `--model <value>` for each launch.
    let model_log = root.path().join("models-launched.log");
    let orig = fs::read_to_string(&fx.claude.path).unwrap();
    let wrapped = orig.replacen(
        "#!/bin/sh\n",
        &format!(
            "#!/bin/sh\nprev=''\nfor arg in \"$@\"; do\n  if [ \"$prev\" = '--model' ]; then echo \"$arg\" >> '{}'; fi\n  prev=\"$arg\"\ndone\n",
            model_log.display()
        ),
        1,
    );
    let tmp = fx.claude.path.with_extension("new");
    fs::write(&tmp, wrapped).unwrap();
    #[cfg(unix)]
    crate::common::make_executable(&tmp).unwrap();
    fs::rename(&tmp, &fx.claude.path).unwrap();

    let profiles_dir = fx.repo.join(".collide/profiles");
    fs::create_dir_all(&profiles_dir).unwrap();
    fs::write(
        profiles_dir.join("fast-only.yaml"),
        "models: { fast: haiku }\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "fast alias override profile"]);
    trust_the_line(&mut fx, &board);

    let mut params = start_params(&board, &[&key], Some("collide/review"));
    params.profile = Some("fast-only".into());
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("expected collide/review run to start with fast-only profile");
    };
    let _ask = wait_item(&mut fx, &run, QueueKind::AskHuman);
    let seen: Vec<String> = fs::read_to_string(&model_log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    assert!(
        seen.len() >= 2,
        "expected build and review launches to record --model, got: {seen:?}"
    );
    assert_eq!(seen[0], "sonnet", "collide/builder (balanced) must not get haiku: {seen:?}");
    assert_eq!(seen[1], "opus", "collide/reviewer (strong) must not get haiku: {seen:?}");
}

#[test]
fn profile_unsafe_model_names_are_refused_before_launch() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    // 1. User profiles with unsafe model names are refused in both run.preview and run.start.
    let user_profiles = fx.root.path().join("home/.config/collide/profiles");
    fs::create_dir_all(&user_profiles).unwrap();
    fs::write(
        user_profiles.join("bad-strong.yaml"),
        "models: { strong: '../evil' }\n",
    )
    .unwrap();
    fs::write(
        user_profiles.join("bad-balanced.yaml"),
        "models: { balanced: 'bad;model' }\n",
    )
    .unwrap();

    for (profile_name, bad_value) in [("bad-strong", "../evil"), ("bad-balanced", "bad;model")] {
        let mut params = start_params(&board, &[&key], None);
        params.profile = Some(profile_name.into());
        let (err_code, err_msg) = rpc_error(&mut fx, "run.preview", &params);
        assert_eq!(err_code, code::CONFLICT);
        assert!(
            err_msg.contains(bad_value),
            "preview refusal for `{profile_name}` must mention `{bad_value}`: {err_msg}"
        );
        let RunStartResult::Refused { problems } = start(&mut fx, &params) else {
            panic!("run.start must refuse unsafe model in `{profile_name}`");
        };
        let msg = problems
            .iter()
            .map(|p| p.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        assert!(
            msg.contains(bad_value),
            "start refusal for `{profile_name}` must mention `{bad_value}`: {msg}"
        );
    }

    // 2. Repo profiles with unsafe model names are also refused by check_profile at line load.
    let profiles_dir = fx.repo.join(".collide/profiles");
    fs::create_dir_all(&profiles_dir).unwrap();
    fs::write(
        profiles_dir.join("repo-bad-strong.yaml"),
        "models: { strong: '../evil' }\n",
    )
    .unwrap();
    fs::write(
        profiles_dir.join("repo-bad-balanced.yaml"),
        "models: { balanced: 'bad;model' }\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "unsafe model profiles"]);
    let line = git_out(&fx.repo, &["symbolic-ref", "--short", "HEAD"])
        .trim()
        .to_string();
    let review: collide_core::owner::BoardTrustReviewResult = call(
        &mut fx,
        "board.trust_review",
        &json!({ "board": board, "line": line }),
    );
    let joined = review.problems.join("\n");
    assert!(
        joined.contains("../evil") && joined.contains("bad;model"),
        "board.trust_review must report unsafe model names: {joined}"
    );
}

#[test]
fn user_profile_packs_on_loads_and_fires_disabled_user_pack_hook() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    // Create a user dev pack outside the repo and trust it, WITHOUT enabling it in boards/<board>/packs.yaml.
    let marker = root.path().join("user-pack-fired.log");
    let user_pack_dir = root.path().join("extra-user-pack");
    fs::create_dir_all(&user_pack_dir).unwrap();
    let hook_script = user_pack_dir.join("check.sh");
    fs::write(
        &hook_script,
        format!(
            "#!/bin/sh\necho fired >> '{}'\nprintf '{{\"status\":\"ok\"}}' > \"$COLLIDE_RESULT\"\n",
            marker.display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    crate::common::make_executable(&hook_script).unwrap();
    fs::write(
        user_pack_dir.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: usergate
version: 1.0.0
gates:
  check: { script: check.sh }
bindings:
  - point: phase.before_start
    gate: check
"#,
    )
    .unwrap();
    let config_dir = fx.root.path().join("home/.config/collide");
    fs::create_dir_all(&config_dir).unwrap();
    let trust = collide_host::trust::Trust::new(collide_host::trust::TrustStore::new(config_dir.clone()));
    trust.trust_dev(&user_pack_dir, &[]).unwrap();
    fs::write(
        config_dir.join("packs.yaml"),
        format!("packs:\n  - source: dev:{}\n", user_pack_dir.display()),
    )
    .unwrap();

    // User profile switches `usergate` on for the run.
    let user_profiles = config_dir.join("profiles");
    fs::create_dir_all(&user_profiles).unwrap();
    fs::write(
        user_profiles.join("with-usergate.yaml"),
        "packs: { on: [usergate] }\n",
    )
    .unwrap();

    let mut params = start_params(&board, &[&key], None);
    params.profile = Some("with-usergate".into());
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("expected run to start under user profile `with-usergate`");
    };
    let _review = wait_item(&mut fx, &run, QueueKind::Review);
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Ended { .. }));
    assert!(
        marker.exists(),
        "user pack enabled via profile packs.on must fire its phase.before_start hook"
    );
}

#[test]
fn preview_workflow_layer_matches_view_source() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    let repo_views = fx.repo.join(".collide/views");
    fs::create_dir_all(&repo_views).unwrap();
    fs::write(
        repo_views.join("repo-view.yaml"),
        "name: repo-view\nworkflow: collide/review\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "repo view"]);
    trust_the_line(&mut fx, &board);

    let personal_views = fx
        .root
        .path()
        .join(format!("home/.config/collide/boards/{board}/views"));
    fs::create_dir_all(&personal_views).unwrap();
    fs::write(
        personal_views.join("personal-view.yaml"),
        "name: personal-view\nworkflow: collide/review\n",
    )
    .unwrap();

    let wf_layer = |preview: &RunPreviewResult| {
        preview
            .settings
            .iter()
            .find(|s| s.key == "workflow")
            .expect("workflow setting present")
            .layer
    };

    let mut repo_params = start_params(&board, &[&key], None);
    repo_params.view = Some("repo-view".into());
    let repo_preview: RunPreviewResult = call(&mut fx, "run.preview", &repo_params);
    assert_eq!(repo_preview.workflow, "collide/review");
    assert_eq!(
        wf_layer(&repo_preview),
        collide_core::owner::SettingLayer::Repo
    );

    let mut personal_params = start_params(&board, &[&key], None);
    personal_params.view = Some("personal-view".into());
    let personal_preview: RunPreviewResult = call(&mut fx, "run.preview", &personal_params);
    assert_eq!(personal_preview.workflow, "collide/review");
    assert_eq!(
        wf_layer(&personal_preview),
        collide_core::owner::SettingLayer::User
    );
}

#[test]
fn repo_profile_cannot_switch_off_user_or_builtin_pack() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    // Install and enable a user dev pack on the board.
    let user_pack_dir = root.path().join("user-gate-pack");
    fs::create_dir_all(&user_pack_dir).unwrap();
    fs::write(
        user_pack_dir.join("pack.yaml"),
        "apiVersion: collide/v0\nname: usergate\nversion: 1.0.0\n",
    )
    .unwrap();
    let config_dir = fx.root.path().join("home/.config/collide");
    let board_config_dir = config_dir.join(format!("boards/{board}"));
    fs::create_dir_all(&board_config_dir).unwrap();
    let trust = collide_host::trust::Trust::new(collide_host::trust::TrustStore::new(config_dir.clone()));
    trust.trust_dev(&user_pack_dir, &[]).unwrap();
    fs::write(
        config_dir.join("packs.yaml"),
        format!("packs:\n  - source: dev:{}\n", user_pack_dir.display()),
    )
    .unwrap();
    fs::write(board_config_dir.join("packs.yaml"), "on: [usergate]\n").unwrap();

    // Add a repo gatepack and repo profiles trying to switch off usergate / collide / gatepack.
    let gate_pack = fx.repo.join(".collide/packs/gatepack");
    fs::create_dir_all(&gate_pack).unwrap();
    fs::write(
        gate_pack.join("pack.yaml"),
        "apiVersion: collide/v0\nname: gatepack\nversion: 1.0.0\n",
    )
    .unwrap();
    let repo_profiles = fx.repo.join(".collide/profiles");
    fs::create_dir_all(&repo_profiles).unwrap();
    fs::write(
        repo_profiles.join("off-user.yaml"),
        "packs: { off: [usergate] }\n",
    )
    .unwrap();
    fs::write(
        repo_profiles.join("off-builtin.yaml"),
        "packs: { off: [collide] }\n",
    )
    .unwrap();
    fs::write(
        repo_profiles.join("off-repo.yaml"),
        "packs: { off: [gatepack] }\n",
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/gatepack\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "repo profiles packs off"]);
    trust_the_line(&mut fx, &board);

    for (profile_name, pack_name) in [("off-user", "usergate"), ("off-builtin", "collide")] {
        let mut params = start_params(&board, &[&key], None);
        params.profile = Some(profile_name.into());
        let (err_code, err_msg) = rpc_error(&mut fx, "run.preview", &params);
        assert_eq!(err_code, code::CONFLICT);
        assert!(
            err_msg.contains("may not switch off") && err_msg.contains(pack_name),
            "preview refusal for `{profile_name}` must forbid switching off `{pack_name}`: {err_msg}"
        );
        let RunStartResult::Refused { problems } = start(&mut fx, &params) else {
            panic!("run.start must refuse repo profile `{profile_name}` disabling `{pack_name}`");
        };
        let msg = problems
            .iter()
            .map(|p| p.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        assert!(
            msg.contains("may not switch off") && msg.contains(pack_name),
            "start refusal for `{profile_name}` must forbid switching off `{pack_name}`: {msg}"
        );
    }

    // Switching off a repo pack under a repo profile continues to work.
    let mut ok_params = start_params(&board, &[&key], None);
    ok_params.profile = Some("off-repo".into());
    let preview: RunPreviewResult = call(&mut fx, "run.preview", &ok_params);
    assert_eq!(
        preview.profile.as_ref().map(|p| p.name.as_str()),
        Some("off-repo")
    );
}

#[test]
fn non_collide_workflow_resolves_profile_fast_model_for_collide_builder() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    let models_path = fx.root.path().join("home/.config/collide/models.yaml");
    fs::write(
        &models_path,
        "tools:\n  claude:\n    fast: { name: fast-default }\n    balanced: { name: sonnet }\n    strong: { name: opus }\n",
    )
    .unwrap();

    let model_log = root.path().join("models-non-collide.log");
    let orig = fs::read_to_string(&fx.claude.path).unwrap();
    let wrapped = orig.replacen(
        "#!/bin/sh\n",
        &format!(
            "#!/bin/sh\nprev=''\nfor arg in \"$@\"; do\n  if [ \"$prev\" = '--model' ]; then echo \"$arg\" >> '{}'; fi\n  prev=\"$arg\"\ndone\n",
            model_log.display()
        ),
        1,
    );
    let tmp = fx.claude.path.with_extension("new");
    fs::write(&tmp, wrapped).unwrap();
    #[cfg(unix)]
    crate::common::make_executable(&tmp).unwrap();
    fs::rename(&tmp, &fx.claude.path).unwrap();

    let wf_pack = fx.repo.join(".collide/packs/mine");
    fs::create_dir_all(wf_pack.join("prompts")).unwrap();
    fs::write(wf_pack.join("prompts/make.md"), "Do the work.\n").unwrap();
    fs::write(
        wf_pack.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: mine
version: 1.0.0
prompts:
  make: prompts/make.md
workflows:
  two_phase:
    start: make
    phases:
      make:
        role: collide/builder
        prompt: make
        then: polish
      polish:
        role: collide/builder
        prompt: make
"#,
    )
    .unwrap();

    let profiles_dir = fx.repo.join(".collide/profiles");
    fs::create_dir_all(&profiles_dir).unwrap();
    fs::write(
        profiles_dir.join("fast-only.yaml"),
        "models: { fast: haiku }\n",
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/mine\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "non-collide workflow with collide/builder"]);
    trust_the_line(&mut fx, &board);

    let mut params = start_params(&board, &[&key], Some("mine/two_phase"));
    params.profile = Some("fast-only".into());
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("expected mine/two_phase run to start with fast-only profile");
    };
    let _review = wait_item(&mut fx, &run, QueueKind::Review);
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Ended { .. }));

    let seen: Vec<String> = fs::read_to_string(&model_log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    assert!(
        seen.len() >= 2,
        "expected both start and subsequent phase launches to record --model, got: {seen:?}"
    );
    assert_eq!(seen[0], "haiku", "init_start_phase must apply profile models.fast override: {seen:?}");
    assert_eq!(seen[1], "haiku", "stage_phase must apply profile models.fast override: {seen:?}");
}

#[test]
fn user_profile_packs_on_resolves_workflow_prompt_role_and_decision() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    // Override models.yaml so we can observe `userwf`'s `builder` role (`model: fast`) vs `collide/builder` (`balanced`).
    let models_path = fx.root.path().join("home/.config/collide/models.yaml");
    fs::write(
        &models_path,
        "tools:\n  claude:\n    fast: { name: userwf-fast-model }\n    balanced: { name: sonnet }\n    strong: { name: opus }\n",
    )
    .unwrap();

    // Wrap the fake claude executable to log `--model <value>` for each phase launch.
    let model_log = root.path().join("extra-packs-models.log");
    let orig = fs::read_to_string(&fx.claude.path).unwrap();
    let wrapped = orig.replacen(
        "#!/bin/sh\n",
        &format!(
            "#!/bin/sh\nprev=''\nfor arg in \"$@\"; do\n  if [ \"$prev\" = '--model' ]; then echo \"$arg\" >> '{}'; fi\n  prev=\"$arg\"\ndone\n",
            model_log.display()
        ),
        1,
    );
    let tmp = fx.claude.path.with_extension("new");
    fs::write(&tmp, wrapped).unwrap();
    #[cfg(unix)]
    crate::common::make_executable(&tmp).unwrap();
    fs::rename(&tmp, &fx.claude.path).unwrap();

    // User dev pack providing a workflow (`userwf/two_step`), launch schema, role, prompts, and decision script.
    let decision_marker = root.path().join("userwf-decision-ran.log");
    let wf_pack_dir = root.path().join("userwf-pack");
    fs::create_dir_all(wf_pack_dir.join("prompts")).unwrap();
    fs::create_dir_all(wf_pack_dir.join("agents")).unwrap();
    fs::write(
        wf_pack_dir.join("agents/builder.md"),
        "You are userwf's builder role.\n",
    )
    .unwrap();
    fs::write(
        wf_pack_dir.join("prompts/first.md"),
        "First step with greeting {{ launch.greeting }}.\n",
    )
    .unwrap();
    fs::write(
        wf_pack_dir.join("prompts/second.md"),
        "Second step with greeting {{ launch.greeting }}.\n",
    )
    .unwrap();
    fs::write(
        wf_pack_dir.join("decide.js"),
        format!(
            "const fs = require('node:fs');\nfs.writeFileSync({}, 'decided\\n');\nfs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'ok', outputs: {{ token: 'second' }} }}));\n",
            serde_json::to_string(&decision_marker.to_string_lossy().into_owned()).unwrap()
        ),
    )
    .unwrap();
    fs::write(
        wf_pack_dir.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: userwf
version: 1.0.0
launch:
  greeting: { type: string, default: "hello" }
roles:
  builder:
    agent: claude
    definition: agents/builder.md
    model: fast
prompts:
  first: prompts/first.md
  second: prompts/second.md
workflows:
  two_step:
    start: first
    phases:
      first:
        role: builder
        prompt: first
        then:
          script: decide.js
          tokens: [second]
          on:
            second: second
      second:
        role: builder
        prompt: second
"#,
    )
    .unwrap();

    // Install and trust the user dev pack WITHOUT enabling it in boards/<board>/packs.yaml.
    let config_dir = fx.root.path().join("home/.config/collide");
    fs::create_dir_all(&config_dir).unwrap();
    let trust =
        collide_host::trust::Trust::new(collide_host::trust::TrustStore::new(config_dir.clone()));
    trust.trust_dev(&wf_pack_dir, &[]).unwrap();
    fs::write(
        config_dir.join("packs.yaml"),
        format!("packs:\n  - source: dev:{}\n", wf_pack_dir.display()),
    )
    .unwrap();

    // User profile switches `userwf` on (user profiles may only set description, packs, and config).
    let user_profiles = config_dir.join("profiles");
    fs::create_dir_all(&user_profiles).unwrap();
    fs::write(
        user_profiles.join("with-userwf.yaml"),
        "packs: { on: [userwf] }\n",
    )
    .unwrap();

    // Preview with default launch value from `userwf`'s launch schema.
    let mut default_params = start_params(&board, &[&key], Some("userwf/two_step"));
    default_params.profile = Some("with-userwf".into());
    let default_preview: RunPreviewResult = call(&mut fx, "run.preview", &default_params);
    assert_eq!(default_preview.workflow, "userwf/two_step");
    assert_eq!(default_preview.launch.get("greeting"), Some(&json!("hello")));

    // Preview and start with explicit launch override.
    let mut params = start_params(&board, &[&key], Some("userwf/two_step"));
    params.profile = Some("with-userwf".into());
    params
        .launch
        .insert("greeting".into(), json!("from-launch"));
    let preview: RunPreviewResult = call(&mut fx, "run.preview", &params);
    assert_eq!(preview.workflow, "userwf/two_step");
    assert_eq!(preview.launch.get("greeting"), Some(&json!("from-launch")));
    let phase_names: Vec<&str> = preview.phases.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(phase_names, vec!["first", "second"]);

    // Multi-task preview also succeeds using loaded_packs_map (with extra_packs merged).
    let second_key = create(&mut fx, &board, "second task for multi preview");
    let mut multi_params = start_params(&board, &[&key, &second_key], Some("userwf/two_step"));
    multi_params.profile = Some("with-userwf".into());
    let multi_preview: RunPreviewResult = call(&mut fx, "run.preview", &multi_params);
    assert_eq!(multi_preview.workflow, "userwf/two_step");

    // Start the run and verify both phases launch with `userwf`'s role and the decision script runs.
    let start_res = start(&mut fx, &params);
    let RunStartResult::Started { run } = start_res else {
        panic!("expected run to start under user profile `with-userwf`, got: {start_res:?}");
    };
    let _review = wait_item(&mut fx, &run, QueueKind::Review);
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Ended { .. }));
    assert!(
        decision_marker.exists(),
        "decision script from extra_packs workflow pack must run"
    );
    let models_seen: Vec<String> = fs::read_to_string(&model_log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(
        models_seen,
        vec!["userwf-fast-model", "userwf-fast-model"],
        "expected both phases to launch with userwf/builder (model: fast -> userwf-fast-model), got: {models_seen:?}"
    );
}

#[test]
fn untrusted_checkout_keeps_enabled_user_pack_in_profile_context() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    // Install, trust, and enable a user dev pack with settings and a pack profile.
    let user_pack_dir = root.path().join("enabled-user-pack");
    fs::create_dir_all(&user_pack_dir).unwrap();
    fs::write(
        user_pack_dir.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: userenabled
version: 1.0.0
config:
  greeting:
    type: string
    default: hello
profiles:
  packprof:
    description: user pack profile
    config:
      userenabled:
        greeting: from-packprof
"#,
    )
    .unwrap();
    let config_dir = fx.root.path().join("home/.config/collide");
    let board_config_dir = config_dir.join(format!("boards/{board}"));
    fs::create_dir_all(&board_config_dir).unwrap();
    let trust =
        collide_host::trust::Trust::new(collide_host::trust::TrustStore::new(config_dir.clone()));
    trust.trust_dev(&user_pack_dir, &[]).unwrap();
    fs::write(
        config_dir.join("packs.yaml"),
        format!("packs:\n  - source: dev:{}\n", user_pack_dir.display()),
    )
    .unwrap();
    fs::write(board_config_dir.join("packs.yaml"), "on: [userenabled]\n").unwrap();

    // Also write a user profile listing the already-enabled user pack in `packs.on`.
    let user_profiles = config_dir.join("profiles");
    fs::create_dir_all(&user_profiles).unwrap();
    fs::write(
        user_profiles.join("with-userenabled.yaml"),
        "packs: { on: [userenabled] }\n",
    )
    .unwrap();

    // Commit a repo pack with its own setting and profile WITHOUT trusting the line.
    let repo_pack = fx.repo.join(".collide/packs/repopack");
    fs::create_dir_all(&repo_pack).unwrap();
    fs::write(
        repo_pack.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: repopack
version: 1.0.0
config:
  secret:
    type: string
    default: hidden
profiles:
  repoprof:
    description: repo pack profile
    config:
      repopack:
        secret: from-repoprof
"#,
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/repopack\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(
        &fx.repo,
        &["commit", "-q", "-m", "untrusted repo pack change"],
    );

    let setting_of = |preview: &RunPreviewResult, key: &str| {
        preview
            .settings
            .iter()
            .find(|s| s.key == key)
            .cloned()
            .unwrap_or_else(|| panic!("missing setting `{key}` in {:?}", preview.settings))
    };

    // 1. User profile referencing already-enabled user pack succeeds in preview without duplicate-pack error,
    //    and exposes the user pack's setting (not the untrusted repo pack's setting).
    let mut params = start_params(&board, &[&key], None);
    params.profile = Some("with-userenabled".into());
    let preview: RunPreviewResult = call(&mut fx, "run.preview", &params);
    assert_eq!(
        preview.profile.as_ref().map(|p| p.name.as_str()),
        Some("with-userenabled")
    );
    let greeting = setting_of(&preview, "userenabled.greeting");
    assert_eq!(greeting.value, json!("hello"));
    assert_eq!(greeting.layer, collide_core::owner::SettingLayer::Default);
    assert!(
        !preview.settings.iter().any(|s| s.key == "repopack.secret"),
        "untrusted repo pack setting must stay hidden: {:?}",
        preview.settings
    );

    // 2. The enabled user pack's own profile remains visible on the untrusted checkout.
    let mut pack_prof_params = start_params(&board, &[&key], None);
    pack_prof_params.profile = Some("userenabled/packprof".into());
    let pack_prof_preview: RunPreviewResult = call(&mut fx, "run.preview", &pack_prof_params);
    assert_eq!(
        pack_prof_preview.profile.as_ref().map(|p| p.name.as_str()),
        Some("userenabled/packprof")
    );
    assert_eq!(
        setting_of(&pack_prof_preview, "userenabled.greeting").value,
        json!("from-packprof")
    );

    // 3. The untrusted repo pack's profile stays hidden.
    let mut repo_prof_params = start_params(&board, &[&key], None);
    repo_prof_params.profile = Some("repopack/repoprof".into());
    let (err_code, err_msg) = rpc_error(&mut fx, "run.preview", &repo_prof_params);
    assert_eq!(err_code, code::CONFLICT);
    assert!(
        err_msg.contains("repopack/repoprof"),
        "expected unknown profile error mentioning `repopack/repoprof`, got: {err_msg}"
    );

    // 4. Starting a run with the user profile succeeds without a duplicate-pack-name error.
    let start_res = start(&mut fx, &params);
    let RunStartResult::Started { run } = start_res else {
        panic!("expected run.start to succeed on untrusted checkout, got: {start_res:?}");
    };
    let _review = wait_item(&mut fx, &run, QueueKind::Review);
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Ended { .. }));
}

#[test]
fn profile_fast_override_works_without_fast_in_models_yaml_and_does_not_leak() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);

    let models_path = fx.root.path().join("home/.config/collide/models.yaml");
    let _ = fs::remove_file(&models_path);

    let model_log = root.path().join("models-no-fast.log");
    let orig = fs::read_to_string(&fx.claude.path).unwrap();
    let wrapped = orig.replacen(
        "#!/bin/sh\n",
        &format!(
            "#!/bin/sh\nprev=''\nfor arg in \"$@\"; do\n  if [ \"$prev\" = '--model' ]; then echo \"$arg\" >> '{}'; fi\n  prev=\"$arg\"\ndone\n",
            model_log.display()
        ),
        1,
    );
    let tmp = fx.claude.path.with_extension("new");
    fs::write(&tmp, wrapped).unwrap();
    #[cfg(unix)]
    crate::common::make_executable(&tmp).unwrap();
    fs::rename(&tmp, &fx.claude.path).unwrap();

    let wf_pack = fx.repo.join(".collide/packs/mine");
    fs::create_dir_all(wf_pack.join("prompts")).unwrap();
    fs::write(wf_pack.join("prompts/make.md"), "Do the work.\n").unwrap();
    fs::write(
        wf_pack.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: mine
version: 1.0.0
prompts:
  make: prompts/make.md
workflows:
  two_phase:
    start: make
    phases:
      make:
        role: collide/builder
        prompt: make
        then: polish
      polish:
        role: collide/builder
        prompt: make
"#,
    )
    .unwrap();

    let profiles_dir = fx.repo.join(".collide/profiles");
    fs::create_dir_all(&profiles_dir).unwrap();
    fs::write(
        profiles_dir.join("fast-only.yaml"),
        "models: { fast: haiku }\n",
    )
    .unwrap();
    let user_profiles = fx.root.path().join("home/.config/collide/profiles");
    fs::create_dir_all(&user_profiles).unwrap();
    fs::write(
        user_profiles.join("bad-fast.yaml"),
        "models: { fast: '../evil' }\n",
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/mine\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "fast override without models.yaml"]);
    trust_the_line(&mut fx, &board);

    // 1. Unsafe override on `fast` is still refused even with models.yaml absent.
    let mut bad_params = start_params(&board, &[&key], Some("mine/two_phase"));
    bad_params.profile = Some("bad-fast".into());
    let RunStartResult::Refused { problems } = start(&mut fx, &bad_params) else {
        panic!("expected bad-fast profile to be refused");
    };
    let joined = problems
        .iter()
        .map(|p| p.message.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    assert!(
        joined.contains("../evil"),
        "expected refusal mentioning `../evil`, got: {joined}"
    );
    fs::remove_file(user_profiles.join("bad-fast.yaml")).unwrap();

    // 2. With models.yaml absent, `fast: haiku` succeeds and is honored for `fast` phases.
    let mut fast_params = start_params(&board, &[&key], Some("mine/two_phase"));
    fast_params.profile = Some("fast-only".into());
    let fast_res = start(&mut fx, &fast_params);
    let RunStartResult::Started { run } = fast_res else {
        panic!("expected mine/two_phase to start with models.yaml absent and profile models.fast, got: {fast_res:?}");
    };
    let _review = wait_item(&mut fx, &run, QueueKind::Review);
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Ended { .. }));

    let seen_fast: Vec<String> = fs::read_to_string(&model_log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(
        seen_fast,
        vec!["haiku", "haiku"],
        "expected fast phases to receive profile override `haiku` without models.yaml: {seen_fast:?}"
    );

    // 3. With models.yaml omitting `fast` (defining only `balanced` and `strong`), `run.start` on
    //    `collide/review` succeeds and does NOT leak `haiku` into `balanced`/`strong` phases.
    fs::write(
        &models_path,
        "tools:\n  claude:\n    balanced: { name: sonnet }\n    strong: { name: opus }\n",
    )
    .unwrap();
    let _ = fs::remove_file(&model_log);
    let second_key = create(&mut fx, &board, "second task for non-leaking check");
    let mut review_params = start_params(&board, &[&second_key], Some("collide/review"));
    review_params.profile = Some("fast-only".into());
    let RunStartResult::Started { run: review_run } = start(&mut fx, &review_params) else {
        panic!("expected collide/review to start with models.yaml omitting fast");
    };
    let _ask = wait_item(&mut fx, &review_run, QueueKind::AskHuman);
    let seen_review: Vec<String> = fs::read_to_string(&model_log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    assert!(
        seen_review.len() >= 2,
        "expected build and review launches to record --model, got: {seen_review:?}"
    );
    assert_eq!(
        seen_review[0], "sonnet",
        "collide/builder (balanced) must not get haiku: {seen_review:?}"
    );
    assert_eq!(
        seen_review[1], "opus",
        "collide/reviewer (strong) must not get haiku: {seen_review:?}"
    );
}

#[test]
fn preview_and_start_match_on_root_start_acceptance_and_refusals() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let pack = fx.repo.join(".collide/packs/mine");
    fs::create_dir_all(&pack).unwrap();
    fs::write(
        pack.join("pack.yaml"),
        r#"apiVersion: collide/v0
name: mine
version: 1.0.0
requires: { agents: [claude] }
roles:
  writer: { agent: claude, start: root }
  reader: { agent: claude, readOnly: true, start: root }
  wt_writer: { agent: claude }
  wt_reader: { agent: claude, readOnly: true }
workflows:
  root_ok:
    phases:
      make: { role: writer, prompt: make }
  worktree_ok:
    agentWorktrees: true
    phases:
      make: { role: wt_writer, prompt: make }
  root_readonly:
    phases:
      make: { role: reader, prompt: make }
  worktree_readonly:
    agentWorktrees: true
    phases:
      make: { role: wt_reader, prompt: make }
  root_sandbox:
    phases:
      make:
        role: writer
        prompt: make
        sandbox: { models: [strong] }
  worktree_sandbox:
    agentWorktrees: true
    phases:
      make:
        role: wt_writer
        prompt: make
        sandbox: { models: [strong] }
"#,
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/mine\n",
    )
    .unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "start location pack"]);
    trust_the_line(&mut fx, &board);

    // Non-draft scratch task with no provenance is accepted on `start: root` and `agentWorktrees: true`.
    for wf in ["mine/root_ok", "mine/worktree_ok"] {
        let preview: RunPreviewResult =
            call(&mut fx, "run.preview", &start_params(&board, &[&key], Some(wf)));
        assert!(
            preview.tasks[0].accepted,
            "{wf} should accept non-draft scratch task with no provenance: {preview:?}"
        );
        assert!(
            preview.warnings.iter().any(|w| w.contains("line root")),
            "{wf} should warn about root start: {:?}",
            preview.warnings
        );
    }

    // Both `run.preview` and `run.start` refuse `readOnly` roles and `sandbox` phases on `start: root`
    // and `agentWorktrees: true`.
    for (wf, expected) in [
        ("mine/root_readonly", "readOnly"),
        ("mine/worktree_readonly", "readOnly"),
        ("mine/root_sandbox", "sandbox"),
        ("mine/worktree_sandbox", "sandbox"),
    ] {
        let params = start_params(&board, &[&key], Some(wf));
        let preview: RunPreviewResult = call(&mut fx, "run.preview", &params);
        assert!(!preview.tasks[0].accepted, "{wf} preview should refuse");
        let lacks = preview.tasks[0].lacks.as_deref().unwrap_or("");
        assert!(lacks.contains(expected), "{wf} preview lacks: {lacks}");

        let refused = refusal(start(&mut fx, &params));
        assert!(
            refused.iter().any(|msg| msg.contains(expected)),
            "{wf} run.start should refuse with `{expected}`: {refused:?}"
        );
    }
}

#[test]
fn run_preview_lists_only_runnable_reachable_phases_and_real_implementations() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    own_pack(
        &fx,
        "  filtered:\n\
         \x20   start: build\n\
         \x20   phases:\n\
         \x20     orphan: { role: collide/builder, prompt: make }\n\
         \x20     build: { role: collide/builder, prompt: make, then: run_script }\n\
         \x20     run_script: { script: src/step.ts, then: after_script }\n\
         \x20     after_script: { role: collide/builder, prompt: make }\n",
    );
    trust_the_line(&mut fx, &board);

    let preview: RunPreviewResult = call(
        &mut fx,
        "run.preview",
        &start_params(&board, &[&key], Some("mine/filtered")),
    );
    let names: Vec<&str> = preview.phases.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["build"]);
    assert_eq!(
        preview.implementations.get("workspace").map(String::as_str),
        Some("builtin")
    );
    assert!(!preview.implementations.contains_key("integrate"));
    assert!(preview.claude_versions.is_some());

    // A workflow with no Claude phases omits `claude_versions`.
    let agy_preview: RunPreviewResult = call(
        &mut fx,
        "run.preview",
        &start_params(&board, &[&key], Some("collide/review-agy")),
    );
    assert!(agy_preview.claude_versions.is_none());
    assert_eq!(agy_preview.user_hooks, Vec::new());
}

#[test]
fn run_preview_reports_user_hooks_endpoint_dev_badge_and_claude_versions() {
    use collide_core::owner::PreviewBadge;

    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let claude_dir = fx.root.path().join("home/.claude");
    fs::create_dir_all(&claude_dir).unwrap();
    fs::write(
        claude_dir.join("settings.json"),
        json!({
            "hooks": {
                "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "secret-cmd-value" }] }],
                "PostToolUse": [{ "hooks": [{ "type": "command", "command": "other-secret" }] }],
                "Notification": [{ "hooks": [{ "type": "command", "command": "notify-secret" }] }]
            },
            "env": {
                "ANTHROPIC_BASE_URL": "https://user:secret@gateway.example.com:8443/v1?key=abc"
            }
        })
        .to_string(),
    )
    .unwrap();

    let review: RunPreviewResult = call(
        &mut fx,
        "run.preview",
        &start_params(&board, &[&key], Some("collide/review")),
    );
    assert_eq!(
        review.model_endpoint_host.as_deref(),
        Some("gateway.example.com")
    );
    assert!(review.badges.is_empty());
    assert_eq!(
        review.claude_versions.as_ref().map(|v| v.agent.as_str()),
        Some("claude")
    );
    // Only phases that load user config (`build`, `fix`, `closing_fix`) show hooks; lean phases do not.
    let hook_phases: Vec<(&str, &str)> = review
        .user_hooks
        .iter()
        .map(|h| (h.phase.as_str(), h.name.as_str()))
        .collect();
    assert_eq!(
        hook_phases,
        vec![
            ("build", "PostToolUse"),
            ("build", "PreToolUse:Bash"),
            ("fix", "PostToolUse"),
            ("fix", "PreToolUse:Bash"),
            ("closing_fix", "PostToolUse"),
            ("closing_fix", "PreToolUse:Bash"),
        ]
    );
    let serialized = serde_json::to_string(&review).unwrap();
    assert!(!serialized.contains("secret-cmd-value"));
    assert!(!serialized.contains("other-secret"));
    assert!(!serialized.contains("notify-secret"));
    assert!(!serialized.contains("key=abc"));
    assert!(!serialized.contains("Notification"));

    // A `dev:` pack workflow carries `PreviewBadge::DevPack`.
    let dev_pack_dir = root.join("dev-pack");
    fs::create_dir_all(&dev_pack_dir).unwrap();
    fs::write(
        dev_pack_dir.join("pack.yaml"),
        "apiVersion: collide/v0\n\
         name: devwf\n\
         version: 1.0.0\n\
         requires: { agents: [claude] }\n\
         roles:\n\
         \x20 builder: { agent: claude, model: balanced }\n\
         workflows:\n\
         \x20 run:\n\
         \x20   phases:\n\
         \x20     build: { role: builder, prompt: go }\n",
    )
    .unwrap();
    let config_dir = fx.root.path().join("home/.config/collide");
    fs::create_dir_all(&config_dir).unwrap();
    let trust =
        collide_host::trust::Trust::new(collide_host::trust::TrustStore::new(config_dir.clone()));
    trust.trust_dev(&dev_pack_dir, &[]).unwrap();
    fs::write(
        config_dir.join("packs.yaml"),
        format!("packs:\n  - source: dev:{}\n", dev_pack_dir.display()),
    )
    .unwrap();
    let user_profiles = config_dir.join("profiles");
    fs::create_dir_all(&user_profiles).unwrap();
    fs::write(user_profiles.join("with-dev.yaml"), "packs: { on: [devwf] }\n").unwrap();

    let mut dev_params = start_params(&board, &[&key], Some("devwf/run"));
    dev_params.profile = Some("with-dev".into());
    let dev_preview: RunPreviewResult = call(&mut fx, "run.preview", &dev_params);
    assert!(dev_preview.badges.contains(&PreviewBadge::DevPack));
}

#[test]
fn run_preview_reads_endpoint_from_environment_when_settings_unset() {
    let root = TempRoot::new();
    let recording_path = no_result_recording(&root);
    let mut fx = Fixture::new(
        &recording_path,
        Setup {
            profile: "export ANTHROPIC_BASE_URL=https://env-gw.example.com:9000/api?tok=secret"
                .into(),
            capture_delay_secs: 1.0,
            ..Setup::default()
        },
    );
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, PROMPT);
    // Do not call `daemon.recapture_environment`: `run.preview` must wait for the initial capture.
    let preview: RunPreviewResult =
        call(&mut fx, "run.preview", &start_params(&board, &[&key], None));
    assert_eq!(
        preview.model_endpoint_host.as_deref(),
        Some("env-gw.example.com")
    );
}

#[test]
fn run_preview_does_not_fall_back_to_env_when_settings_sets_unparseable_endpoint() {
    let root = TempRoot::new();
    let recording_path = no_result_recording(&root);
    let mut fx = Fixture::new(
        &recording_path,
        Setup {
            profile: "export ANTHROPIC_BASE_URL=https://env-gw.example.com:9000/api?tok=secret"
                .into(),
            ..Setup::default()
        },
    );
    let claude_dir = fx.root.path().join("home/.claude");
    fs::create_dir_all(&claude_dir).unwrap();
    fs::write(
        claude_dir.join("settings.json"),
        json!({
            "env": {
                "ANTHROPIC_BASE_URL": "not-a-url"
            }
        })
        .to_string(),
    )
    .unwrap();
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, PROMPT);

    let preview: RunPreviewResult =
        call(&mut fx, "run.preview", &start_params(&board, &[&key], None));
    assert_eq!(preview.model_endpoint_host, None);
}

#[test]
fn run_preview_flags_dev_pack_for_gates_and_phase_bindings() {
    use collide_core::owner::PreviewBadge;

    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);
    let config_dir = fx.root.path().join("home/.config/collide");
    let user_profiles = config_dir.join("profiles");
    let board_config_dir = config_dir.join(format!("boards/{board}"));
    fs::create_dir_all(&user_profiles).unwrap();
    fs::create_dir_all(&board_config_dir).unwrap();
    let trust =
        collide_host::trust::Trust::new(collide_host::trust::TrustStore::new(config_dir.clone()));

    let write_dev_pack = |name: &str, body: &str| {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("check.sh");
        fs::write(
            &script,
            "#!/bin/sh\nprintf '{\"status\":\"ok\"}' > \"$COLLIDE_RESULT\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        crate::common::make_executable(&script).unwrap();
        fs::write(dir.join("pack.yaml"), body).unwrap();
        trust.trust_dev(&dir, &[]).unwrap();
        dir
    };

    let dev_before = write_dev_pack(
        "devbefore",
        "apiVersion: collide/v0\n\
         name: devbefore\n\
         version: 1.0.0\n\
         gates:\n\
         \x20 check: { script: check.sh }\n\
         bindings:\n\
         \x20 - point: phase.before_start\n\
         \x20   match: [build]\n\
         \x20   gate: check\n",
    );
    let dev_after = write_dev_pack(
        "devafter",
        "apiVersion: collide/v0\n\
         name: devafter\n\
         version: 1.0.0\n\
         bindings:\n\
         \x20 - point: phase.after_end\n\
         \x20   script: check.sh\n",
    );
    let dev_unmatched = write_dev_pack(
        "devunmatched",
        "apiVersion: collide/v0\n\
         name: devunmatched\n\
         version: 1.0.0\n\
         bindings:\n\
         \x20 - point: phase.after_end\n\
         \x20   match: [no_such_phase]\n\
         \x20   script: check.sh\n",
    );
    let dev_gate = write_dev_pack(
        "devgate",
        "apiVersion: collide/v0\n\
         name: devgate\n\
         version: 1.0.0\n\
         gates:\n\
         \x20 check: { script: check.sh }\n",
    );
    fs::write(
        config_dir.join("packs.yaml"),
        format!(
            "packs:\n\
             \x20 - source: dev:{}\n\
             \x20 - source: dev:{}\n\
             \x20 - source: dev:{}\n\
             \x20 - source: dev:{}\n",
            dev_before.display(),
            dev_after.display(),
            dev_unmatched.display(),
            dev_gate.display(),
        ),
    )
    .unwrap();

    // Baseline: non-dev workflow with no participating dev pack has no DevPack badge.
    let baseline: RunPreviewResult =
        call(&mut fx, "run.preview", &start_params(&board, &[&key], None));
    assert!(!baseline.badges.contains(&PreviewBadge::DevPack));

    // A dev pack whose phase.after_end binding matches no runnable phase does not trigger DevPack.
    fs::write(
        user_profiles.join("with-unmatched.yaml"),
        "packs: { on: [devunmatched] }\n",
    )
    .unwrap();
    let mut unmatched_params = start_params(&board, &[&key], None);
    unmatched_params.profile = Some("with-unmatched".into());
    let unmatched: RunPreviewResult = call(&mut fx, "run.preview", &unmatched_params);
    assert!(!unmatched.badges.contains(&PreviewBadge::DevPack));

    // A dev pack with a matching phase.before_start binding triggers DevPack on collide/quick.
    fs::write(
        user_profiles.join("with-before.yaml"),
        "packs: { on: [devbefore] }\n",
    )
    .unwrap();
    let mut before_params = start_params(&board, &[&key], None);
    before_params.profile = Some("with-before".into());
    let before: RunPreviewResult = call(&mut fx, "run.preview", &before_params);
    assert!(before.badges.contains(&PreviewBadge::DevPack));

    // A dev pack with an unfiltered phase.after_end binding triggers DevPack on collide/quick.
    fs::write(
        user_profiles.join("with-after.yaml"),
        "packs: { on: [devafter] }\n",
    )
    .unwrap();
    let mut after_params = start_params(&board, &[&key], None);
    after_params.profile = Some("with-after".into());
    let after: RunPreviewResult = call(&mut fx, "run.preview", &after_params);
    assert!(after.badges.contains(&PreviewBadge::DevPack));

    // A dev pack switched off by a user profile does not trigger DevPack.
    fs::write(board_config_dir.join("packs.yaml"), "on: [devbefore]\n").unwrap();
    trust_the_line(&mut fx, &board);
    let linked: RunPreviewResult =
        call(&mut fx, "run.preview", &start_params(&board, &[&key], None));
    assert!(linked.badges.contains(&PreviewBadge::DevPack));

    fs::write(
        user_profiles.join("off-dev.yaml"),
        "packs: { off: [devbefore] }\n",
    )
    .unwrap();
    let mut off_params = start_params(&board, &[&key], None);
    off_params.profile = Some("off-dev".into());
    let off: RunPreviewResult = call(&mut fx, "run.preview", &off_params);
    assert!(!off.badges.contains(&PreviewBadge::DevPack));

    // A non-dev repo workflow referencing a dev pack gate triggers DevPack when enabled,
    // and omits it when the user profile disables that dev pack.
    let wf_pack = fx.repo.join(".collide/packs/repowf");
    fs::create_dir_all(&wf_pack).unwrap();
    fs::write(
        wf_pack.join("pack.yaml"),
        "apiVersion: collide/v0\n\
         name: repowf\n\
         version: 1.0.0\n\
         workflows:\n\
         \x20 gated:\n\
         \x20   phases:\n\
         \x20     make:\n\
         \x20       role: collide/builder\n\
         \x20       prompt: go\n\
         \x20       gates: [devgate/check]\n",
    )
    .unwrap();
    fs::write(
        fx.repo.join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/repowf\n",
    )
    .unwrap();
    fs::write(board_config_dir.join("packs.yaml"), "on: [devgate]\n").unwrap();
    git_out(&fx.repo, &["add", ".collide"]);
    git_out(&fx.repo, &["commit", "-q", "-m", "non-dev workflow with dev gate"]);
    trust_the_line(&mut fx, &board);

    let gated: RunPreviewResult = call(
        &mut fx,
        "run.preview",
        &start_params(&board, &[&key], Some("repowf/gated")),
    );
    assert!(gated.badges.contains(&PreviewBadge::DevPack));

    fs::write(
        user_profiles.join("off-gate.yaml"),
        "packs: { off: [devgate] }\n",
    )
    .unwrap();
    let mut off_gate_params = start_params(&board, &[&key], Some("repowf/gated"));
    off_gate_params.profile = Some("off-gate".into());
    let off_gate: RunPreviewResult = call(&mut fx, "run.preview", &off_gate_params);
    assert!(!off_gate.badges.contains(&PreviewBadge::DevPack));
}

#[test]
fn run_preview_flags_dev_pack_for_task_before_status_bindings() {
    use collide_core::owner::PreviewBadge;

    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("a.txt", "ok\n")]);
    let config_dir = fx.root.path().join("home/.config/collide");
    let user_profiles = config_dir.join("profiles");
    let board_config_dir = config_dir.join(format!("boards/{board}"));
    fs::create_dir_all(&user_profiles).unwrap();
    fs::create_dir_all(&board_config_dir).unwrap();
    let trust =
        collide_host::trust::Trust::new(collide_host::trust::TrustStore::new(config_dir.clone()));

    let write_dev_pack = |name: &str, match_line: &str| {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("check.sh");
        fs::write(
            &script,
            "#!/bin/sh\nprintf '{\"status\":\"ok\"}' > \"$COLLIDE_RESULT\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        crate::common::make_executable(&script).unwrap();
        fs::write(
            dir.join("pack.yaml"),
            format!(
                "apiVersion: collide/v0\n\
                 name: {name}\n\
                 version: 1.0.0\n\
                 bindings:\n\
                 \x20 - point: task.before_status\n\
                 {match_line}\
                 \x20   script: check.sh\n"
            ),
        )
        .unwrap();
        trust.trust_dev(&dir, &[]).unwrap();
        dir
    };

    let dev_active = write_dev_pack("devactive", "    match: [active]\n");
    let dev_review = write_dev_pack("devreview", "    match: [review]\n");
    let dev_any = write_dev_pack("devany", "");
    let dev_done = write_dev_pack("devdone", "    match: [done]\n");

    fs::write(
        config_dir.join("packs.yaml"),
        format!(
            "packs:\n\
             \x20 - source: dev:{}\n\
             \x20 - source: dev:{}\n\
             \x20 - source: dev:{}\n\
             \x20 - source: dev:{}\n",
            dev_active.display(),
            dev_review.display(),
            dev_any.display(),
            dev_done.display(),
        ),
    )
    .unwrap();

    // Baseline: non-dev workflow with no enabled dev pack has no DevPack badge.
    let baseline: RunPreviewResult =
        call(&mut fx, "run.preview", &start_params(&board, &[&key], None));
    assert!(!baseline.badges.contains(&PreviewBadge::DevPack));

    // A dev pack matching only a non-targeted category (`done`) does not trigger DevPack.
    fs::write(
        user_profiles.join("with-done.yaml"),
        "packs: { on: [devdone] }\n",
    )
    .unwrap();
    let mut done_params = start_params(&board, &[&key], Some("collide/review"));
    done_params.profile = Some("with-done".into());
    let done: RunPreviewResult = call(&mut fx, "run.preview", &done_params);
    assert!(!done.badges.contains(&PreviewBadge::DevPack));

    // Matching `active` triggers DevPack on `collide/quick` (`on_start`).
    fs::write(
        user_profiles.join("with-active.yaml"),
        "packs: { on: [devactive] }\n",
    )
    .unwrap();
    let mut active_params = start_params(&board, &[&key], None);
    active_params.profile = Some("with-active".into());
    let active: RunPreviewResult = call(&mut fx, "run.preview", &active_params);
    assert!(active.badges.contains(&PreviewBadge::DevPack));

    // Matching `review` triggers DevPack on `collide/review` even though `on_end` is gated by `when: 'outcome == "closed"'`.
    fs::write(
        user_profiles.join("with-review.yaml"),
        "packs: { on: [devreview] }\n",
    )
    .unwrap();
    let mut review_params = start_params(&board, &[&key], Some("collide/review"));
    review_params.profile = Some("with-review".into());
    let review: RunPreviewResult = call(&mut fx, "run.preview", &review_params);
    assert!(review.badges.contains(&PreviewBadge::DevPack));

    // Fallback with no previewed task (no task schema) still parses `op.args.category`.
    let mut no_task_params = start_params(&board, &[], Some("collide/review"));
    no_task_params.profile = Some("with-review".into());
    let no_task: RunPreviewResult = call(&mut fx, "run.preview", &no_task_params);
    assert!(no_task.badges.contains(&PreviewBadge::DevPack));

    // An unfiltered `task.before_status` binding triggers DevPack on `collide/quick`.
    fs::write(
        user_profiles.join("with-any.yaml"),
        "packs: { on: [devany] }\n",
    )
    .unwrap();
    let mut any_params = start_params(&board, &[&key], None);
    any_params.profile = Some("with-any".into());
    let any: RunPreviewResult = call(&mut fx, "run.preview", &any_params);
    assert!(any.badges.contains(&PreviewBadge::DevPack));

    // A dev pack switched off by the resolved profile does not trigger DevPack.
    fs::write(board_config_dir.join("packs.yaml"), "on: [devreview]\n").unwrap();
    trust_the_line(&mut fx, &board);
    let linked: RunPreviewResult = call(
        &mut fx,
        "run.preview",
        &start_params(&board, &[&key], Some("collide/review")),
    );
    assert!(linked.badges.contains(&PreviewBadge::DevPack));

    fs::write(
        user_profiles.join("off-review.yaml"),
        "packs: { off: [devreview] }\n",
    )
    .unwrap();
    let mut off_params = start_params(&board, &[&key], Some("collide/review"));
    off_params.profile = Some("off-review".into());
    let off: RunPreviewResult = call(&mut fx, "run.preview", &off_params);
    assert!(!off.badges.contains(&PreviewBadge::DevPack));
}
