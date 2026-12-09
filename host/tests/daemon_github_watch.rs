//! The watch of the built-in `collide/github` pack through the daemon (ts-0174-wf; 0.10, GitHub): an edit made on
//! GitHub reaches `task.list` within a poll, an issue that was deleted or transferred leaves it within a reconcile, and
//! a token that expires mid-run marks the source stale and removes nothing, and a list after it is back resumes the
//! watch. The provider is the real built-in pack from a built bundle, run by `node`, with `pollSeconds` 1 and
//! `reconcileSeconds` 5 so that each wait is a few seconds; `gh` is a fake script first on the login shell's `PATH`;
//! the API is a fake on this machine's loopback.
//!
//! Every path is below the test's own root under `/tmp`, which is also the home. Nothing here touches the user's
//! home, keychain or a real daemon, or reaches GitHub.

mod common;

use collide_core::owner::{StaleSource, TaskListResult};
use collide_core::provider::{StaleCause, Task};
use collide_host::daemon::DaemonOptions;
use common::clean_shell_with_path;
use common::fake_gh::{self, Gh};
use common::fake_github::{FakeApi, Project, days_ago, issue, project_issue_item};
use common::plan_rig::{EPIC, Rig, keys, list_until, rig_with, task, trust};
use serde_json::Value;
use std::path::PathBuf;

const ORIGIN: &str = "https://github.com/acme/edge.git";
const BOARD_YAML: &str = "sources:\n  github:\n    repos: [acme/edge]\n";

/// `acme/edge` has the open issues #1..#5 and #6, closed two days ago.
fn serve_issues(api: &FakeApi) {
    let mut edge: Vec<Value> = (1..=5)
        .map(|n| issue("acme/edge", n, None, "OWNER", false))
        .collect();
    edge.push(issue("acme/edge", 6, Some(&days_ago(2)), "OWNER", false));
    api.state().repos.insert("acme/edge".to_string(), edge);
}

fn with_fake_gh(options: &mut DaemonOptions) {
    let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
    let dir = fake_gh::install(&root, Gh::SignedIn);
    options.shell = clean_shell_with_path(&root, &dir);
}

