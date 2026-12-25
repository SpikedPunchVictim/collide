//! The built-in `collide/github` pack through the daemon (ts-0172-xc; 0.10, GitHub): which boards run `gh` at all, how
//! a failed sign-in reaches the board (stale with cause `auth`; quiet and with no Queue item when the only repository
//! is the checkout's origin), what a missing `node` does to it, and that the token is in no output. The provider is the
//! real built-in pack from a built bundle, run by `node`; `gh` is a fake script that logs its calls; no request is ever
//! sent past this machine's loopback.
//!
//! Every path is below the test's own root under `/tmp`, which is also the home. Nothing here touches the user's
//! home, keychain or a real daemon.

mod common;

use collide_core::owner::{
    BoardListResult, BoardSummary, Notice, QueueChanged, QueueItem, QueueKind, QueueListResult,
    StaleSource, TaskListResult,
};
use collide_core::provider::StaleCause;
use collide_host::config_cli::run_with;
use common::fake_gh::{self, FAKE_TOKEN, Gh};
use common::plan_rig::{DEADLINE, EPIC, Rig, list_until, rig_with, rpc, task, trust};
use common::subscriber::{Next, Stream};
use common::{clean_shell_printing, clean_shell_with_path, find_on_path, wait_until};
use serde_json::json;
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const ORIGIN: &str = "https://github.com/acme/edge.git";

/// A rig whose login shell prints a `PATH` with the fake `gh` first.
fn rig_with_gh(mode: Gh) -> Rig {
    rig_with("daemon-github", move |options| {
        let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
        let dir = fake_gh::install(&root, mode);
        options.shell = clean_shell_with_path(&root, &dir);
    })
}

/// As [`rig_with_gh`], with the corpus looking again every 300 ms, so that a few rechecks come within a test.
fn rig_with_gh_rechecking(mode: Gh) -> Rig {
    rig_with("daemon-github", move |options| {
        let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
        let dir = fake_gh::install(&root, mode);
        options.shell = clean_shell_with_path(&root, &dir);
        options.corpus_recheck = Duration::from_millis(300);
    })
}

/// A client that is subscribed, so that every `queue.changed` from now on comes to it.
fn subscribed(rig: &Rig) -> Stream {
    let mut stream = Stream::connect(rig.daemon.paths());
    stream.subscribe(None);
    stream
}

/// The `queue.changed` notices that come within `span` and name the item `id`.
fn changes_naming(stream: &mut Stream, id: &str, span: Duration) -> Vec<QueueChanged> {
    let until = Instant::now() + span;
    let mut found = Vec::new();
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match stream.next(left) {
            Next::Notice(Notice::QueueChanged(changed))
                if changed
                    .added
                    .iter()
                    .chain(&changed.removed)
                    .any(|i| i == id) =>
            {
                found.push(changed);
            }
            Next::Notice(_) => {}
            Next::Quiet => break,
            Next::Closed => panic!("the daemon closed the connection"),
        }
    }
    found
}

/// A trusted board with one plan item (so a listing that is done shows it), with `origin` as the checkout's
/// `origin` remote and `board_yaml` as its `board.yaml` when they are given.
fn board(rig: &Rig, origin: Option<&str>, board_yaml: Option<&str>) -> String {
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(
        ".collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-work.md",
        &task("ts-0001-aa"),
    );
    if let Some(yaml) = board_yaml {
        rig.write(".collide/board.yaml", yaml);
    }
    if let Some(url) = origin {
        rig.repo.git(&["remote", "add", "origin", url]);
    }
    rig.commit();
    let board = rig.board();
    trust(rig, &board);
    board
}

fn github_stale(list: &TaskListResult) -> Option<&StaleSource> {
    list.stale_sources
        .iter()
        .find(|stale| stale.source == "github")
}

/// The listing once the plan item is there and the GitHub source has said it is stale.
fn list_when_github_is_stale(rig: &Rig, board: &str) -> TaskListResult {
    list_until(rig, board, "the github source is stale", |list| {
        !list.tasks.is_empty() && github_stale(list).is_some_and(|stale| stale.cause.is_some())
    })
}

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

#[test]
fn a_board_with_no_github_block_and_no_origin_never_runs_gh() {
    let rig = rig_with_gh(Gh::SignedOut);
    let board = board(&rig, None, None);

    let list = list_until(&rig, &board, "the plan source lists", |list| {
        !list.refreshing && !list.tasks.is_empty()
    });

    assert!(list.stale_sources.is_empty(), "{:?}", list.stale_sources);
    assert_eq!(fake_gh::calls(rig.home()), "");
}

#[test]
fn a_board_whose_origin_is_not_on_github_never_runs_gh() {
    let rig = rig_with_gh(Gh::SignedOut);
    let board = board(&rig, Some("https://example.com/acme/edge.git"), None);

    let list = list_until(&rig, &board, "the plan source lists", |list| {
        !list.refreshing && !list.tasks.is_empty()
    });

    assert!(list.stale_sources.is_empty(), "{:?}", list.stale_sources);
    assert_eq!(fake_gh::calls(rig.home()), "");
}

