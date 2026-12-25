//! What a source says of a worktree that accept or discard removed (ts-0551-gc): nothing failed and nobody can act on
//! it, so it is no `source_check` in the Queue. A worktree that something else removed is still reported. The source is
//! the scripted one of `corpus_pack_provider.mjs`, which says what a test tells it to.

use super::accept::{Reviewed, adds, reviewed_in};
use super::common::{TempRoot, wait_until};
use super::divergence_run::files_board;
use super::quick_run::{answer, call, create};
use collide_core::owner::{
    QueueAnswer, QueueAnswerResult, QueueItem, QueueKind, QueueListParams, QueueListResult,
};
use serde_json::json;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(30);
/// No look comes by itself, so what a notice raised stays to be seen.
const NO_LOOK: Duration = Duration::from_secs(3600);
/// How long a test looks for an item that must not come.
const WINDOW: Duration = Duration::from_millis(1000);

/// A run at its review on a board of the scripted source.
fn reviewed(root: &TempRoot, watch: bool, recheck: Duration) -> Reviewed {
    let (mut fx, board) = files_board(root, &adds("added.txt"), watch, recheck);
    let key = create(&mut fx, &board, "Rename the widget");
    reviewed_in((fx, board, key))
}

impl Reviewed {
    fn data(&self) -> PathBuf {
        self.fx
            .root
            .join("data/pack-data")
            .join(&self.board)
            .join("quay")
    }

    fn worktree(&self) -> String {
        collide_host::os::fs::canonicalize(self.fx.workspace_dir(&self.run))
            .unwrap()
            .display()
            .to_string()
    }

    /// The provider says that it could not read `checkout`.
    fn cannot_read(&self, checkout: &str) {
        let params =
            json!({ "reason": format!("{checkout} could not be read"), "checkout": checkout });
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.data().join("notify.jsonl"))
            .unwrap();
        writeln!(
            file,
            "{}",
            json!({ "method": "source.stale", "params": params })
        )
        .unwrap();
    }

    fn source_checks(&mut self) -> Vec<QueueItem> {
        let found: QueueListResult = call(
            &mut self.fx,
            "queue.list",
            &QueueListParams {
                board: None,
                run: None,
                kinds: vec![QueueKind::SourceCheck],
            },
        );
        found.items
    }

    fn assert_no_source_check(&mut self) {
        let until = Instant::now() + WINDOW;
        while Instant::now() < until {
            assert_eq!(self.source_checks(), []);
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn wait_source_check(&mut self) {
        wait_until("the source check is in the Queue", DEADLINE, || {
            !self.source_checks().is_empty()
        });
    }
}

#[test]
fn a_source_that_cannot_read_an_accepted_runs_worktree_is_not_reported_and_another_folder_is() {
    let root = TempRoot::new();
    let mut run = reviewed(&root, true, NO_LOOK);
    let worktree = run.worktree();
    assert!(!matches!(run.accept(), QueueAnswerResult::Refused { .. }));

    run.cannot_read(&worktree);
    run.assert_no_source_check();

    run.cannot_read("/a/worktree/removed/by/hand");
    run.wait_source_check();
}

#[test]
fn a_source_that_cannot_read_a_discarded_runs_worktree_is_not_reported() {
    let root = TempRoot::new();
    let mut run = reviewed(&root, true, NO_LOOK);
    let worktree = run.worktree();
    let answered = answer(&mut run.fx, &run.item, QueueAnswer::Discard {});
    assert_eq!(answered, QueueAnswerResult::Done {});

    run.cannot_read(&worktree);
    run.assert_no_source_check();
}

#[test]
fn a_source_that_cannot_read_a_runs_worktree_before_its_review_is_answered_is_reported() {
    let root = TempRoot::new();
    let mut run = reviewed(&root, true, NO_LOOK);
    let worktree = run.worktree();

    run.cannot_read(&worktree);
    run.wait_source_check();
}

#[test]
fn a_worktree_removed_while_a_source_lists_it_is_not_reported() {
    let root = TempRoot::new();
    // Each look lists every checkout again. A mark would stay until the next one, which is longer than the window.
    let mut run = reviewed(&root, false, Duration::from_secs(2));
    let data = run.data();
    let listed = format!("list {} ", run.worktree());
    let calls = data.join("calls.log");
    wait_until("the worktree is listed", DEADLINE, || {
        fs::read_to_string(&calls).unwrap().contains(&listed)
    });
    let _ = fs::remove_file(data.join("holding"));
    fs::write(data.join("hold-list"), "").unwrap();
    wait_until("a list is held", DEADLINE, || data.join("holding").exists());

    assert!(!matches!(run.accept(), QueueAnswerResult::Refused { .. }));
    fs::write(data.join("fail-list"), &run.run).unwrap();
    fs::remove_file(data.join("hold-list")).unwrap();

    run.assert_no_source_check();
}
