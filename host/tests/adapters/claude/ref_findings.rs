//! A run that moves a ref of the main checkout other than its own branch ends with a finding on its record and a
//! `guard.decision` of the harness (ts-0258-ue; Stage 3e, "The snapshot's sandbox settings"). Claude's sandbox cannot
//! narrow a linked worktree's writes to the run's own ref, so fake Claude moves the ref directly, as a contained
//! agent's Bash could. Each test has a daemon of its own under a temp root (`Fixture`): git reads no configuration and
//! every command the test runs clears its environment.

use super::common::{TempRoot, wait_until};
use super::file_run::{Fixture, Setup, recording_with};
use super::quick_run::{
    PROMPT, answer, create, git_out, quick, record_of, report_with, started, wait_item, wait_state,
    write_file,
};
use collide_core::events::{GuardLayer, GuardScope, GuardVerdict};
use collide_core::owner::{AnswerKind, QueueAnswer, QueueAnswerResult, QueueKind, RefFinding};
use collide_core::state::{PhaseState, RunState};
use serde_json::{Value, json};
use std::fs;
use std::time::Duration;

/// What the agent does to make its own commit.
fn commits() -> Vec<Value> {
    vec![
        write_file("src/a.rs", "fn a() {}\n"),
        json!({"git_commit": "Add the piece"}),
    ]
}

/// The agent moves `main` to its own commit, which its sandbox lets it do.
fn moves_main() -> Vec<Value> {
    let mut steps = commits();
    steps.push(json!({"git": ["update-ref", "refs/heads/main", "HEAD"]}));
    steps
}

fn ended(state: &RunState) -> bool {
    matches!(
        state,
        RunState::Ended { .. } | RunState::Failed {} | RunState::Stopped {}
    )
}

#[test]
fn a_run_that_moves_main_ends_with_the_finding_on_its_record_and_a_decision_of_the_harness() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &moves_main());
    let start_commit = git_out(&fx.repo, &["rev-parse", "HEAD"]);
    let run = started(&mut fx, &board, &key);
    let review = wait_item(&mut fx, &run, QueueKind::Review);
    wait_state(&mut fx, &run, ended);

    let moved_to = git_out(&fx.repo, &["rev-parse", "refs/heads/main"]);
    assert_ne!(moved_to, start_commit);
    let record = record_of(&mut fx, &run);
    assert_eq!(
        record.ref_findings,
        [RefFinding::Moved {
            name: "refs/heads/main".to_string(),
            before: start_commit,
            after: moved_to,
            checked_out: true,
        }]
    );
    let decision = record
        .decisions
        .iter()
        .find(|decision| decision.layer == GuardLayer::Harness)
        .expect("the finding is a decision of the harness");
    assert_eq!(decision.verdict, GuardVerdict::Deny);
    assert_eq!(decision.rule.as_deref(), Some("moved branch main"));
    assert_eq!(decision.scope, GuardScope::Run);
    // Accept is still there: the finding flags it and does not remove it.
    assert!(review.answers.contains(&AnswerKind::Accept));
}

#[test]
fn the_finding_is_on_the_record_before_the_run_shows_as_final() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &moves_main());
    let run = started(&mut fx, &board, &key);
    // The moment a client sees the run final, the finding is there: no wait for it.
    wait_state(&mut fx, &run, ended);
    assert_eq!(record_of(&mut fx, &run).ref_findings.len(), 1);
}

#[test]
fn a_run_that_moves_only_its_own_branch_has_no_finding_and_no_decision() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &commits());
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);
    wait_state(&mut fx, &run, ended);
    let record = record_of(&mut fx, &run);
    assert_eq!(record.ref_findings, []);
    assert_eq!(record.decisions, []);
    let wire = serde_json::to_value(&record).unwrap();
    assert!(
        wire.get("ref_findings").is_none(),
        "absent, not an empty list"
    );
}

#[test]
fn a_branch_and_a_tag_the_run_made_are_findings_in_name_order() {
    let root = TempRoot::new();
    let mut steps = commits();
    steps.push(json!({"git": ["branch", "extra"]}));
    steps.push(json!({"git": ["tag", "v9"]}));
    let (mut fx, board, key) = quick(&root, &steps);
    let run = started(&mut fx, &board, &key);
    wait_state(&mut fx, &run, ended);
    let names: Vec<String> = record_of(&mut fx, &run)
        .ref_findings
        .into_iter()
        .map(|finding| match finding {
            RefFinding::Created { name, .. } => name,
            other => panic!("a created ref: {other:?}"),
        })
        .collect();
    assert_eq!(names, ["refs/heads/extra", "refs/tags/v9"]);
}