#[test]
fn a_github_origin_with_gh_signed_out_is_stale_with_cause_auth_quiet_and_has_no_queue_item() {
    let rig = rig_with_gh(Gh::SignedOut);
    let board = board(&rig, Some(ORIGIN), None);

    let list = list_until(
        &rig,
        &board,
        "the github source is stale and quiet",
        |list| !list.tasks.is_empty() && github_stale(list).is_some_and(|stale| stale.quiet),
    );

    let stale = github_stale(&list).unwrap();
    assert_eq!(stale.cause, Some(StaleCause::Auth));
    assert!(stale.reason.contains("gh auth login"), "{}", stale.reason);
    assert!(
        fake_gh::calls(rig.home()).contains("auth token"),
        "gh was asked for a token"
    );
    // The board opened: the plan item is listed beside the stale source.
    assert!(list.tasks.iter().any(|task| task.key == "plan:ts-0001-aa"));
    // A failed first listing may raise an item for a moment; the quiet notice takes it away.
    wait_until("no Queue item for github", DEADLINE, || {
        checks(&rig, &board).is_empty()
    });
}

/// `board.list`'s summary of `board`.
fn listed(rig: &Rig, board: &str) -> BoardSummary {
    let result: BoardListResult = rpc(rig, "board.list", &json!({})).unwrap();
    result
        .boards
        .into_iter()
        .find(|listed| listed.id == board)
        .expect("the board is listed")
}

#[test]
fn board_list_names_the_repository_of_the_origin_once_the_github_source_has_been_asked_for() {
    let rig = rig_with_gh(Gh::SignedOut);
    let board = board(&rig, Some(ORIGIN), None);
    list_until(&rig, &board, "the github source is stale", |list| {
        github_stale(list).is_some()
    });

    let summary = listed(&rig, &board);

    assert_eq!(summary.github_origin.as_deref(), Some("acme/edge"));
}

#[test]
fn board_list_names_no_repository_when_the_origin_is_not_on_github() {
    let rig = rig_with_gh(Gh::SignedOut);
    let board = board(&rig, Some("https://example.com/acme/edge.git"), None);
    list_until(&rig, &board, "the plan source lists", |list| {
        !list.refreshing && !list.tasks.is_empty()
    });

    assert_eq!(listed(&rig, &board).github_origin, None);
}

#[test]
fn an_origin_only_board_with_gh_signed_out_never_has_a_source_check_item_nor_says_so() {
    let rig = rig_with_gh_rechecking(Gh::SignedOut);
    let mut window = subscribed(&rig);
    let board = board(&rig, Some(ORIGIN), None);
    let id = format!("source-check:{board}:github");

    // The first full look, then a few rechecks, each of which lists the stale source again.
    let list = list_until(
        &rig,
        &board,
        "the github source is stale and quiet",
        |list| !list.tasks.is_empty() && github_stale(list).is_some_and(|stale| stale.quiet),
    );
    let told = changes_naming(&mut window, &id, Duration::from_millis(2500));

    assert!(told.is_empty(), "queue.changed named the item: {told:?}");
    assert!(checks(&rig, &board).is_empty());
    let stale = github_stale(&list).unwrap();
    assert_eq!(stale.cause, Some(StaleCause::Auth));
    assert!(stale.quiet, "{stale:?}");
    let list = list_until(
        &rig,
        &board,
        "the source is still stale and quiet",
        |list| github_stale(list).is_some_and(|stale| stale.quiet),
    );
    assert_eq!(github_stale(&list).unwrap().cause, Some(StaleCause::Auth));
}

#[test]
fn a_repos_board_with_gh_signed_out_has_its_item_with_the_cause_title_from_the_first_notice() {
    let rig = rig_with_gh_rechecking(Gh::SignedOut);
    let mut window = subscribed(&rig);
    let board = board(
        &rig,
        Some(ORIGIN),
        Some("sources:\n  github:\n    repos: [acme/edge]\n"),
    );
    let id = format!("source-check:{board}:github");

    // The board's service starts when the board is first read. The first notice of the item is waited for, and the
    // Queue is read at once: no wait for a later notice of the source's cause.
    let _: TaskListResult = rpc(&rig, "task.list", &json!({ "board": board })).unwrap();
    let mut told = Vec::new();
    wait_until("a queue.changed names the item", DEADLINE, || {
        told.extend(changes_naming(&mut window, &id, Duration::from_millis(50)));
        !told.is_empty()
    });
    let items = checks(&rig, &board);

    assert_eq!(told[0].added, std::slice::from_ref(&id), "{told:?}");
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].title, "Sign in again to check github");
}

