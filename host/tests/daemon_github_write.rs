//! A write on a GitHub issue through the CLI and the daemon (ts-0175-gz; 0.10, GitHub): `collide task <key> setStatus`
//! closes the issue on GitHub and the daemon records the change with the cause `remote` and the CLI's actor; a write
//! on a version that GitHub has moved past is a conflict and exits 4 with no second write; `--checkout` and
//! `--commit` have nothing to act on for a source that holds no checkout, and the CLI says so and exits 2. The
//! provider is the real built-in pack from a built bundle, run by `node`; `gh` is a fake script first on the login
//! shell's `PATH`; the API is a fake on this machine's loopback.
//!
//! Every path is below the test's own root under `/tmp`, which is also the home. Nothing here touches the user's
//! home, keychain or a real daemon, or reaches GitHub; the command runs in this process, not as a `collide` binary.

mod common;

use collide_core::change::ActorKind;
use collide_core::events::EventBody;
use collide_core::owner::TaskListResult;
use collide_core::provider::ChangeCause;
use collide_host::daemon::DaemonOptions;
use collide_host::task_cli::{Command, exit, parse_task};
use collide_host::task_daemon::run_noticing_after;
use common::fake_gh::{self, Gh};
use common::fake_github::{FakeApi, issue};
use common::plan_rig::{EPIC, Rig, list_until, rig_with, task, trust};
use common::{clean_shell_with_path, wait_until};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

const ORIGIN: &str = "https://github.com/acme/edge.git";
const BOARD_YAML: &str = "sources:\n  github:\n    repos: [acme/edge]\n";
const ONE: &str = "github:acme/edge#1";

fn with_fake_gh(options: &mut DaemonOptions) {
    let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
    let dir = fake_gh::install(&root, Gh::SignedIn);
    options.shell = clean_shell_with_path(&root, &dir);
}

/// A trusted board of the checkout `acme/edge` whose github source reads the open issues #1..#3 of `acme/edge` from
/// `api`. The poll is ten minutes apart, so that no poll comes during a test and every change the daemon records is
/// a write's.
fn board(api: &FakeApi) -> (Rig, String) {
    api.state().repos.insert(
        "acme/edge".to_string(),
        (1..=3)
            .map(|n| issue("acme/edge", n, None, "OWNER", false))
            .collect(),
    );
    let rig = rig_with("daemon-github-write", with_fake_gh);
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
        github_keys(list).len() == 3
    });
    (rig, board)
}

fn github_keys(list: &TaskListResult) -> Vec<String> {
    list.tasks
        .iter()
        .map(|task| task.key.clone())
        .filter(|key| key.starts_with("github:"))
        .collect()
}

fn parsed(words: &[&str]) -> Command {
    let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
    parse_task(&words).unwrap_or_else(|error| panic!("{words:?}: {}", error.message))
}

/// `collide task <words>` from the checkout: the exit code, standard output and standard error.
fn cli(rig: &Rig, words: &[&str]) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let cwd = collide_host::os::fs::canonicalize(rig.repo.work()).unwrap();
    let code = run_noticing_after(
        rig.daemon.paths(),
        &parsed(words),
        &cwd,
        &mut out,
        &mut err,
        Duration::from_secs(3600),
    );
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn field(api: &FakeApi, number: u64, name: &str) -> Value {
    let state = api.state();
    state.repos["acme/edge"]
        .iter()
        .find(|issue| issue["number"] == number)
        .unwrap()[name]
        .clone()
}

/// The changes of github tasks the daemon recorded, oldest first: the task, its cause and the kind of actor.
fn changes(rig: &Rig) -> Vec<(String, ChangeCause, ActorKind)> {
    rig.daemon
        .events_since(0)
        .unwrap()
        .into_iter()
        .filter_map(|event| match event.body {
            EventBody::TaskChanged { task, .. } if task.key.starts_with("github:") => {
                Some((task.key, task.cause, event.actor.kind))
            }
            _ => None,
        })
        .filter(|(_, cause, _)| *cause != ChangeCause::Startup)
        .collect()
}

#[test]
fn set_status_through_the_cli_closes_the_issue_and_the_event_is_a_remote_change_by_the_cli() {
    let api = FakeApi::start();
    let (rig, _) = board(&api);

    let (code, out, err) = cli(&rig, &[ONE, "setStatus", "closed"]);

    assert_eq!(code, exit::OK, "{out}{err}");
    assert_eq!(field(&api, 1, "state"), "closed");
    assert_eq!(field(&api, 1, "state_reason"), "completed");
    assert_eq!(api.state().writes(), ["PATCH /repos/acme/edge/issues/1"]);
    wait_until("the change is recorded", Duration::from_secs(30), || {
        !changes(&rig).is_empty()
    });
    assert_eq!(
        changes(&rig),
        [(ONE.to_string(), ChangeCause::Remote, ActorKind::Person)]
    );
}

#[test]
fn a_second_write_on_a_version_github_has_moved_past_is_a_conflict_that_exits_4_and_writes_nothing()
{
    let api = FakeApi::start();
    let (rig, _) = board(&api);
    let (code, out, err) = cli(&rig, &[ONE, "setStatus", "closed"]);
    assert_eq!(code, exit::OK, "{out}{err}");
    // Someone edits the issue on GitHub after the command has read it and before the pack looks again.
    api.state().edit_after_next_read = true;

    let (code, out, err) = cli(&rig, &[ONE, "setStatus", "not_planned"]);

    assert_eq!(code, exit::CONFLICT, "{out}{err}");
    assert!(err.contains("conflict"), "{err}");
    assert_eq!(field(&api, 1, "state_reason"), "completed");
    assert_eq!(
        api.state().writes(),
        ["PATCH /repos/acme/edge/issues/1"],
        "the conflict wrote nothing"
    );
}

#[test]
fn checkout_and_commit_are_refused_for_an_issue_with_exit_2_and_nothing_is_written() {
    let api = FakeApi::start();
    let (rig, _) = board(&api);
    let checkout = collide_host::os::fs::canonicalize(rig.repo.work()).unwrap();
    let checkout = checkout.to_str().unwrap();

    for extra in [["--commit"], ["--checkout"]] {
        let mut words = vec![ONE, "setStatus", "closed", extra[0]];
        if extra[0] == "--checkout" {
            words.push(checkout);
        }
        let (code, out, err) = cli(&rig, &words);

        assert_eq!(code, exit::USAGE, "{words:?}: {out}{err}");
        assert!(
            err.contains("--checkout and --commit do not apply to github:acme/edge#1"),
            "{err}"
        );
    }
    assert_eq!(field(&api, 1, "state"), "open");
    assert_eq!(api.state().count("PATCH"), 0);
}
