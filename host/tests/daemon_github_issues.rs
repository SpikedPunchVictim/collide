//! The built-in `collide/github` pack lists issues through the daemon (ts-0173-ku; 0.10, GitHub): the issues and pull
//! requests of the board's repositories are tasks with their provenance, `collide tasks` lists them, a view on `trust`
//! keeps the right ones for each of the eight `author_association` values, and a listing that fails or is over the cap
//! removes nothing already on the board. The provider is the real built-in pack from a built bundle, run by `node`;
//! `gh` is a fake script first on the login shell's `PATH`; the API is a fake on this machine's loopback.
//!
//! Every path is below the test's own root under `/tmp`, which is also the home. Nothing here touches the user's
//! home, keychain or a real daemon, or reaches GitHub.

mod common;

use collide_core::owner::{StaleSource, TaskListResult};
use collide_core::provider::{StaleCause, Task};
use collide_host::daemon::DaemonOptions;
use collide_host::task_cli::{exit, parse_tasks};
use collide_host::task_daemon::run_with;
use common::clean_shell_with_path;
use common::fake_gh::{self, Gh};
use common::fake_github::{FakeApi, days_ago, issue};
use common::plan_rig::{EPIC, Rig, keys, list_until, rig_with, rpc, task, trust};
use serde_json::{Value, json};
use std::path::PathBuf;

const ORIGIN: &str = "https://github.com/acme/edge.git";
const BOARD_YAML: &str = "sources:\n  github:\n    repos: [acme/edge, acme/mobile]\n";

/// The eight values of `author_association`, as the pack's own fixture lists them.
fn associations() -> (Vec<String>, Vec<String>) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../packs/github/test/fixtures/associations.json"
    );
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let names = |key: &str| -> Vec<String> {
        fixture[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap().to_string())
            .collect()
    };
    (names("trusted"), names("untrusted"))
}

/// `acme/edge` has #1..#8, one open issue per association (trusted ones first), the pull request #9 (association NONE),
/// the issue #10 closed two days ago, and #11 closed 90 days ago (outside the 30-day window). `acme/mobile` has #1.
fn serve_issues(api: &FakeApi) {
    let (trusted, untrusted) = associations();
    let mut edge: Vec<Value> = trusted
        .iter()
        .chain(&untrusted)
        .enumerate()
        .map(|(at, association)| issue("acme/edge", at as u32 + 1, None, association, false))
        .collect();
    edge.push(issue("acme/edge", 9, None, "NONE", true));
    edge.push(issue("acme/edge", 10, Some(&days_ago(2)), "OWNER", false));
    edge.push(issue("acme/edge", 11, Some(&days_ago(90)), "OWNER", false));
    let mut state = api.state();
    state.repos.insert("acme/edge".to_string(), edge);
    state.repos.insert(
        "acme/mobile".to_string(),
        vec![issue("acme/mobile", 1, None, "MEMBER", false)],
    );
}

/// The options of these rigs: the fake `gh` (signed in) first on the login shell's `PATH`.
fn with_fake_gh(options: &mut DaemonOptions) {
    let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
    let dir = fake_gh::install(&root, Gh::SignedIn);
    options.shell = clean_shell_with_path(&root, &dir);
}

