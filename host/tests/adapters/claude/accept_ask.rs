//! What the Desk starts and what it asks to be accepted (ts-0461-sr): the run it starts says so, and an accept it asks
//! for waits for a click in the app. The test's own process stands for each caller in turn.

use super::accept::{Reviewed, adds, reviewed_in};
use super::common::{StopsAtThisTest, TempRoot};
use super::file_run::{Fixture, Setup};
use super::quick_run::{answer, git_out, quick_in, report_with, rpc_error, run_get, wait_item};
use collide_core::owner::{QueueAnswer, QueueAnswerResult, QueueItem, QueueKind, code};
use collide_host::auth::ProcessTree;
use collide_host::owner_client::OwnerClient;
use collide_host::store::Store;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

const CLI: u8 = 0;
const DESK: u8 = 1;
const APP: u8 = 2;

struct Callers {
    inner: StopsAtThisTest,
    now: Arc<AtomicU8>,
}

impl Callers {
    fn is(&self, pid: u32, who: u8) -> bool {
        pid == std::process::id() && self.now.load(Ordering::SeqCst) == who
    }
}

impl ProcessTree for Callers {
    fn parent(&self, pid: u32) -> Option<u32> {
        self.inner.parent(pid)
    }
    fn run_marker(&self, pid: u32) -> Option<String> {
        self.inner.run_marker(pid)
    }
    fn is_desk(&self, pid: u32) -> bool {
        self.is(pid, DESK)
    }
    fn is_app(&self, pid: u32) -> bool {
        self.is(pid, APP)
    }
}

/// A run `starter` started, ended and waiting for its review.
fn run_from(root: &TempRoot, starter: u8) -> (Reviewed, Arc<AtomicU8>) {
    let now = Arc::new(AtomicU8::new(starter));
    let setup = Setup {
        process_tree: Some(Arc::new(Callers {
            inner: StopsAtThisTest::new(),
            now: now.clone(),
        })),
        ..Setup::default()
    };
    let steps = adds("made.txt");
    let run = reviewed_in(quick_in(Fixture::new(&report_with(root, &steps), setup)));
    (run, now)
}

/// Goes on as `who`, over a connection of its own: the daemon settles who calls when a client connects.
fn act_as(run: &mut Reviewed, now: &AtomicU8, who: u8) {
    now.store(who, Ordering::SeqCst);
    run.fx.client = OwnerClient::connect(&run.fx.paths(), "accept-ask-test").expect("connects");
}

/// The confirmation `run` waits with, asked for by the Desk.
fn asked(run: &mut Reviewed, now: &AtomicU8) -> QueueItem {
    act_as(run, now, DESK);
    let id = run.run.clone();
    let _: Value = run
        .fx
        .client
        .call(
            "run.ask_accept",
            &json!({"run": id}),
            Some(Duration::from_secs(10)),
        )
        .unwrap();
    wait_item(&mut run.fx, &id, QueueKind::Confirmation)
}

fn merged(run: &Reviewed) -> bool {
    run.fx.repo.join("made.txt").is_file()
}

fn waiting(run: &mut Reviewed) -> Vec<QueueKind> {
    let id = run.run.clone();
    run.fx
        .queue(&id)
        .into_iter()
        .map(|item| item.kind)
        .collect()
}

#[test]
fn a_run_says_whether_the_desk_started_it() {
    let root = TempRoot::new();
    for (starter, from_desk) in [(DESK, true), (CLI, false)] {
        let (mut run, _) = run_from(&root, starter);
        let id = run.run.clone();
        assert_eq!(run_get(&mut run.fx, &id).summary.from_desk, from_desk);
    }
}

#[test]
fn an_accept_the_desk_asks_for_names_the_run_and_merges_only_on_the_click() {
    let root = TempRoot::new();
    let (mut run, now) = run_from(&root, DESK);
    let ask = asked(&mut run, &now);
    assert!(ask.title.contains(&run.run), "{}", ask.title);
    assert!(ask.title.contains(&run.key), "{}", ask.title);
    assert!(!merged(&run));

    for caller in [DESK, CLI] {
        act_as(&mut run, &now, caller);
        let error = rpc_error(
            &mut run.fx,
            "queue.answer",
            &json!({"item": ask.id, "answer": {"type": "accept"}}),
        );
        assert_eq!(error.0, code::NOT_PERMITTED, "caller {caller}");
        assert!(!merged(&run), "caller {caller}");
    }

    act_as(&mut run, &now, APP);
    let result = answer(&mut run.fx, &ask, QueueAnswer::Accept {});
    assert!(
        matches!(result, QueueAnswerResult::Merged { .. }),
        "{result:?}"
    );
    assert!(merged(&run));
    assert_eq!(waiting(&mut run), []);
}

#[test]
fn a_dismissed_ask_leaves_the_review() {
    let root = TempRoot::new();
    let (mut run, now) = run_from(&root, CLI);
    let ask = asked(&mut run, &now);
    act_as(&mut run, &now, APP);
    answer(&mut run.fx, &ask, QueueAnswer::Dismiss {});
    assert_eq!(waiting(&mut run), [QueueKind::Review]);
    assert!(!merged(&run));
}

#[test]
fn an_ask_goes_when_the_run_is_decided_on_its_own_review() {
    let root = TempRoot::new();
    let (mut run, now) = run_from(&root, CLI);
    asked(&mut run, &now);
    act_as(&mut run, &now, APP);
    run.accept();
    assert_eq!(waiting(&mut run), []);
}

#[test]
fn an_ask_for_a_run_that_ended_elsewhere_since_is_refused_and_goes() {
    let root = TempRoot::new();
    let (mut run, now) = run_from(&root, CLI);
    let ask = asked(&mut run, &now);
    let store = Store::open(&run.fx.paths().store_dir).unwrap();
    let kept = json!({"accept_run": run.run, "head": "0".repeat(40)});
    store
        .set_queue_item_with_payload(
            &ask.id,
            Some(&run.run),
            &serde_json::to_string(&ask).unwrap(),
            &kept.to_string(),
        )
        .unwrap();
    act_as(&mut run, &now, APP);
    let result = answer(&mut run.fx, &ask, QueueAnswer::Accept {});
    let QueueAnswerResult::Refused { message } = result else {
        panic!("{result:?}");
    };
    assert!(
        message.contains("changed after this was asked"),
        "{message}"
    );
    assert!(!merged(&run));
    assert_eq!(waiting(&mut run), [QueueKind::Review]);
}

#[test]
fn an_ask_whose_branch_moved_is_refused() {
    let root = TempRoot::new();
    let (mut run, now) = run_from(&root, CLI);
    let ask = asked(&mut run, &now);
    let worktree = run.fx.workspace_dir(&run.run);
    git_out(&worktree, &["commit", "-q", "--allow-empty", "-m", "later"]);
    act_as(&mut run, &now, APP);
    let result = answer(&mut run.fx, &ask, QueueAnswer::Accept {});
    assert!(
        matches!(result, QueueAnswerResult::Refused { .. }),
        "{result:?}"
    );
    assert!(!merged(&run));
}

#[test]
fn a_run_with_no_review_has_nothing_to_accept() {
    let root = TempRoot::new();
    let (mut run, now) = run_from(&root, CLI);
    act_as(&mut run, &now, APP);
    run.accept();
    act_as(&mut run, &now, DESK);
    let id = run.run.clone();
    let error = rpc_error(&mut run.fx, "run.ask_accept", &json!({"run": id}));
    assert_eq!(error.0, code::CONFLICT);
}
