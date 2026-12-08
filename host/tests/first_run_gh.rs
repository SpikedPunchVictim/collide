//! The first-run check for `gh` in the daemon (ts-0289-fe; 0.11, First run works with no pack and no tasks):
//! `board.open` and `board.checks` answer `gh_logged_in` only for a folder that has GitHub to read (an `origin` on
//! github.com, or repos in `board.yaml`), and run `gh auth status` for it in the captured base environment. The check
//! is optional: it never stops a board, and it names the fix.
//!
//! The `gh` the daemon finds is a fake script in the test's own `fake-gh-bin` folder, which the test's login shell
//! prints as the only folder on the `PATH` besides `/usr/bin:/bin` (no real `gh` is there). The signed-in fake prints a
//! made-up token on stdout: every answer and the daemon's log are checked for it. Every path is below the test's root
//! under `/tmp`, which is also the home. Git runs with no configuration of the user's.

mod common;

use collide_core::owner::{
    BoardChecksParams, BoardChecksResult, BoardListParams, BoardListResult, BoardOpenParams,
    BoardOpenResult, CheckId, FirstRunCheck,
};
use collide_host::first_run::GhAuthStatus;
use common::config_fixture::{CapturedLog, Fixture};
use common::fake_gh::{self, FAKE_TOKEN, Gh};
use common::{clean_shell_printing, write_executable};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const ORIGIN: &str = "https://github.com/acme/shop.git";
const REPOS: &str = "sources:\n  github:\n    repos:\n      - acme/ledger\n";

/// A fixture whose login shell prints `<fake gh folder>:/usr/bin:/bin` as the `PATH`, with the real probe (`gh auth
/// status`) given to the daemon. `origin` is set as the checkout's `origin` remote, and `board_yaml` written and
/// committed, when they are given.
fn fixture(
    mode: Option<Gh>,
    origin: Option<&str>,
    board_yaml: Option<&str>,
) -> (Fixture, CapturedLog) {
    let log = CapturedLog::default();
    let kept = log.clone();
    let fixture = Fixture::with_options(move |options| {
        let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
        let dir = match mode {
            Some(mode) => fake_gh::install(&root, mode),
            None => fake_gh::folder(&root),
        };
        options.shell = clean_shell_printing(&root, &format!("{}:/usr/bin:/bin", dir.display()));
        options.gh_login = Arc::new(GhAuthStatus);
        options.log = Box::new(kept);
    });
    if let Some(url) = origin {
        fixture.repo.git(&["remote", "add", "origin", url]);
    }
    if let Some(yaml) = board_yaml {
        fixture.write(".collide/board.yaml", yaml);
        fixture.commit();
    }
    (fixture, log)
}

fn folder(fixture: &Fixture) -> String {
    fs::canonicalize(fixture.repo.work())
        .unwrap()
        .to_str()
        .unwrap()
        .to_string()
}

fn checks(fixture: &Fixture) -> Vec<FirstRunCheck> {
    let result: BoardChecksResult = fixture
        .client()
        .call(
            "board.checks",
            &BoardChecksParams {
                root: folder(fixture),
            },
            Some(Duration::from_secs(120)),
        )
        .expect("board.checks answers");
    result.checks
}

fn open(fixture: &Fixture) -> BoardOpenResult {
    fixture
        .client()
        .call(
            "board.open",
            &BoardOpenParams {
                root: folder(fixture),
                init_git: false,
            },
            Some(Duration::from_secs(120)),
        )
        .expect("board.open answers")
}

fn gh_check(checks: &[FirstRunCheck]) -> Option<&FirstRunCheck> {
    checks.iter().find(|check| check.id == CheckId::GhLoggedIn)
}

#[test]
fn signed_in_the_check_passes_and_is_optional() {
    let (fixture, _) = fixture(Some(Gh::SignedIn), Some(ORIGIN), None);

    let checks = checks(&fixture);

    let check = gh_check(&checks).expect("a folder with a GitHub origin has the check");
    assert!(
        check.ok && !check.required && !check.could_not_check,
        "{check:?}"
    );
    assert!(check.message.contains("acme/shop"), "{}", check.message);
    assert_eq!(check.copy, None);
}

