//! Stage 5 through the daemon, on fakes (ts-0176-ds; 0.10, GitHub): the real daemon, the real built-in
//! `collide/github` pack and the `collide/plan` pack on one temp board, with a fake `gh` first on the login shell's
//! `PATH` and a fake API on this machine's loopback. The scenarios that need both packs, a restart, or the
//! `collide` binary end to end are here; the ones an earlier item's test already shows exactly are cited in that
//! item's `### Built` and not repeated.
//!
//! Every path is below the test's own root under `/tmp`, which is also the home. A command run as the `collide` binary
//! has a cleared environment, that root as `HOME` and `COLLIDE_DAEMON_ROOT`, and a `PATH` with no `gh` on it. Nothing
//! here touches the user's home, keychain or a real daemon, runs a real `gh` or reaches GitHub.

mod common;

use collide_core::adapter::EnvStrip;
use collide_core::owner::{
    BoardChecksParams, BoardChecksResult, BoardOpenParams, BoardOpenResult, CheckId, QueueAnswer,
    QueueAnswerParams, QueueAnswerResult, QueueItem, QueueKind, QueueListResult, RpcError,
    StaleSource, TaskApplyParams, TaskApplyResult, TaskListResult,
};
use collide_core::provider::{ApplyParams, ApplyResult, StaleCause, Task};
use collide_host::base_env::{BaseEnvironment, CAPTURE_CAP_BYTES, CaptureOptions};
use collide_host::clock::SystemClocks;
use collide_host::config_set_cli::run_set_with;
use collide_host::daemon::DaemonOptions;
use collide_host::first_run::GhAuthStatus;
use common::config_fixture::CapturedLog;
use common::detached::Detached;
use common::fake_gh::{self, FAKE_TOKEN, Gh};
use common::fake_github::{FakeApi, issue};
use common::plan_rig::{DEADLINE, EPIC, Rig, keys, list_until, rig_with, rpc, task, trust};
use common::{clean_shell_with_path, wait_until, write_executable};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::Arc;
use std::time::Duration;

const ORIGIN: &str = "https://github.com/acme/edge.git";
const BOARD_YAML: &str = "sources:\n  github:\n    repos: [acme/edge, acme/mobile]\n";
const ONE: &str = "github:acme/edge#1";
const PULL: &str = "github:acme/edge#3";
const PLAN: &str = "plan:ts-0001-aa";
/// Neither comes within a test: a change the daemon records is the test's own.
const QUIET: &str = "pollSeconds: 600\n    reconcileSeconds: 3600\n";

/// What the fake `gh` does, as the options of a daemon whose login shell prints a `PATH` with it first.
fn with_gh(mode: Gh) -> impl FnOnce(&mut DaemonOptions) + 'static {
    move |options| {
        let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
        let dir = fake_gh::install(&root, mode);
        options.shell = clean_shell_with_path(&root, &dir);
    }
}

/// `acme/edge` has #1 (an OWNER's), #2 (NONE) and the pull request #3 (NONE); `acme/mobile` has #1 (a MEMBER's).
fn serve(api: &FakeApi) {
    let mut state = api.state();
    state.repos.insert(
        "acme/edge".to_string(),
        vec![
            issue("acme/edge", 1, None, "OWNER", false),
            issue("acme/edge", 2, None, "NONE", false),
            issue("acme/edge", 3, None, "NONE", true),
        ],
    );
    state.repos.insert(
        "acme/mobile".to_string(),
        vec![issue("acme/mobile", 1, None, "MEMBER", false)],
    );
}

/// The user's settings that point the pack at the fake API, with `timing` after them.
fn settings(api: &FakeApi, timing: &str) -> String {
    format!(
        "config:\n  collide/github:\n    apiUrl: {}\n    {timing}",
        api.url()
    )
}

