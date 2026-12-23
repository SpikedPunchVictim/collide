//! A quick run on a task of the board's plan, from its start to its accept (ts-0485-sv). The provider is the real
//! built-in `collide/plan` pack from a built bundle, run by `node`: unlike the scratch source and the fake provider, it
//! refuses a status write that does not name the version of the file it changes. The other tests of quick runs use
//! scratch tasks. Every path is below the test's own root, and `claude` is fake Claude.

use super::accept::{Reviewed, adds, commit_file, reviewed_in, status};
use super::common::plan_rig::{DEADLINE, EPIC, task as task_file};
use super::common::{TempRoot, bundle, find_on_path, wait_until};
use super::file_run::{Fixture, Setup};
use super::quick_run::{answer, call, git_out, open, report_with};
use collide_core::item::Category;
use collide_core::owner::{
    BoardTrustParams, BoardTrustResult, BoardTrustReviewParams, BoardTrustReviewResult,
    QueueAnswer, QueueAnswerResult, QueueListParams, QueueListResult, TrustState,
};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const EPIC_DIR: &str = ".collide/planning/epics/ep-001-aa-alpha";
const TASK: &str = "ts-0001-aa";

fn trust(fx: &mut Fixture, board: &str) {
    let review: BoardTrustReviewResult = call(
        fx,
        "board.trust_review",
        &BoardTrustReviewParams {
            board: board.to_string(),
            line: "main".to_string(),
        },
    );
    let (TrustState::Trusted { hash } | TrustState::Untrusted { hash }) = review.trust;
    let _: BoardTrustResult = call(
        fx,
        "board.trust",
        &BoardTrustParams {
            board: board.to_string(),
            line: "main".to_string(),
            hash,
            hosts: Vec::new(),
            dev_folders: Vec::new(),
        },
    );
}

/// A run on the plan's task, at its `Review` item, and the task's file.
struct Planned {
    run: Reviewed,
    file: String,
    _root: TempRoot,
    _bundle: Box<dyn std::any::Any>,
}

fn planned() -> Planned {
    let root = TempRoot::new();
    let built = bundle("plan-run-packs");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let node = find_on_path("node", &path).expect("this test needs `node` on its PATH");
    let mut fx = Fixture::new(
        &report_with(&root, &adds("added.txt")),
        Setup {
            profile: format!("export PATH=\"$PATH:{}\"", node.parent().unwrap().display()),
            bundle: Some(built.0.clone()),
            ..Setup::default()
        },
    );
    let repo = fx.repo.clone();
    git_out(&repo, &["config", "user.name", "test"]);
    git_out(&repo, &["config", "user.email", "test@example.invalid"]);
    fs::create_dir_all(repo.join(EPIC_DIR).join("tasks")).unwrap();
    fs::write(repo.join(EPIC_DIR).join("epic.md"), EPIC).unwrap();
    let file = format!("{EPIC_DIR}/tasks/{TASK}-made-up-item.md");
    commit_file(&repo, &file, &task_file(TASK), "Add the plan");
    let board = open(&mut fx, &repo);
    trust(&mut fx, &board);

    let run: Reviewed = reviewed_in((fx, board, format!("plan:{TASK}")));

    Planned {
        run,
        file,
        _root: root,
        _bundle: Box::new(built),
    }
}

impl Planned {
    fn category(&mut self) -> Category {
        self.run.category()
    }

    fn repo(&self) -> PathBuf {
        self.run.fx.repo.clone()
    }

    /// Makes git run `script` in the checkout once accept has merged, before the task is moved.
    fn after_merge(&self, script: &str) {
        let hook = self.repo().join(".git/hooks/post-merge");
        fs::write(&hook, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn accept(&mut self) {
        let answer = self.run.accept();
        assert!(
            !matches!(answer, QueueAnswerResult::Refused { .. }),
            "{answer:?}"
        );
    }

    fn assert_marked_done(&mut self) {
        let repo = self.repo();
        assert_eq!(self.category(), Category::Done);
        assert_eq!(
            git_out(&repo, &["log", "-n", "1", "--format=%s"]),
            format!("Mark plan:{TASK} done (run {})", self.run.run)
        );
        assert_eq!(
            git_out(&repo, &["show", "--name-only", "--format=", "HEAD"]),
            self.file
        );
    }
}

#[test]
fn a_plan_task_runs_to_review_and_its_accept_commits_only_what_done_wrote() {
    let mut planned = planned();
    assert_eq!(planned.category(), Category::Review);
    let repo = planned.repo();
    fs::write(repo.join(EPIC_DIR).join("notes.md"), "mine\n").unwrap();

    planned.accept();

    assert!(repo.join("added.txt").is_file(), "the work was merged");
    planned.assert_marked_done();
    assert_eq!(status(&repo), format!("?? {EPIC_DIR}/notes.md"));
}

#[test]
fn a_root_busy_after_the_merge_holds_the_done_write_and_its_commit_in_the_queue() {
    let mut planned = planned();
    let repo = planned.repo();
    fs::write(repo.join("notes.txt"), "mine\n").unwrap();
    // Not MERGE_HEAD: git removes that one itself as the merge ends.
    planned.after_merge("mkdir \"$(git rev-parse --git-path rebase-merge)\"");

    planned.accept();

    assert_eq!(planned.category(), Category::Review);
    let waiting: QueueListResult = call(
        &mut planned.run.fx,
        "queue.list",
        &QueueListParams {
            board: None,
            run: None,
            kinds: vec![],
        },
    );
    let item = waiting.items.first().expect("the write waits").clone();
    assert!(
        item.title.contains("a rebase is in progress"),
        "{}",
        item.title
    );

    fs::remove_dir(repo.join(".git/rebase-merge")).unwrap();
    answer(&mut planned.run.fx, &item, QueueAnswer::Retry {});
    wait_until("the task is committed as done", DEADLINE, || {
        git_out(&repo, &["log", "-n", "1", "--format=%s"]).starts_with("Mark ")
    });
    planned.assert_marked_done();
    assert_eq!(status(&repo), "?? notes.txt");
}

#[test]
fn a_root_off_its_ref_after_the_merge_is_not_written() {
    let mut planned = planned();
    let repo = planned.repo();
    planned.after_merge("git switch -q -c elsewhere");
    let file = repo.join(&planned.file);
    // The run's own moves (active, then review) are in the file already, not committed.
    let before = (status(&repo), fs::read_to_string(&file).unwrap());

    planned.accept();

    assert_eq!(planned.category(), Category::Review);
    assert_eq!((status(&repo), fs::read_to_string(&file).unwrap()), before);
    assert_eq!(
        git_out(&repo, &["log", "-n", "1", "--format=%s"]),
        "Add added.txt"
    );
}