#[test]
fn signed_out_the_check_fails_with_the_fix_and_a_copy_command() {
    let (fixture, _) = fixture(Some(Gh::SignedOut), Some(ORIGIN), None);

    let checks = checks(&fixture);

    let check = gh_check(&checks).expect("a folder with a GitHub origin has the check");
    assert!(
        !check.ok && !check.required && !check.could_not_check,
        "{check:?}"
    );
    assert!(
        check.message.contains("`gh auth login`"),
        "{}",
        check.message
    );
    assert_eq!(check.copy.as_deref(), Some("gh auth login"));
}

#[test]
fn the_check_runs_gh_auth_status_and_nothing_else() {
    let (fixture, _) = fixture(Some(Gh::SignedIn), Some(ORIGIN), None);

    checks(&fixture);

    let calls = fake_gh::calls(fixture.home());
    assert_eq!(calls.lines().count(), 1, "{calls}");
    assert!(calls.starts_with("auth status"), "{calls}");
}

#[test]
fn board_open_answers_the_check_beside_the_others() {
    let (fixture, _) = fixture(Some(Gh::SignedOut), Some(ORIGIN), None);

    let opened = open(&fixture);

    let ids: Vec<CheckId> = opened.checks.iter().map(|check| check.id).collect();
    assert_eq!(ids.first(), Some(&CheckId::GitRepo), "{ids:?}");
    assert_eq!(ids.last(), Some(&CheckId::GhLoggedIn), "{ids:?}");
    assert!(!gh_check(&opened.checks).unwrap().ok);
}

#[test]
fn board_open_names_the_github_repository_of_the_origin() {
    let (fixture, _) = fixture(Some(Gh::SignedIn), Some(ORIGIN), None);

    let opened = open(&fixture);

    let board = opened.board.expect("the folder is a board");
    assert_eq!(board.github_origin.as_deref(), Some("acme/shop"));
}

#[test]
fn board_open_names_no_repository_for_an_origin_that_is_not_on_github() {
    let (fixture, _) = fixture(
        Some(Gh::SignedIn),
        Some("https://example.com/acme/shop.git"),
        None,
    );

    let opened = open(&fixture);

    assert_eq!(opened.board.expect("a board").github_origin, None);
}

#[test]
fn board_open_names_no_repository_for_a_folder_with_no_origin() {
    let (fixture, _) = fixture(Some(Gh::SignedIn), None, Some(REPOS));

    let opened = open(&fixture);

    assert_eq!(opened.board.expect("a board").github_origin, None);
}

#[test]
fn board_list_reads_no_origin_of_a_board_no_source_has_asked_for() {
    let (fixture, _) = fixture(Some(Gh::SignedIn), Some(ORIGIN), None);
    open(&fixture);

    let listed: BoardListResult = fixture
        .client()
        .call(
            "board.list",
            &BoardListParams {},
            Some(Duration::from_secs(120)),
        )
        .expect("board.list answers");

    assert_eq!(listed.boards.len(), 1);
    assert_eq!(listed.boards[0].github_origin, None);
}

#[test]
fn repos_in_board_yaml_give_the_check_with_no_origin() {
    let (fixture, _) = fixture(Some(Gh::SignedIn), None, Some(REPOS));

    let checks = checks(&fixture);

    let check = gh_check(&checks).expect("a board that names repos has the check");
    assert!(check.ok, "{check:?}");
    assert!(check.message.contains("acme/ledger"), "{}", check.message);
}

#[test]
fn a_folder_with_no_origin_and_no_repos_has_no_check_and_runs_no_gh() {
    let (fixture, _) = fixture(Some(Gh::SignedOut), None, None);

    let checks = checks(&fixture);
    let opened = open(&fixture);

    assert!(gh_check(&checks).is_none(), "{checks:?}");
    assert!(gh_check(&opened.checks).is_none(), "{:?}", opened.checks);
    assert_eq!(fake_gh::calls(fixture.home()), "");
}

#[test]
fn an_origin_that_is_not_on_github_has_no_check_and_runs_no_gh() {
    let (fixture, _) = fixture(
        Some(Gh::SignedOut),
        Some("https://example.com/acme/shop.git"),
        None,
    );

    let checks = checks(&fixture);

    assert!(gh_check(&checks).is_none(), "{checks:?}");
    assert_eq!(fake_gh::calls(fixture.home()), "");
}