/// Writes the plan item, the `board.yaml`, two views and the `origin` remote; commits them; opens the board and
/// trusts its line.
fn open_board(rig: &Rig) -> String {
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(
        ".collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-work.md",
        &task("ts-0001-aa"),
    );
    rig.write(".collide/board.yaml", BOARD_YAML);
    rig.write(
        ".collide/views/everything.yaml",
        "name: everything\nwhere: 'source == \"plan\" || source == \"github\"'\n",
    );
    rig.write(
        ".collide/views/reliable.yaml",
        "name: reliable\nwhere: 'source == \"plan\" || trust == \"trusted\"'\n",
    );
    rig.repo.git(&["remote", "add", "origin", ORIGIN]);
    rig.commit();
    let board = rig.board();
    trust(rig, &board);
    board
}

/// A trusted board over the fake API, with the four issues and the plan item listed.
fn stage(api: &FakeApi, timing: &str, mode: Gh) -> (Rig, String) {
    serve(api);
    let rig = rig_with("daemon-github-stage5", with_gh(mode));
    rig.write_user("config.yaml", &settings(api, timing));
    let board = open_board(&rig);
    list_until(&rig, &board, "the github issues are listed", |list| {
        github_keys(list).len() == 4
    });
    (rig, board)
}

fn github_keys(list: &TaskListResult) -> Vec<String> {
    keys(list)
        .into_iter()
        .filter(|key| key.starts_with("github:"))
        .collect()
}

fn github_stale(list: &TaskListResult) -> Option<&StaleSource> {
    list.stale_sources
        .iter()
        .find(|stale| stale.source == "github")
}

fn by_key<'a>(list: &'a TaskListResult, key: &str) -> &'a Task {
    list.tasks
        .iter()
        .find(|task| task.key == key)
        .unwrap_or_else(|| panic!("{key} is not listed: {:?}", keys(list)))
}

fn tasks_of(rig: &Rig, board: &str) -> TaskListResult {
    rpc(rig, "task.list", &json!({ "board": board })).unwrap()
}

/// The github source's Queue items: what `queue.list` says about it.
fn checks(rig: &Rig, board: &str) -> Vec<QueueItem> {
    let result: QueueListResult = rpc(
        rig,
        "queue.list",
        &json!({ "board": board, "kinds": ["source_check"] }),
    )
    .unwrap();
    result
        .items
        .into_iter()
        .filter(|item| {
            item.kind == QueueKind::SourceCheck && item.source.as_deref() == Some("github")
        })
        .collect()
}

