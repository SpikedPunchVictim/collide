//! Projects end to end through the daemon, on fakes (ts-0298-qa; 0.10, GitHub Projects, Stage 6c): the real daemon,
//! the real built-in `collide/github` pack and the `collide/plan` pack on one temp board, with a fake `gh` first on
//! the login shell's `PATH` and a fake API on this machine's loopback that answers REST and GraphQL (`ProjectLookup`,
//! `ProjectItems`, `ProjectItem`, `IssueItems`, `SetStatus`). The fake's shapes are hand-written copies of the pack's
//! own fixtures: they show the pack and the daemon agree with each other, and the owner's live check
//! (`ts-0302-kg`) shows they agree with GitHub.
//!
//! Every path is below the test's own root under `/tmp`, which is also the home. A command run as the `collide`
//! binary has a cleared environment, that root as `HOME` and `COLLIDE_DAEMON_ROOT`, and a `PATH` with no `gh` on it.
//! Nothing here touches the user's home, keychain or a real daemon, runs a real `gh` or reaches GitHub.

mod common;

use collide_core::item::Category;
use collide_core::owner::{
    RpcError, StaleSource, TaskApplyParams, TaskApplyResult, TaskListResult,
};
use collide_core::provider::{ApplyParams, ApplyResult, StaleCause, Task};
use collide_host::daemon::DaemonOptions;
use common::clean_shell_with_path;
use common::detached::Detached;
use common::fake_gh::{self, FAKE_TOKEN, Gh};
use common::fake_github::{FakeApi, Project, draft_item, issue, project_issue_item};
use common::plan_rig::{EPIC, Rig, keys, list_until, rig_with, rpc, task, trust};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Output};

const ORIGIN: &str = "https://github.com/acme/edge.git";
/// The names of the keys the board lists: an issue in the Project, one outside it, a draft and an issue in `Review`.
const IN_PROJECT: &str = "github:acme/edge#1";
const OUTSIDE: &str = "github:acme/edge#2";
const DRAFT: &str = "github:acme/projects/3/draft/PVTI_draft0001";
const IN_REVIEW: &str = "github:acme/edge#4";
/// The item ids the fake gives them.
const IN_PROJECT_ITEM: &str = "PVTI_item01";
const IN_REVIEW_ITEM: &str = "PVTI_item04";
const DRAFT_ITEM: &str = "PVTI_draft0001";
/// The board's mapping: three of the Project's four options. `Review` is left out of it on purpose.
const MAPPING: &str = "status_mapping:\n  github:\n    categories:\n      ready: [Todo]\n\
     \x20     active: [In Progress]\n      done: [Done]\n";
/// A board that reads the repository `acme/edge` and the Project `acme/projects/3`.
const BOARD_YAML: &str = "sources:\n  github:\n    repos: [acme/edge]\n    projects:\n\
     \x20     - { owner: acme, number: 3 }\n";
/// The same board with no `repos`: a Projects-only board (Decision 5).
const PROJECTS_ONLY_YAML: &str =
    "sources:\n  github:\n    projects:\n      - { owner: acme, number: 3 }\n";
/// Nothing polls within the test: what the daemon records is the test's own change or the start's.
const QUIET: &str = "pollSeconds: 600\n    reconcileSeconds: 3600\n    projectsPollSeconds: 3600\n";
/// The Project is read again every second; the repository's poll and the reconcile stay out.
const PROJECT_POLL: &str =
    "pollSeconds: 600\n    reconcileSeconds: 3600\n    projectsPollSeconds: 1\n";

/// What the fake `gh` does, as the options of a daemon whose login shell prints a `PATH` with it first.
fn with_gh(options: &mut DaemonOptions) {
    let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
    let dir = fake_gh::install(&root, Gh::SignedIn);
    options.shell = clean_shell_with_path(&root, &dir);
}

fn options() -> Vec<(String, String)> {
    [
        ("opt_todo", "Todo"),
        ("opt_doing", "In Progress"),
        ("opt_done", "Done"),
        ("opt_review", "Review"),
    ]
    .iter()
    .map(|(id, name)| (id.to_string(), name.to_string()))
    .collect()
}

