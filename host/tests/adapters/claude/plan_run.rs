//! A quick run on a task of the board's plan, from its start to its accept (ts-0485-sv). The provider is the real
//! built-in `collide/plan` pack from a built bundle, run by `node`: unlike the scratch source and the fake provider, it
//! refuses a status write that does not name the version of the file it changes. The other tests of quick runs use
//! scratch tasks. Every path is below the test's own root, and `claude` is fake Claude.

use super::accept::{Reviewed, adds, commit_file, reviewed_in};
use super::common::plan_rig::{EPIC, task as task_file};
use super::common::{TempRoot, bundle, find_on_path};
use super::file_run::{Fixture, Setup};
use super::quick_run::{call, git_out, open, report_with, task};
use collide_core::item::Category;
use collide_core::owner::{
    BoardTrustParams, BoardTrustResult, BoardTrustReviewParams, BoardTrustReviewResult,
    QueueAnswerResult, TrustState,
};
use std::fs;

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

#[test]
fn a_plan_task_runs_to_review_and_its_accept_marks_it_done() {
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

    let mut run: Reviewed = reviewed_in((fx, board, format!("plan:{TASK}")));
    let at_review = task(&mut run.fx, &run.board, &run.key).state.category;
    assert_eq!(at_review, Category::Review);

    let answer = run.accept();
    assert!(
        !matches!(answer, QueueAnswerResult::Refused { .. }),
        "{answer:?}"
    );
    let done = task(&mut run.fx, &run.board, &run.key).state.category;
    assert_eq!(done, Category::Done);
    assert!(repo.join("added.txt").is_file(), "the work was merged");
}