/// `collide <args>` from the checkout, as a person's process: an empty environment, the rig's root as home and daemon
/// root, a `PATH` of the system's folders only, and `env` besides. The test is not among its parents.
fn collide(rig: &Rig, args: &[&str], env: &[(&str, &str)]) -> Output {
    let root = rig.home();
    Detached::start(
        rig.repo.root(),
        Command::new(env!("CARGO_BIN_EXE_collide"))
            .args(args)
            .current_dir(rig.repo.work())
            .env_clear()
            .env("PATH", common::SYSTEM_PATH)
            .env("HOME", root)
            .env("COLLIDE_DAEMON_ROOT", root)
            .envs(env.iter().copied()),
    )
    .wait()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn field(api: &FakeApi, repo: &str, number: u64, name: &str) -> Value {
    let state = api.state();
    state.repos[repo]
        .iter()
        .find(|issue| issue["number"] == number)
        .unwrap()[name]
        .clone()
}

/// How many times the fake API was asked for the repository `acme/edge` itself, as each start of the pack does.
fn repository_reads(api: &FakeApi) -> usize {
    api.state()
        .requests
        .iter()
        .filter(|request| request.method == "GET" && request.path == "/repos/acme/edge")
        .count()
}

fn apply_params(
    board: &str,
    key: &str,
    op: &str,
    args: &[(&str, Value)],
    version: Option<&str>,
) -> TaskApplyParams {
    TaskApplyParams {
        board: board.to_string(),
        source: None,
        apply: ApplyParams {
            actor: None,
            op: op.to_string(),
            id: Some(key.to_string()),
            args: args
                .iter()
                .map(|(name, value)| (name.to_string(), value.clone()))
                .collect::<BTreeMap<_, _>>(),
            version: version.map(str::to_string),
            checkout: None,
        },
        commit: false,
    }
}

// ---- a view over both sources ----

#[test]
fn a_view_over_plan_and_github_lists_both_with_trust_from_the_association_in_json_and_text() {
    let api = FakeApi::start();
    let (rig, _board) = stage(&api, QUIET, Gh::SignedIn);

    let json_out = collide(&rig, &["tasks", "--view", "everything", "--json"], &[]);
    let text_out = collide(&rig, &["tasks", "--view", "everything"], &[]);
    let reliable = collide(&rig, &["tasks", "--view", "reliable", "--json"], &[]);

    assert_eq!(
        json_out.status.code(),
        Some(0),
        "{}",
        text(&json_out.stderr)
    );
    let listed: TaskListResult = serde_json::from_slice(&json_out.stdout).unwrap();
    assert_eq!(
        keys(&listed),
        [
            "github:acme/edge#1",
            "github:acme/edge#2",
            PULL,
            "github:acme/mobile#1",
            "plan:ep-001-aa",
            PLAN
        ]
    );
    for (key, association) in [
        (ONE, "OWNER"),
        ("github:acme/edge#2", "NONE"),
        (PULL, "NONE"),
        ("github:acme/mobile#1", "MEMBER"),
    ] {
        let provenance = by_key(&listed, key).provenance.clone().unwrap();
        assert_eq!(
            provenance.association.as_deref(),
            Some(association),
            "{key}"
        );
    }
    assert_eq!(
        text_out.status.code(),
        Some(0),
        "{}",
        text(&text_out.stderr)
    );
    let mut seen: Vec<String> = text(&text_out.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_string)
        .collect();
    seen.sort();
    assert_eq!(seen, keys(&listed), "{}", text(&text_out.stdout));
    // The second view reads trust: the plan item and the issues of an owner and a member, and not the NONE ones.
    assert_eq!(
        reliable.status.code(),
        Some(0),
        "{}",
        text(&reliable.stderr)
    );
    let reliable: TaskListResult = serde_json::from_slice(&reliable.stdout).unwrap();
    assert_eq!(
        keys(&reliable),
        [ONE, "github:acme/mobile#1", "plan:ep-001-aa", PLAN]
    );
}

#[test]
fn a_pull_request_is_listed_read_only_and_an_issue_of_another_repo_is_listed_and_not_launchable_with_its_reason()
 {
    let api = FakeApi::start();
    let (rig, board) = stage(&api, QUIET, Gh::SignedIn);

    let list = tasks_of(&rig, &board);

    let pull = by_key(&list, PULL);
    assert_eq!(pull.kind.as_deref(), Some("pull-request"));
    assert_eq!(pull.fields["launchable"], json!(false));
    assert_eq!(
        pull.fields["launch_reason"],
        json!("A pull request is read-only here")
    );
    let other = by_key(&list, "github:acme/mobile#1");
    assert_eq!(other.fields["launchable"], json!(false));
    assert_eq!(
        other.fields["launch_reason"],
        json!("No board here for acme/mobile: launch from a board in that repository")
    );
    assert_eq!(by_key(&list, ONE).fields["launchable"], json!(true));
}

#[test]
fn a_write_on_a_pull_request_through_the_binary_is_refused_and_nothing_is_sent() {
    let api = FakeApi::start();
    let (rig, _board) = stage(&api, QUIET, Gh::SignedIn);

    let out = collide(&rig, &["task", PULL, "setStatus", "done"], &[]);

    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let err = text(&out.stderr);
    assert!(err.contains("A pull request is read-only here"), "{err}");
    assert_eq!(api.state().writes(), Vec::<String>::new());
}

// ---- a write through the binary ----

#[test]
fn set_status_done_through_the_binary_closes_the_issue_and_an_old_version_is_a_conflict() {
    let api = FakeApi::start();
    let (rig, board) = stage(&api, QUIET, Gh::SignedIn);
    let old = by_key(&tasks_of(&rig, &board), ONE).version.clone();

    let out = collide(&rig, &["task", ONE, "setStatus", "done"], &[]);

    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert_eq!(field(&api, "acme/edge", 1, "state"), "closed");
    assert_eq!(field(&api, "acme/edge", 1, "state_reason"), "completed");
    assert_eq!(api.state().writes(), ["PATCH /repos/acme/edge/issues/1"]);

    // The same write on the version the first one read is behind GitHub now: a conflict, and no second write.
    let result: Result<TaskApplyResult, RpcError> = rpc(
        &rig,
        "task.apply",
        &apply_params(
            &board,
            ONE,
            "setStatus",
            &[("status", json!("not_planned"))],
            Some(&old),
        ),
    );
    let result = result.expect("a conflict is an answer, not an error");
    assert!(
        matches!(result.result, Some(ApplyResult::Conflict { .. })),
        "{result:?}"
    );
    assert_eq!(api.state().writes(), ["PATCH /repos/acme/edge/issues/1"]);
    assert_eq!(field(&api, "acme/edge", 1, "state_reason"), "completed");
}

// ---- the reconcile at start ----

#[test]
fn an_issue_deleted_while_the_daemon_was_stopped_is_gone_after_the_next_start() {
    let api = FakeApi::start();
    let (rig, board) = stage(&api, QUIET, Gh::SignedIn);
    // No poll and no reconcile comes within the test (QUIET): only the listing a start makes can find it.
    let before = github_keys(&tasks_of(&rig, &board));
    assert!(
        before.contains(&"github:acme/edge#2".to_string()),
        "{before:?}"
    );
    api.state()
        .repos
        .get_mut("acme/edge")
        .unwrap()
        .retain(|issue| issue["number"] != 2);
    let rig = rig.restart(with_gh(Gh::SignedIn));

    let list = list_until(&rig, &board, "the deleted issue is gone", |list| {
        !github_keys(list).contains(&"github:acme/edge#2".to_string())
    });
    let after = github_keys(&list);
    let expected: Vec<String> = before
        .into_iter()
        .filter(|key| key != "github:acme/edge#2")
        .collect();
    assert_eq!(after, expected);
}

// ---- gh failing at start ----

#[test]
fn gh_failing_at_start_keeps_every_cached_issue_raises_one_item_and_a_retry_after_the_fix_clears_it()
 {
    let api = FakeApi::start();
    let (rig, board) = stage(&api, QUIET, Gh::SignedIn);
    let before = github_keys(&tasks_of(&rig, &board));
    assert_eq!(before.len(), 4);

    // The token has expired by the next start.
    let rig = rig.restart(with_gh(Gh::SignedOut));

    let list = list_until(&rig, &board, "the github source is stale", |list| {
        github_stale(list).is_some_and(|stale| stale.cause.is_some())
    });
    let stale = github_stale(&list).unwrap();
    assert_eq!(stale.cause, Some(StaleCause::Auth), "{}", stale.reason);
    assert!(
        !stale.quiet,
        "a board that names its repos is asked for a sign-in"
    );
    assert_eq!(
        github_keys(&list),
        before,
        "a source that cannot be checked removes nothing"
    );
    assert!(list.tasks.iter().any(|task| task.key == PLAN));
    wait_until("one Queue item for github", DEADLINE, || {
        checks(&rig, &board).len() == 1
    });
    let id = checks(&rig, &board)[0].id.clone();

    fake_gh::install(rig.home(), Gh::SignedIn);
    let answered: QueueAnswerResult = rpc(
        &rig,
        "queue.answer",
        &QueueAnswerParams {
            item: id,
            answer: QueueAnswer::Retry {},
        },
    )
    .unwrap();

    assert_eq!(answered, QueueAnswerResult::Done {});
    let list = list_until(&rig, &board, "the github source is fresh", |list| {
        github_stale(list).is_none()
    });
    assert_eq!(github_keys(&list), before);
    assert!(checks(&rig, &board).is_empty());
}

// ---- a scope failure ----

#[test]
fn a_token_without_the_repo_scope_marks_the_source_stale_and_names_the_fix() {
    let api = FakeApi::start();
    serve(&api);
    api.state().scope_missing = true;
    let rig = rig_with("daemon-github-stage5", with_gh(Gh::SignedIn));
    rig.write_user("config.yaml", &settings(&api, QUIET));
    let board = open_board(&rig);

    let list = list_until(&rig, &board, "the github source is stale", |list| {
        github_stale(list).is_some_and(|stale| stale.cause.is_some())
    });

    let stale = github_stale(&list).unwrap();
    assert!(
        stale.reason.contains("gh auth refresh -s repo"),
        "{}",
        stale.reason
    );
    assert!(stale.reason.contains("`repo` scope"), "{}", stale.reason);
    assert_eq!(stale.cause, Some(StaleCause::Auth));
    assert!(
        api.state()
            .requests
            .iter()
            .all(|request| !request.path.contains("/issues")),
        "nothing under the repository is asked for"
    );
    assert!(
        github_keys(&list).is_empty(),
        "no issue is read with a token that cannot read them"
    );
    assert!(!stale.reason.contains(FAKE_TOKEN));
}

// ---- the board with no .collide ----

/// A clone whose `origin` is on GitHub, with no `.collide/` folder, and `mode` as the fake `gh`.
fn clone_with_origin(api: &FakeApi, mode: Gh) -> (Rig, String) {
    let rig = rig_with("daemon-github-stage5", move |options| {
        with_gh(mode)(options);
        options.gh_login = Arc::new(GhAuthStatus);
    });
    rig.write_user("config.yaml", &settings(api, QUIET));
    rig.repo.git(&["remote", "add", "origin", ORIGIN]);
    let board = rig.board();
    (rig, board)
}

#[test]
fn a_clone_with_a_github_origin_and_no_collide_folder_opens_with_the_origins_issues_when_gh_is_signed_in()
 {
    let api = FakeApi::start();
    api.state().repos.insert(
        "acme/edge".to_string(),
        (1..=2)
            .map(|n| issue("acme/edge", n, None, "OWNER", false))
            .collect(),
    );
    let (rig, board) = clone_with_origin(&api, Gh::SignedIn);

    let list = list_until(&rig, &board, "the origin's issues are listed", |list| {
        github_keys(list).len() == 2
    });

    assert_eq!(github_keys(&list), [ONE, "github:acme/edge#2"]);
    assert!(github_stale(&list).is_none());
    assert!(checks(&rig, &board).is_empty());
}

#[test]
fn a_clone_with_a_github_origin_and_no_collide_folder_opens_with_a_quiet_hint_when_gh_is_signed_out()
 {
    let api = FakeApi::start();
    let (rig, board) = clone_with_origin(&api, Gh::SignedOut);

    let list = list_until(&rig, &board, "the github source is stale", |list| {
        github_stale(list).is_some_and(|stale| stale.cause.is_some())
    });

    let stale = github_stale(&list).unwrap();
    assert_eq!(stale.cause, Some(StaleCause::Auth), "{}", stale.reason);
    assert!(stale.quiet);
    assert!(github_keys(&list).is_empty());
    // The first-run check fails with its fix; and the Queue lists nothing for the source, however long it is looked at.
    let opened: BoardOpenResult = rpc(
        &rig,
        "board.open",
        &BoardOpenParams {
            root: collide_host::os::fs::canonicalize(rig.repo.work())
                .unwrap()
                .to_str()
                .unwrap()
                .to_string(),
            init_git: false,
        },
    )
    .unwrap();
    let check = opened
        .checks
        .iter()
        .find(|check| check.id == CheckId::GhLoggedIn)
        .expect("a folder with a GitHub origin has the check");
    assert!(!check.ok && !check.required, "{check:?}");
    assert!(
        check.message.contains("`gh auth login`"),
        "{}",
        check.message
    );
    assert_eq!(check.copy.as_deref(), Some("gh auth login"));
    wait_until("the Queue has nothing for github", DEADLINE, || {
        checks(&rig, &board).is_empty()
    });
    let _: BoardChecksResult = rpc(
        &rig,
        "board.checks",
        &BoardChecksParams {
            root: collide_host::os::fs::canonicalize(rig.repo.work())
                .unwrap()
                .to_str()
                .unwrap()
                .to_string(),
        },
    )
    .unwrap();
    assert!(checks(&rig, &board).is_empty());
}

// ---- the hostile issue body ----

/// Raw HTML, a script, a `javascript:` link, a `file:` link and an image that would fetch a remote URL.
const HOSTILE: &str = "<script>alert(1)</script>\n<b onclick=\"steal()\">raw</b>\n\
    [click](javascript:alert(1))\n[local](file:///etc/passwd)\n![pixel](https://tracker.example/pixel.png)\n\
    <img src=\"https://tracker.example/x.png\">\n";

#[test]
fn a_hostile_issue_body_reaches_the_cli_and_the_daemon_unchanged_and_is_never_marked_safe() {
    let api = FakeApi::start();
    serve(&api);
    api.state()
        .repos
        .get_mut("acme/edge")
        .unwrap()
        .iter_mut()
        .find(|issue| issue["number"] == 1)
        .unwrap()["body"] = json!(HOSTILE);
    let rig = rig_with("daemon-github-stage5", with_gh(Gh::SignedIn));
    rig.write_user("config.yaml", &settings(&api, QUIET));
    let board = open_board(&rig);
    list_until(&rig, &board, "the github issues are listed", |list| {
        github_keys(list).len() == 4
    });

    let out = collide(&rig, &["task", ONE, "--json"], &[]);

    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let document: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(document["task"]["body"], json!(HOSTILE));
    // Nothing in the answer says the text is HTML, or has been cleaned, or may be shown as markup.
    let mut names = Vec::new();
    collect_names(&document, &mut names);
    for name in names {
        let lower = name.to_lowercase();
        assert!(
            !lower.contains("safe")
                && !lower.contains("sanitiz")
                && lower != "html"
                && !lower.contains("markup"),
            "{name} says how the body may be shown"
        );
    }
}

/// Every object key of `value`, at any depth.
fn collect_names(value: &Value, names: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (name, inner) in map {
                names.push(name.clone());
                collect_names(inner, names);
            }
        }
        Value::Array(items) => items.iter().for_each(|inner| collect_names(inner, names)),
        _ => {}
    }
}