#[test]
fn repos_the_board_names_with_gh_signed_out_are_stale_with_cause_auth_and_not_quiet() {
    let rig = rig_with_gh(Gh::SignedOut);
    let board = board(
        &rig,
        Some(ORIGIN),
        Some("sources:\n  github:\n    repos: [acme/edge]\n"),
    );

    let list = list_when_github_is_stale(&rig, &board);

    let stale = github_stale(&list).unwrap();
    assert_eq!(stale.cause, Some(StaleCause::Auth));
    assert!(!stale.quiet, "{stale:?}");
    assert!(stale.reason.contains("gh auth login"), "{}", stale.reason);
    wait_until("a Queue item for github", DEADLINE, || {
        checks(&rig, &board).len() == 1
    });
    assert_eq!(
        checks(&rig, &board)[0].title,
        "Sign in again to check github"
    );
}

#[test]
fn no_node_on_the_login_shells_path_leaves_the_board_open_and_github_stale_with_cause_other() {
    let path = common::SYSTEM_PATH;
    assert!(
        find_on_path("node", path.as_ref()).is_none(),
        "this test needs a PATH with no node, and {path} has one"
    );
    let rig = rig_with("daemon-github", move |options| {
        let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
        fake_gh::install(&root, Gh::SignedOut);
        options.shell = clean_shell_printing(&root, path);
    });
    let board = board(&rig, Some(ORIGIN), None);

    // The board's service starts when the board is first read.
    let _: TaskListResult = rpc(&rig, "task.list", &json!({ "board": board })).unwrap();
    wait_until("a Queue item for github", DEADLINE, || {
        !checks(&rig, &board).is_empty()
    });

    let items = checks(&rig, &board);
    assert_eq!(items[0].title, "github could not be checked");
    let list: TaskListResult = rpc(&rig, "task.list", &json!({ "board": board })).unwrap();
    assert!(
        list.not_started
            .iter()
            .any(|source| source.source == "github"),
        "{:?}",
        list.not_started
    );
    assert_eq!(fake_gh::calls(rig.home()), "");
}

#[test]
fn the_token_is_in_no_output_when_a_request_fails() {
    // A port nothing listens on: the one request of the scope check fails at once, with the token in the header.
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let rig = rig_with_gh(Gh::SignedIn);
    rig.write_user(
        "config.yaml",
        &format!(
            "config:\n  collide/github:\n    account: octocat\n    apiUrl: http://127.0.0.1:{port}\n"
        ),
    );
    let board = board(
        &rig,
        None,
        Some("sources:\n  github:\n    repos: [acme/edge]\n"),
    );

    let list = list_when_github_is_stale(&rig, &board);

    let stale = github_stale(&list).unwrap();
    assert_eq!(stale.cause, Some(StaleCause::Network));
    let calls = fake_gh::calls(rig.home());
    assert!(!calls.is_empty());
    assert!(
        calls
            .lines()
            .all(|line| line == "auth token --user octocat"),
        "{calls}"
    );
    wait_until("a Queue item for github", DEADLINE, || {
        checks(&rig, &board).len() == 1
    });
    let seen = format!(
        "{}\n{}\n{}",
        serde_json::to_string(&list).unwrap(),
        serde_json::to_string(&checks(&rig, &board)).unwrap(),
        fake_gh::calls(rig.home()),
    );
    assert!(!seen.contains(FAKE_TOKEN), "{seen}");
}

#[test]
fn a_github_api_url_that_is_not_github_or_loopback_stops_the_source_with_a_reason() {
    let rig = rig_with_gh(Gh::SignedIn);
    rig.write_user(
        "config.yaml",
        "config:\n  collide/github:\n    apiUrl: https://evil.example.com\n",
    );
    let board = board(&rig, Some(ORIGIN), None);

    wait_until("the github source did not start", DEADLINE, || {
        let list: TaskListResult = rpc(&rig, "task.list", &json!({ "board": board })).unwrap();
        list.not_started
            .iter()
            .any(|source| source.source == "github")
    });

    let list: TaskListResult = rpc(&rig, "task.list", &json!({ "board": board })).unwrap();
    let reason = &list
        .not_started
        .iter()
        .find(|source| source.source == "github")
        .unwrap()
        .reason;
    assert!(reason.contains("apiUrl"), "{reason}");
    assert_eq!(fake_gh::calls(rig.home()), "");
}

#[test]
fn config_get_shows_the_per_user_account_setting_of_the_pack() {
    let rig = rig_with_gh(Gh::SignedOut);
    rig.commit();
    let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let get = |rig: &Rig| {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        run_with(
            rig.daemon.paths(),
            &args(&["get", "collide/github.account"]),
            rig.repo.work(),
            &mut out,
            &mut err,
        );
        String::from_utf8(out).unwrap()
    };

    assert_eq!(get(&rig), "collide/github.account = <not set>  (default)\n");
    rig.write_user(
        "config.yaml",
        "config: { collide/github: { account: octocat } }\n",
    );
    assert_eq!(get(&rig), "collide/github.account = \"octocat\"  (user)\n");
}