/// The Project holds a draft in `Todo`, the issue `acme/edge#1` in `In Progress` and `acme/edge#4` in `Review`
/// (the option the mapping leaves out). `acme/edge` holds those issues and also #2, which no item holds.
fn serve(api: &FakeApi) {
    let options = options();
    let mut state = api.state();
    state.repos.insert(
        "acme/edge".to_string(),
        vec![
            issue("acme/edge", 1, None, "MEMBER", false),
            issue("acme/edge", 2, None, "NONE", false),
            issue("acme/edge", 4, None, "MEMBER", false),
        ],
    );
    let items = vec![
        draft_item(1, Some("Todo"), &options),
        project_issue_item(1, Some("In Progress"), &options),
        project_issue_item(4, Some("Review"), &options),
    ];
    state.project = Some(Project { options, items });
}

/// The user's settings that point the pack at the fake API, with `timing` after them.
fn settings(api: &FakeApi, timing: &str) -> String {
    format!(
        "config:\n  collide/github:\n    apiUrl: {}\n    {timing}",
        api.url()
    )
}

/// Writes the plan item, the `board.yaml`, a view and the `origin` remote; commits them; opens the board and
/// trusts its line.
fn open_board(rig: &Rig, board_yaml: &str) -> String {
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(
        ".collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-work.md",
        &task("ts-0001-aa"),
    );
    rig.write(".collide/board.yaml", &format!("{board_yaml}{MAPPING}"));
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

/// A trusted board over the fake, not yet listed.
fn start(api: &FakeApi, board_yaml: &str, timing: &str) -> (Rig, String) {
    let rig = rig_with("daemon-github-projects", with_gh);
    rig.write_user("config.yaml", &settings(api, timing));
    let board = open_board(&rig, board_yaml);
    (rig, board)
}

/// A trusted board over the fake with the Project's items and the repository's issues listed.
fn stage(api: &FakeApi, timing: &str) -> (Rig, String) {
    serve(api);
    let (rig, board) = start(api, BOARD_YAML, timing);
    list_until(&rig, &board, "the project's items are listed", |list| {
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

fn sorted(keys: &[&str]) -> Vec<String> {
    let mut keys: Vec<String> = keys.iter().map(|key| key.to_string()).collect();
    keys.sort();
    keys
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn apply_params(board: &str, key: &str, status: &str, version: &str) -> TaskApplyParams {
    TaskApplyParams {
        board: board.to_string(),
        source: None,
        apply: ApplyParams {
            actor: None,
            op: "setStatus".to_string(),
            id: Some(key.to_string()),
            args: BTreeMap::from([("status".to_string(), json!(status))]),
            version: Some(version.to_string()),
            checkout: None,
        },
        commit: false,
    }
}

fn set_status(rig: &Rig, board: &str, key: &str, status: &str, version: &str) -> TaskApplyResult {
    let result: Result<TaskApplyResult, RpcError> = rpc(
        rig,
        "task.apply",
        &apply_params(board, key, status, version),
    );
    result.expect("a conflict and a refusal are answers, not errors")
}

// ---- the listing ----

#[test]
fn a_board_with_a_project_lists_a_draft_an_issue_in_it_and_one_outside_it_with_their_statuses_and_categories()
 {
    let api = FakeApi::start();
    let (rig, board) = stage(&api, QUIET);

    let list = tasks_of(&rig, &board);

    assert_eq!(
        github_keys(&list),
        sorted(&[IN_PROJECT, OUTSIDE, IN_REVIEW, DRAFT])
    );
    let draft = by_key(&list, DRAFT);
    assert_eq!(draft.title, "Draft 1");
    assert_eq!(
        (draft.state.status.as_str(), draft.state.category),
        ("Todo", Category::Ready)
    );
    let held = by_key(&list, IN_PROJECT);
    assert_eq!(
        (held.state.status.as_str(), held.state.category),
        ("In Progress", Category::Active)
    );
    // An issue no item holds keeps the status GitHub's own issue state gives it.
    let outside = by_key(&list, OUTSIDE);
    assert_eq!(
        (outside.state.status.as_str(), outside.state.category),
        ("open", Category::Ready)
    );
    assert!(github_stale(&list).is_none(), "{:?}", github_stale(&list));
    assert!(list.invalid.is_empty(), "{:?}", list.invalid);
}

// ---- a write ----

#[test]
fn set_status_done_changes_the_item_on_the_fake_and_the_corpus_shows_the_mapped_status() {
    let api = FakeApi::start();
    let (rig, board) = stage(&api, QUIET);
    let version = by_key(&tasks_of(&rig, &board), IN_PROJECT).version.clone();

    let result = set_status(&rig, &board, IN_PROJECT, "done", &version);

    assert!(
        matches!(result.result, Some(ApplyResult::Ok { .. })),
        "{result:?}"
    );
    assert_eq!(
        api.state().item_status(IN_PROJECT_ITEM).as_deref(),
        Some("Done")
    );
    let writes = api.state().project_writes.clone();
    assert_eq!(writes.len(), 1, "{writes:?}");
    assert_eq!(
        (writes[0].item.as_str(), writes[0].option.as_str()),
        (IN_PROJECT_ITEM, "opt_done")
    );
    let list = list_until(&rig, &board, "the corpus shows Done", |list| {
        list.tasks
            .iter()
            .any(|task| task.key == IN_PROJECT && task.state.status == "Done")
    });
    assert_eq!(by_key(&list, IN_PROJECT).state.category, Category::Done);
}

#[test]
fn a_write_on_a_stale_version_is_a_conflict_and_the_fake_sees_no_write() {
    let api = FakeApi::start();
    let (rig, board) = stage(&api, QUIET);
    let old = by_key(&tasks_of(&rig, &board), IN_PROJECT).version.clone();
    // Someone moves the item on github.com: the daemon's version of it is behind now.
    api.state().change_item(
        IN_PROJECT_ITEM,
        &json!({ "fieldValueByName": { "name": "Todo", "optionId": "opt_todo" } }),
    );

    let result = set_status(&rig, &board, IN_PROJECT, "done", &old);

    assert!(
        matches!(result.result, Some(ApplyResult::Conflict { .. })),
        "{result:?}"
    );
    assert_eq!(api.state().mutations_asked(), 0);
    assert_eq!(api.state().project_writes, []);
    assert_eq!(
        api.state().item_status(IN_PROJECT_ITEM).as_deref(),
        Some("Todo"),
        "the item is as the other person left it"
    );
}

// ---- an option nobody mapped ----

#[test]
fn an_unmapped_option_is_listed_in_backlog_under_its_own_name_and_a_category_op_never_writes_it() {
    let api = FakeApi::start();
    let (rig, board) = stage(&api, QUIET);
    let list = tasks_of(&rig, &board);
    let held = by_key(&list, IN_REVIEW);
    assert_eq!(
        (held.state.status.as_str(), held.state.category),
        ("Review", Category::Backlog)
    );

    // `backlog` lists no status in the board's mapping, so the op has no option to write: it is refused, naming
    // the file that holds the fix. `Review` is not taken for it because it too is in the `backlog` category.
    let result = set_status(&rig, &board, IN_REVIEW, "backlog", &held.version);

    let Some(ApplyResult::Refused { message }) = &result.result else {
        panic!("a category with no mapped status is refused: {result:?}");
    };
    assert!(message.contains("board.yaml"), "{message}");
    assert_eq!(api.state().mutations_asked(), 0);
    assert_eq!(api.state().project_writes, []);
    assert_eq!(
        api.state().item_status(IN_REVIEW_ITEM).as_deref(),
        Some("Review")
    );
}

// ---- a token without the Projects scope ----

#[test]
fn a_classic_token_without_the_project_scope_marks_the_source_stale_and_names_the_command() {
    let api = FakeApi::start();
    serve(&api);
    api.state().token_scopes = Some("repo".to_string());
    let (rig, board) = start(&api, BOARD_YAML, QUIET);

    let list = list_until(&rig, &board, "the github source is stale", |list| {
        github_stale(list).is_some_and(|stale| stale.cause.is_some())
    });

    let stale = github_stale(&list).unwrap();
    assert_eq!(stale.cause, Some(StaleCause::Auth));
    assert!(
        stale.reason.contains("gh auth refresh -s project"),
        "{}",
        stale.reason
    );
    assert!(!stale.reason.contains(FAKE_TOKEN));
    assert_eq!(api.state().project_writes, []);
    assert!(
        github_keys(&list)
            .iter()
            .all(|key| !key.contains("/projects/")),
        "no item of the Project is listed: {:?}",
        github_keys(&list)
    );
}

// ---- trust ----

#[test]
fn a_draft_is_untrusted_in_a_view_and_an_issue_by_a_collaborator_is_trusted() {
    let api = FakeApi::start();
    serve(&api);
    api.state().change_item(
        IN_PROJECT_ITEM,
        &json!({ "content": { "authorAssociation": "COLLABORATOR" } }),
    );
    // The repository lists the same issue: both say the author is a collaborator.
    api.state().repos.get_mut("acme/edge").unwrap()[0]["author_association"] =
        json!("COLLABORATOR");
    let (rig, board) = start(&api, BOARD_YAML, QUIET);
    list_until(&rig, &board, "the project's items are listed", |list| {
        github_keys(list).len() == 4
    });

    let out = collide(&rig, &["tasks", "--view", "reliable", "--json"], &[]);

    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let seen: TaskListResult = serde_json::from_slice(&out.stdout).unwrap();
    let seen = keys(&seen);
    assert!(seen.contains(&IN_PROJECT.to_string()), "{seen:?}");
    assert!(
        !seen.contains(&DRAFT.to_string()),
        "a draft has no association, so it is untrusted: {seen:?}"
    );
    let list = tasks_of(&rig, &board);
    let provenance = by_key(&list, IN_PROJECT).provenance.clone().unwrap();
    assert_eq!(provenance.association.as_deref(), Some("COLLABORATOR"));
    assert_eq!(
        by_key(&list, DRAFT).provenance.clone().unwrap().association,
        None
    );
}

// ---- a run's agent ----

#[test]
fn a_runs_agent_is_refused_a_projects_write_before_the_pack_is_asked_and_the_fake_sees_no_mutation()
{
    let api = FakeApi::start();
    let (rig, _board) = stage(&api, QUIET);

    let out = collide(
        &rig,
        &["task", IN_PROJECT, "setStatus", "done"],
        &[("COLLIDE_RUN", "run-9")],
    );

    assert_ne!(out.status.code(), Some(0), "{}", text(&out.stdout));
    let err = text(&out.stderr);
    assert!(err.contains("run run-9 may not write github:"), "{err}");
    assert_eq!(api.state().mutations_asked(), 0);
    assert_eq!(api.state().project_writes, []);
    assert_eq!(
        api.state().item_status(IN_PROJECT_ITEM).as_deref(),
        Some("In Progress")
    );
}

// ---- the watch ----

#[test]
fn a_change_on_the_fake_shows_in_the_corpus_within_a_poll_and_an_item_removed_there_leaves_it() {
    let api = FakeApi::start();
    let (rig, board) = stage(&api, PROJECT_POLL);

    api.state().change_item(
        IN_PROJECT_ITEM,
        &json!({ "fieldValueByName": { "name": "Done", "optionId": "opt_done" } }),
    );

    let list = list_until(&rig, &board, "the change is listed", |list| {
        list.tasks
            .iter()
            .any(|task| task.key == IN_PROJECT && task.state.status == "Done")
    });
    assert_eq!(by_key(&list, IN_PROJECT).state.category, Category::Done);

    api.state().remove_item(DRAFT_ITEM);

    let list = list_until(&rig, &board, "the removed item is gone", |list| {
        !keys(list).contains(&DRAFT.to_string())
    });
    assert!(keys(&list).contains(&IN_PROJECT.to_string()));
    assert!(github_stale(&list).is_none(), "{:?}", github_stale(&list));
}

// ---- a Projects-only board ----

#[test]
fn a_projects_only_board_reads_the_project_and_not_the_origins_issues() {
    let api = FakeApi::start();
    serve(&api);
    let (rig, board) = start(&api, PROJECTS_ONLY_YAML, QUIET);

    let list = list_until(&rig, &board, "the project's items are listed", |list| {
        list.tasks.iter().any(|task| task.key == DRAFT)
    });

    // The three items the Project holds; `acme/edge#2` is in the repository only, and the origin is not read.
    assert_eq!(github_keys(&list), sorted(&[IN_PROJECT, IN_REVIEW, DRAFT]));
    assert!(
        api.state()
            .requests
            .iter()
            .all(|request| !request.path.starts_with("/repos/")),
        "no repository is asked for: {:?}",
        api.state()
            .requests
            .iter()
            .map(|request| request.path.clone())
            .collect::<Vec<_>>()
    );
}