/// A trusted board of the checkout `acme/edge` whose github source reads `acme/edge` from `api`, polling every second
/// and reconciling every five.
fn board(api: &FakeApi) -> (Rig, String) {
    let rig = rig_with("daemon-github-watch", with_fake_gh);
    rig.write_user(
        "config.yaml",
        &format!(
            "config:\n  collide/github:\n    apiUrl: {}\n    pollSeconds: 1\n    reconcileSeconds: 5\n",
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

/// Makes issue `number` of `acme/edge` read as edited on GitHub just now.
fn edit_title(api: &FakeApi, number: u64, title: &str) {
    let mut state = api.state();
    let edge = state.repos.get_mut("acme/edge").unwrap();
    let found = edge
        .iter_mut()
        .find(|issue| issue["number"] == number)
        .unwrap();
    found["title"] = Value::String(title.to_string());
    found["updated_at"] = Value::String(days_ago(0));
}

/// The listing once the five open issues and the closed one are there.
fn listed(rig: &Rig, board: &str) -> TaskListResult {
    list_until(rig, board, "the github issues are listed", |list| {
        github_keys(list).len() == 6 && github_stale(list).is_none()
    })
}

#[test]
fn an_edit_on_github_reaches_task_list_within_a_poll() {
    let api = FakeApi::start();
    serve_issues(&api);
    let (rig, board) = board(&api);
    assert_eq!(
        by_key(&listed(&rig, &board), "github:acme/edge#1").title,
        "Issue 1"
    );

    edit_title(&api, 1, "Renamed on GitHub");

    let list = list_until(&rig, &board, "the edit is listed", |list| {
        list.tasks
            .iter()
            .any(|task| task.key == "github:acme/edge#1" && task.title == "Renamed on GitHub")
    });
    assert_eq!(github_keys(&list).len(), 6);
    assert_eq!(by_key(&list, "github:acme/edge#2").title, "Issue 2");
}

#[test]
fn a_deleted_issue_and_a_transferred_one_leave_the_corpus_within_a_reconcile() {
    let api = FakeApi::start();
    serve_issues(&api);
    let (rig, board) = board(&api);
    listed(&rig, &board);

    {
        let mut state = api.state();
        state
            .repos
            .get_mut("acme/edge")
            .unwrap()
            .retain(|issue| issue["number"] != 2 && issue["number"] != 3 && issue["number"] != 4);
        state.gone.insert("acme/edge#3".to_string(), 301);
        state.gone.insert("acme/edge#4".to_string(), 410);
    }

    let list = list_until(&rig, &board, "the three issues are gone", |list| {
        github_keys(list).len() == 3
    });
    assert_eq!(
        github_keys(&list),
        [
            "github:acme/edge#1",
            "github:acme/edge#5",
            "github:acme/edge#6"
        ]
    );
    assert!(github_stale(&list).is_none());
}

#[test]
fn a_token_that_expires_marks_the_source_stale_and_removes_nothing_and_a_list_after_it_is_back_resumes()
 {
    let api = FakeApi::start();
    serve_issues(&api);
    let (rig, board) = board(&api);
    let before = github_keys(&listed(&rig, &board));

    api.state().reject_token = true;

    let list = list_until(&rig, &board, "the github source is stale", |list| {
        github_stale(list).is_some_and(|stale| stale.cause.is_some())
    });
    assert_eq!(
        github_stale(&list).unwrap().cause,
        Some(StaleCause::Auth),
        "{}",
        github_stale(&list).unwrap().reason
    );
    assert_eq!(github_keys(&list), before, "a failed watch removed issues");

    // The token is back: the daemon's list is the retry, and the watch goes on from there.
    api.state().reject_token = false;
    list_until(&rig, &board, "the source is fresh again", |list| {
        github_stale(list).is_none()
    });
    edit_title(&api, 5, "After the token came back");
    list_until(
        &rig,
        &board,
        "the edit after the recovery is listed",
        |list| {
            list.tasks.iter().any(|task| {
                task.key == "github:acme/edge#5" && task.title == "After the token came back"
            })
        },
    );
}

// ---- A source that started stale declares again once it can read (ts-0312-ge) --------------------------------------

/// A board that names the Project `acme/projects/3` and maps two of its options; `Review` it does not map.
const PROJECT_BOARD_YAML: &str = "sources:\n  github:\n    projects:\n      - { owner: acme, number: 3 }\n\
     status_mapping:\n  github:\n    categories:\n      active: [In Progress]\n      done: [Done]\n";

/// The fake serves the Project with four options and one issue in `Review`, the option the board's mapping omits.
fn serve_project_with_review(api: &FakeApi) {
    let options: Vec<(String, String)> = [
        ("opt_todo", "Todo"),
        ("opt_doing", "In Progress"),
        ("opt_done", "Done"),
        ("opt_review", "Review"),
    ]
    .iter()
    .map(|(id, name)| (id.to_string(), name.to_string()))
    .collect();
    let items = vec![project_issue_item(1, Some("Review"), &options)];
    api.state().project = Some(Project { options, items });
}

#[test]
fn a_source_that_started_stale_lists_a_task_in_an_option_the_mapping_omits_under_its_own_status_once_it_reads()
 {
    let api = FakeApi::start();
    serve_project_with_review(&api);
    // The token is refused from the first call: the pack's `initialize` cannot read the Project, so it declares only
    // the statuses the board's mapping names.
    api.state().reject_token = true;
    let rig = rig_with("daemon-github-redeclare", with_fake_gh);
    rig.write_user(
        "config.yaml",
        &format!(
            "config:\n  collide/github:\n    apiUrl: {}\n    pollSeconds: 1\n    reconcileSeconds: 5\n",
            api.url()
        ),
    );
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(
        ".collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-work.md",
        &task("ts-0001-aa"),
    );
    rig.write(".collide/board.yaml", PROJECT_BOARD_YAML);
    rig.repo.git(&["remote", "add", "origin", ORIGIN]);
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);

    list_until(&rig, &board, "the github source is stale", |list| {
        github_stale(list).is_some_and(|stale| stale.cause.is_some())
    });

    // The token is back, with no restart of the daemon: the list is the retry.
    api.state().reject_token = false;
    let list = list_until(&rig, &board, "the task in Review is listed", |list| {
        list.tasks
            .iter()
            .any(|task| task.key == "github:acme/edge#1")
    });
    assert_eq!(by_key(&list, "github:acme/edge#1").state.status, "Review");
    assert!(list.invalid.is_empty(), "{:?}", list.invalid);
    assert!(github_stale(&list).is_none(), "{:?}", github_stale(&list));
}