#[test]
fn a_stopped_run_is_compared_too() {
    let root = TempRoot::new();
    let (ready, release) = (root.join("ready"), root.join("release"));
    let mut steps = moves_main();
    steps.push(json!({"touch": ready}));
    steps.push(json!({"wait_file": release}));
    let (mut fx, board, key) = quick(&root, &steps);
    let run = started(&mut fx, &board, &key);
    wait_until("the agent moved main", Duration::from_secs(30), || {
        ready.exists()
    });
    let _: collide_core::owner::RunStopResult = super::quick_run::call(
        &mut fx,
        "run.stop",
        &collide_core::owner::RunStopParams {
            run: run.clone(),
            grace_secs: Some(1),
        },
    );
    wait_state(&mut fx, &run, |state| matches!(state, RunState::Stopped {}));
    let record = record_of(&mut fx, &run);
    assert_eq!(record.ref_findings.len(), 1, "{:?}", record.ref_findings);
}

#[test]
fn the_launch_state_survives_a_daemon_restart() {
    let root = TempRoot::new();
    let (ready, release) = (root.join("ready"), root.join("release"));
    let mut steps = moves_main();
    steps.push(json!({"touch": ready}));
    steps.push(json!({"wait_file": release}));
    let (mut fx, board, key) = quick(&root, &steps);
    let start_commit = git_out(&fx.repo, &["rev-parse", "HEAD"]);
    let run = started(&mut fx, &board, &key);
    // Main is already moved when the daemon goes down, so a snapshot taken again after the restart would see no change.
    wait_until("the agent moved main", Duration::from_secs(30), || {
        ready.exists()
    });
    fx.stop_daemon();
    fs::write(&release, "go").unwrap();
    fx.start_daemon();
    wait_state(&mut fx, &run, ended);
    let record = record_of(&mut fx, &run);
    assert!(
        matches!(&record.ref_findings[..], [RefFinding::Moved { name, before, .. }]
            if name == "refs/heads/main" && *before == start_commit),
        "{:?}",
        record.ref_findings
    );
}

#[test]
fn a_run_of_a_task_file_is_compared_too() {
    let root = TempRoot::new();
    let path = recording_with(root.path(), "file.jsonl", &moves_main());
    let mut fx = Fixture::new(&path, Setup::default());
    let start_commit = git_out(&fx.repo, &["rev-parse", "HEAD"]);
    let run = fx.started();
    assert_eq!(fx.wait_final(&run), PhaseState::Ended {});
    fx.wait_run(&run, ended);
    let record = record_of(&mut fx, &run);
    assert!(
        matches!(&record.ref_findings[..], [RefFinding::Moved { name, before, .. }]
            if name == "refs/heads/main" && *before == start_commit),
        "{:?}",
        record.ref_findings
    );
}

#[test]
fn another_runs_accept_that_moves_main_while_a_run_works_is_not_that_runs_finding() {
    let root = TempRoot::new();
    let (ready, release) = (root.join("ready"), root.join("release"));
    let mut waits = commits();
    waits.push(json!({"touch": ready}));
    waits.push(json!({"wait_file": release}));
    let (mut fx, board, working) = quick(&root, &waits);
    let start_commit = git_out(&fx.repo, &["rev-parse", "refs/heads/main"]);
    let run = started(&mut fx, &board, &working);
    wait_until("the run has committed", Duration::from_secs(30), || {
        ready.exists()
    });

    // A second run that ends at once: fake Claude reads its recording when it starts.
    report_with(
        &root,
        &[
            write_file("src/b.rs", "fn b() {}\n"),
            json!({"git_commit": "Add b"}),
        ],
    );
    let other_key = create(&mut fx, &board, PROMPT);
    let other = started(&mut fx, &board, &other_key);
    let review = wait_item(&mut fx, &other, QueueKind::Review);
    wait_state(&mut fx, &other, ended);
    let merged = match answer(&mut fx, &review, QueueAnswer::Accept {}) {
        QueueAnswerResult::Merged { commit } => commit,
        other => panic!("the accept should merge, and gave {other:?}"),
    };
    assert_ne!(merged, start_commit, "Collide's accept moved main");

    fs::write(&release, "go").unwrap();
    wait_item(&mut fx, &run, QueueKind::Review);
    wait_state(&mut fx, &run, ended);
    let record = record_of(&mut fx, &run);
    assert_eq!(record.ref_findings, []);
    assert_eq!(record.decisions, []);
}