/// A trusted board of the checkout `acme/edge` whose github source reads `acme/edge` and `acme/mobile` from `api`, with
/// one plan item.
fn board(api: &FakeApi) -> (Rig, String) {
    let rig = rig_with("daemon-github-issues", with_fake_gh);
    rig.write_user(
        "config.yaml",
        &format!("config:\n  collide/github:\n    apiUrl: {}\n", api.url()),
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

/// The listing once the github issues are there.
fn listed(rig: &Rig, board: &str) -> TaskListResult {
    list_until(rig, board, "the github issues are listed", |list| {
        list.tasks
            .iter()
            .any(|task| task.key.starts_with("github:"))
    })
}

fn github_keys(list: &TaskListResult) -> Vec<String> {
    keys(list)
        .into_iter()
        .filter(|key| key.starts_with("github:"))
        .collect()
}

/// `task.list` of the board through an inline view with this `where`.
fn through_view(rig: &Rig, board: &str, filter: &str) -> TaskListResult {
    rpc(
        rig,
        "task.list",
        &json!({
            "board": board,
            "view": { "type": "inline", "view": { "name": "adhoc", "where": filter } },
        }),
    )
    .unwrap()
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

/// What a restart with the API changed by `change` does to a board that already has its issues: the listing that is
/// stale, with the same github keys as before.
fn after_restart_with(
    rig: Rig,
    api: &FakeApi,
    board: &str,
    before: &[String],
    change: impl FnOnce(&FakeApi),
) -> (Rig, TaskListResult) {
    change(api);
    let rig = rig.restart(with_fake_gh);
    let list = list_until(&rig, board, "the github source is stale", |list| {
        github_stale(list).is_some_and(|stale| stale.cause.is_some())
    });
    assert_eq!(
        github_keys(&list),
        before,
        "the listing lost or gained issues"
    );
    (rig, list)
}

#[test]
fn collide_tasks_lists_the_issues_and_pull_requests_of_both_repos_inside_the_window() {
    let api = FakeApi::start();
    serve_issues(&api);
    let (rig, board) = board(&api);
    listed(&rig, &board);

    let (mut out, mut err) = (Vec::new(), Vec::new());
    let command = parse_tasks(&[]).unwrap();
    let code = run_with(
        rig.daemon.paths(),
        &command,
        rig.repo.work(),
        &mut out,
        &mut err,
    );

    let out = String::from_utf8(out).unwrap();
    assert_eq!(code, exit::OK, "{}", String::from_utf8_lossy(&err));
    let listed: Vec<&str> = out
        .lines()
        .map(|line| line.split_whitespace().next().unwrap())
        .filter(|key| key.starts_with("github:"))
        .collect();
    let mut expected: Vec<String> = (1..=10).map(|n| format!("github:acme/edge#{n}")).collect();
    expected.push("github:acme/mobile#1".to_string());
    expected.sort();
    let mut seen: Vec<&str> = listed.clone();
    seen.sort();
    assert_eq!(seen, expected, "{out}");
}

#[test]
fn an_issue_closed_outside_the_window_is_not_a_task_and_a_closed_one_inside_it_is_done() {
    let api = FakeApi::start();
    serve_issues(&api);
    let (rig, board) = board(&api);

    let list = listed(&rig, &board);

    assert!(!github_keys(&list).contains(&"github:acme/edge#11".to_string()));
    assert_eq!(by_key(&list, "github:acme/edge#10").state.status, "closed");
    assert_eq!(by_key(&list, "github:acme/edge#1").state.status, "open");
}

#[test]
fn the_listing_carries_each_issues_provenance_and_the_launch_fields() {
    let api = FakeApi::start();
    serve_issues(&api);
    let (rig, board) = board(&api);
    let (trusted, untrusted) = associations();

    let list = listed(&rig, &board);

    for (at, association) in trusted.iter().chain(&untrusted).enumerate() {
        let key = format!("github:acme/edge#{}", at + 1);
        let provenance = by_key(&list, &key).provenance.clone().unwrap();
        assert_eq!(
            provenance.association.as_deref(),
            Some(association.as_str()),
            "{key}"
        );
        assert_eq!(
            provenance.author.as_deref(),
            Some(format!("user-{association}").as_str()),
            "{key}"
        );
    }
    let own = by_key(&list, "github:acme/edge#1");
    assert_eq!(own.fields["launchable"], json!(true));
    let other = by_key(&list, "github:acme/mobile#1");
    assert_eq!(other.fields["launchable"], json!(false));
    assert_eq!(
        other.fields["launch_reason"],
        json!("No board here for acme/mobile: launch from a board in that repository")
    );
    let pull = by_key(&list, "github:acme/edge#9");
    assert_eq!(pull.kind.as_deref(), Some("pull-request"));
    assert_eq!(
        pull.fields["launch_reason"],
        json!("A pull request is read-only here")
    );
}

#[test]
fn a_trusted_view_keeps_the_issues_of_an_owner_a_member_and_a_collaborator_and_no_others() {
    let api = FakeApi::start();
    serve_issues(&api);
    let (rig, board) = board(&api);
    listed(&rig, &board);

    let trusted = github_keys(&through_view(&rig, &board, "trust == \"trusted\""));
    let untrusted = github_keys(&through_view(&rig, &board, "trust == \"untrusted\""));

    // #1..#3 are OWNER, MEMBER, COLLABORATOR; #10 is an OWNER's; the mobile issue is a MEMBER's.
    let mut want_trusted = vec![
        "github:acme/edge#1",
        "github:acme/edge#10",
        "github:acme/edge#2",
        "github:acme/edge#3",
        "github:acme/mobile#1",
    ];
    want_trusted.sort();
    assert_eq!(trusted, want_trusted);
    // #4..#8 are the five untrusted values, and the pull request #9 is NONE.
    assert_eq!(
        untrusted,
        [
            "github:acme/edge#4",
            "github:acme/edge#5",
            "github:acme/edge#6",
            "github:acme/edge#7",
            "github:acme/edge#8",
            "github:acme/edge#9",
        ]
    );
}

#[test]
fn a_repo_that_cannot_be_read_after_a_restart_keeps_every_issue_on_the_board_and_marks_the_source_stale()
 {
    let api = FakeApi::start();
    serve_issues(&api);
    let (rig, board) = board(&api);
    let before = github_keys(&listed(&rig, &board));
    assert_eq!(before.len(), 11);

    let (_rig, list) = after_restart_with(rig, &api, &board, &before, |api| {
        api.state().issues_status = Some(404);
    });

    let stale = github_stale(&list).unwrap();
    assert_eq!(stale.cause, Some(StaleCause::Missing), "{}", stale.reason);
}

#[test]
fn a_listing_over_the_cap_after_a_restart_removes_nothing_and_says_to_lower_closed_days() {
    let api = FakeApi::start();
    serve_issues(&api);
    let (rig, board) = board(&api);
    let before = github_keys(&listed(&rig, &board));

    // 1001 closed issues inside the window: one more than the pack reads from one repository.
    let (_rig, list) = after_restart_with(rig, &api, &board, &before, |api| {
        let closed: Vec<Value> = (100..1101)
            .map(|n| issue("acme/edge", n, Some(&days_ago(1)), "OWNER", false))
            .collect();
        api.state().repos.insert("acme/edge".to_string(), closed);
    });

    let stale = github_stale(&list).unwrap();
    assert_eq!(stale.cause, Some(StaleCause::Other), "{}", stale.reason);
    assert!(stale.reason.contains("closedDays"), "{}", stale.reason);
    assert!(!stale.quiet);
    // Each listing is whole or fails: none of the 1001 got into the corpus.
    assert!(
        !github_keys(&list).contains(&"github:acme/edge#100".to_string()),
        "a capped listing put issues on the board"
    );
}