#[test]
fn a_board_yaml_with_no_repos_and_no_origin_has_no_check() {
    let (fixture, _) = fixture(Some(Gh::SignedOut), None, Some("packs: []\n"));

    let checks = checks(&fixture);

    assert!(gh_check(&checks).is_none(), "{checks:?}");
    assert_eq!(fake_gh::calls(fixture.home()), "");
}

#[test]
fn the_token_gh_prints_is_in_no_answer_and_not_in_the_log() {
    let (fixture, log) = fixture(Some(Gh::SignedIn), Some(ORIGIN), None);

    let checked = checks(&fixture);
    let opened = open(&fixture);

    let answers = format!(
        "{}{}",
        serde_json::to_string(&checked).unwrap(),
        serde_json::to_string(&opened).unwrap()
    );
    assert!(!answers.contains(FAKE_TOKEN), "{answers}");
    assert!(!log.text().contains(FAKE_TOKEN), "{}", log.text());
    assert!(!fake_gh::calls(fixture.home()).contains(FAKE_TOKEN));
}

#[test]
fn a_gh_that_cannot_answer_is_could_not_check_and_not_a_failure() {
    let (fixture, _) = fixture(Some(Gh::SignedIn), Some(ORIGIN), None);
    write_executable(
        &fake_gh::folder(fixture.home()).join("gh"),
        "#!/bin/sh\necho 'something odd' >&2\nexit 2\n",
    );

    let checks = checks(&fixture);

    let check = gh_check(&checks).expect("the check is there");
    assert!(
        check.ok && check.could_not_check && !check.required,
        "{check:?}"
    );
    assert!(
        !check.message.contains("something odd"),
        "{}",
        check.message
    );
}

#[test]
fn no_gh_on_the_path_fails_the_check_and_says_to_install_it() {
    let (fixture, _) = fixture(None, Some(ORIGIN), None);

    let checks = checks(&fixture);

    let check = gh_check(&checks).expect("the check is there");
    assert!(
        !check.ok && !check.required && !check.could_not_check,
        "{check:?}"
    );
    assert!(check.message.contains("not installed"), "{}", check.message);
    assert!(
        check.message.contains("`gh auth login`"),
        "{}",
        check.message
    );
}

#[test]
fn a_daemon_given_no_probe_never_runs_gh() {
    let fixture = Fixture::with_options(|options| {
        let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
        let dir = fake_gh::install(&root, Gh::SignedIn);
        options.shell = clean_shell_printing(&root, &format!("{}:/usr/bin:/bin", dir.display()));
    });
    fixture.repo.git(&["remote", "add", "origin", ORIGIN]);

    let checks = checks(&fixture);

    let check = gh_check(&checks).expect("the check is there");
    assert!(check.ok && check.could_not_check, "{check:?}");
    assert_eq!(fake_gh::calls(fixture.home()), "");
}

#[test]
fn board_checks_opens_no_board_and_writes_nothing_for_a_github_folder() {
    let (fixture, _) = fixture(Some(Gh::SignedOut), Some(ORIGIN), None);
    // The first call settles what the daemon itself makes on first use, so the next one is compared with it.
    checks(&fixture);
    let before = tree_of(fixture.home());

    checks(&fixture);

    let boards: BoardListResult = fixture
        .client()
        .call(
            "board.list",
            &BoardListParams {},
            Some(Duration::from_secs(30)),
        )
        .unwrap();
    assert!(boards.boards.is_empty(), "{:?}", boards.boards);
    assert_eq!(tree_of(fixture.home()), before);
}

/// Every path below `dir`, relative to it, but SQLite's side files and the fake `gh`'s own log.
fn tree_of(dir: &Path) -> BTreeSet<String> {
    fn walk(base: &Path, dir: &Path, found: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.strip_prefix(base).unwrap().display().to_string();
            if ["-wal", "-shm", "-journal"]
                .iter()
                .any(|side| name.ends_with(side))
                || name == "fake-gh-calls.log"
            {
                continue;
            }
            found.insert(name);
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                walk(base, &path, found);
            }
        }
    }
    let mut found = BTreeSet::new();
    walk(dir, dir, &mut found);
    found
}