// ---- the per-user account ----

#[test]
fn config_set_account_reaches_gh_as_user_and_the_provider_restarts_once() {
    let api = FakeApi::start();
    let (rig, board) = stage(&api, QUIET, Gh::SignedIn);
    let before = repository_reads(&api);
    assert!(
        before >= 1,
        "the provider checked the repository when it started"
    );

    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_set_with(
        rig.daemon.paths(),
        &["collide/github.account".to_string(), "octo".to_string()],
        rig.repo.work(),
        &mut Cursor::new(Vec::new()),
        &mut out,
        &mut err,
    );

    assert_eq!(code, 0, "{}{}", text(&out), text(&err));
    wait_until("the provider asks gh for octo's token", DEADLINE, || {
        fake_gh::calls(rig.home())
            .lines()
            .any(|call| call.contains("--user octo"))
    });
    wait_until("the provider started again", DEADLINE, || {
        repository_reads(&api) > before
    });
    list_until(&rig, &board, "the issues are listed again", |list| {
        github_keys(list).len() == 4 && github_stale(list).is_none()
    });
    assert_eq!(repository_reads(&api), before + 1, "one restart, not more");
}

// ---- containment ----

#[test]
fn a_runs_environment_holds_no_github_token_and_the_gh_token_is_in_no_event_log_or_listing() {
    let api = FakeApi::start();
    serve(&api);
    let log = CapturedLog::default();
    let kept = log.clone();
    let rig = rig_with("daemon-github-stage5", move |options| {
        let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
        let dir = fake_gh::install(&root, Gh::SignedIn);
        let path = format!(
            "{}:{}",
            dir.display(),
            std::env::var("PATH").expect("the tests run with a PATH")
        );
        let shell = root.join("token-shell");
        write_executable(
            &shell,
            &format!(
                "#!/bin/sh\nexec /usr/bin/env -i HOME='{0}' COLLIDE_DAEMON_ROOT='{0}' PATH='{path}' \
                 GITHUB_TOKEN={GITHUB} GH_TOKEN={GH} /bin/sh -c \"$4\"\n",
                root.display()
            ),
        );
        options.shell = shell.to_str().unwrap().to_string();
        options.log = Box::new(kept);
    });
    rig.write_user("config.yaml", &settings(&api, QUIET));
    let board = open_board(&rig);
    list_until(&rig, &board, "the github issues are listed", |list| {
        github_keys(list).len() == 4
    });

    // The daemon's own environment, captured from the same login shell, holds both tokens.
    let shell = rig.home().join("token-shell");
    let base = BaseEnvironment::capture_with(
        shell.to_str().unwrap(),
        &SystemClocks,
        &CaptureOptions {
            timeout: Duration::from_secs(10),
            cap_bytes: CAPTURE_CAP_BYTES,
            fallback: BTreeMap::from([("PATH".to_string(), common::SYSTEM_PATH.to_string())]),
        },
    );
    assert_eq!(
        base.vars.get("GITHUB_TOKEN").map(String::as_str),
        Some(GITHUB)
    );
    assert_eq!(base.vars.get("GH_TOKEN").map(String::as_str), Some(GH));

    // A fake run's environment, built the way a run's child is.
    let extra = BTreeMap::from([("COLLIDE_RUN".to_string(), "run-1".to_string())]);
    let child = base.for_scrubbed_child(&EnvStrip::default(), &[], &extra);

    assert!(!child.env.contains_key("GITHUB_TOKEN") && !child.env.contains_key("GH_TOKEN"));
    for (name, value) in &child.env {
        assert!(
            ![GITHUB, GH, FAKE_TOKEN]
                .iter()
                .any(|secret| value.contains(secret)),
            "{name} holds a token"
        );
    }
    assert!(
        child.removed.iter().any(|name| name == "GITHUB_TOKEN"),
        "{:?}",
        child.removed
    );
    assert!(
        child.removed.iter().any(|name| name == "GH_TOKEN"),
        "{:?}",
        child.removed
    );
    // The token the fake `gh` printed is in no event, no log line and no listing.
    let events = format!("{:?}", rig.daemon.events_since(0).unwrap());
    let listing = serde_json::to_string(&tasks_of(&rig, &board)).unwrap();
    for (what, output) in [
        ("events", events),
        ("log", log.text()),
        ("listing", listing),
    ] {
        assert!(!output.contains(FAKE_TOKEN), "the token is in the {what}");
        assert!(
            !output.contains(GITHUB) && !output.contains(GH),
            "an environment token is in the {what}"
        );
    }
}

/// Values the login shell of the containment test gives the daemon's environment.
const GITHUB: &str = "ghp-made-up-github-token-0001";
const GH: &str = "ghp-made-up-gh-token-0002";

// ---- a run's agent ----

#[test]
fn the_binary_of_a_runs_agent_is_refused_a_write_to_the_github_source_and_the_fake_api_sees_none() {
    let api = FakeApi::start();
    let (rig, _board) = stage(&api, QUIET, Gh::SignedIn);

    let out = collide(
        &rig,
        &["task", ONE, "setStatus", "done"],
        &[("COLLIDE_RUN", "run-9")],
    );

    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let err = text(&out.stderr);
    assert!(err.contains("run run-9 may not write github:"), "{err}");
    assert_eq!(api.state().writes(), Vec::<String>::new());
    assert_eq!(field(&api, "acme/edge", 1, "state"), "open");
}
