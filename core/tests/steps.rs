//! A side-effect step is never repeated blind after a kill (ts-0369-dh): the three states of a target, at each step
//! kind, and `apply` through the engine.

mod common;

use collide_core::adapter::AgentAdapter;
use collide_core::domain::{Run, RunTask};
use collide_core::engine::Engine;
use collide_core::events::{EventBody, StepKind, StepResult};
use collide_core::item::Category;
use collide_core::resolve::{ImplementationRef, ResolvedImplementations};
use collide_core::run_rules::Finding;
use collide_core::state::RunState;
use collide_core::steps::{PerformError, StepLog, StepRun, StepTarget, run_step};
use collide_core::testing::{FakeHookRunner, FakeProvider, default_initialize, fake_task};
use collide_core::workflow::WorkflowOp;
use common::MemoryLog;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// The side effects of the task's three steps: `apply`, a push and an `integrate`.
const KINDS: [StepKind; 3] = [
    StepKind::SourceOp,
    StepKind::RemoteWrite,
    StepKind::Integrate,
];

struct FakeTarget {
    finding: RefCell<Finding>,
    answer: Result<String, PerformError>,
    performed: Cell<u32>,
}

impl FakeTarget {
    fn new(finding: Finding) -> Self {
        FakeTarget {
            finding: RefCell::new(finding),
            answer: Ok("done now".to_string()),
            performed: Cell::new(0),
        }
    }
}

impl StepTarget for FakeTarget {
    fn check(&self) -> Finding {
        self.finding.borrow().clone()
    }

    fn perform(&self) -> Result<String, PerformError> {
        self.performed.set(self.performed.get() + 1);
        self.answer.clone()
    }
}

fn shows_it() -> Finding {
    Finding::Done {
        detail: "there".to_string(),
    }
}

fn cannot_tell() -> Finding {
    Finding::Inconclusive {
        reason: "offline".to_string(),
    }
}

/// The log a kill between the intent and the outcome leaves.
fn killed(kind: StepKind) -> MemoryLog {
    let log = MemoryLog::default();
    log.bodies.lock().unwrap().push(EventBody::StepIntent {
        step: "s".to_string(),
        kind,
        action: "do it".to_string(),
    });
    log
}

fn run(log: &MemoryLog, kind: StepKind, target: &FakeTarget) -> StepRun {
    run_step(log, "s", kind, "do it", target).unwrap()
}

fn outcomes(log: &MemoryLog) -> Vec<StepResult> {
    log.bodies
        .lock()
        .unwrap()
        .iter()
        .filter_map(|body| match body {
            EventBody::StepOutcome { result, .. } => Some(*result),
            _ => None,
        })
        .collect()
}

#[test]
fn after_a_kill_a_target_that_shows_the_effect_is_a_success_with_no_second_run() {
    for kind in KINDS {
        let (log, target) = (killed(kind), FakeTarget::new(shows_it()));
        assert!(matches!(
            run(&log, kind, &target),
            StepRun::Succeeded { .. }
        ));
        assert_eq!(target.performed.get(), 0, "{kind:?}");
        assert_eq!(outcomes(&log), [StepResult::Succeeded]);
    }
}

#[test]
fn after_a_kill_a_target_that_shows_nothing_runs_the_step_again() {
    for kind in KINDS {
        let (log, target) = (killed(kind), FakeTarget::new(Finding::NotDone));
        assert!(matches!(
            run(&log, kind, &target),
            StepRun::Succeeded { .. }
        ));
        assert_eq!(target.performed.get(), 1, "{kind:?}");
        assert_eq!(outcomes(&log), [StepResult::Succeeded]);
    }
}

#[test]
fn after_a_kill_a_target_that_cannot_be_checked_is_outcome_unknown() {
    for kind in KINDS {
        let (log, target) = (killed(kind), FakeTarget::new(cannot_tell()));
        for _ in 0..2 {
            assert!(matches!(
                run(&log, kind, &target),
                StepRun::OutcomeUnknown(_)
            ));
        }
        assert_eq!(target.performed.get(), 0, "{kind:?}");
        assert!(outcomes(&log).is_empty());
    }
}

#[test]
fn a_kill_after_the_effect_does_not_repeat_it() {
    for kind in KINDS {
        let mut log = MemoryLog {
            lose_outcomes: true,
            ..Default::default()
        };
        let target = FakeTarget::new(Finding::NotDone);
        assert!(run_step(&log, "s", kind, "do it", &target).is_err());
        log.lose_outcomes = false;
        *target.finding.borrow_mut() = shows_it();
        assert!(matches!(
            run(&log, kind, &target),
            StepRun::Succeeded { .. }
        ));
        // And a further attempt reads the outcome.
        assert!(matches!(
            run(&log, kind, &target),
            StepRun::Succeeded { .. }
        ));
        assert_eq!(target.performed.get(), 1, "{kind:?}");
    }
}

#[test]
fn a_merge_already_at_the_target_is_a_success_with_no_merge() {
    let (log, target) = (MemoryLog::default(), FakeTarget::new(shows_it()));
    assert!(matches!(
        run(&log, StepKind::Integrate, &target),
        StepRun::Succeeded { .. }
    ));
    assert_eq!(target.performed.get(), 0);
    assert_eq!(outcomes(&log), [StepResult::Succeeded]);
}

#[test]
fn a_call_that_may_have_taken_effect_is_checked_before_it_is_recorded() {
    for (finding, result) in [
        (shows_it(), Some(StepResult::Succeeded)),
        (Finding::NotDone, Some(StepResult::Failed)),
        (cannot_tell(), None),
    ] {
        let log = MemoryLog::default();
        let mut target = FakeTarget::new(finding);
        target.answer = Err(PerformError::Unsure("gone".to_string()));
        run(&log, StepKind::RemoteWrite, &target);
        assert_eq!(outcomes(&log).first().copied(), result);
    }
}

fn a_run() -> Run {
    Run {
        id: "run-1".to_string(),
        tasks: vec![RunTask {
            key: "fake:fake-0001".to_string(),
            path: None,
            status: "todo".to_string(),
        }],
        line: "main".to_string(),
        snapshot_commit: String::new(),
        workflow: "collide/quick".to_string(),
        launch: BTreeMap::new(),
        workspace: None,
        implementations: ResolvedImplementations {
            workspace: ImplementationRef::Builtin,
            integrate: None,
        },
        chain_base: None,
        rounds: BTreeMap::new(),
        state: RunState::Running {},
        fingerprint: BTreeMap::new(),
        annotations: Vec::new(),
        experiment: None,
    }
}

/// `apply` through the engine after a kill, with the intent in the log and nothing applied.
fn apply_after_a_kill(task: &str, op: &str, status: &str) -> (StepRun, usize) {
    let provider =
        FakeProvider::new().with_task(fake_task(task, "Task", "todo", Category::Backlog));
    let hooks = FakeHookRunner::new();
    let engine = Engine {
        adapters: BTreeMap::<String, &dyn AgentAdapter>::new(),
        hooks: &hooks,
        provider: &provider,
    };
    let log = MemoryLog::default();
    log.append(EventBody::StepIntent {
        step: "on_start-0-fake:fake-0001".to_string(),
        kind: StepKind::SourceOp,
        action: "apply".to_string(),
    })
    .unwrap();
    let ops = [WorkflowOp {
        op: op.to_string(),
        args: BTreeMap::from([("status".to_string(), status.into())]),
        when: None,
    }];
    let results = engine
        .run_workflow_ops(
            "on_start",
            &ops,
            &a_run(),
            None,
            &log,
            &default_initialize(),
        )
        .unwrap();
    (results[0].result.clone().unwrap(), provider.applied().len())
}

#[test]
fn a_killed_apply_that_did_not_happen_runs_again() {
    let (result, applied) = apply_after_a_kill("fake-0001", "setStatus", "doing");
    assert!(matches!(result, StepRun::Succeeded { .. }));
    assert_eq!(applied, 1);
}

#[test]
fn a_killed_apply_that_cannot_be_checked_is_outcome_unknown() {
    // The provider no longer has the task, and a `create` leaves nothing on it to look at.
    for (task, op) in [("fake-0009", "setStatus"), ("fake-0001", "create")] {
        let (result, applied) = apply_after_a_kill(task, op, "todo");
        assert!(matches!(result, StepRun::OutcomeUnknown(_)), "{op}");
        assert_eq!(applied, 0);
    }
}

#[test]
fn a_killed_apply_is_checked_against_the_tasks_status_and_not_repeated() {
    let provider =
        FakeProvider::new().with_task(fake_task("fake-0001", "Task", "todo", Category::Backlog));
    let hooks = FakeHookRunner::new();
    let engine = Engine {
        adapters: BTreeMap::<String, &dyn AgentAdapter>::new(),
        hooks: &hooks,
        provider: &provider,
    };
    let ops = [WorkflowOp {
        op: "setStatus".to_string(),
        args: BTreeMap::from([("status".to_string(), "doing".into())]),
        when: None,
    }];
    let mut log = MemoryLog {
        lose_outcomes: true,
        ..Default::default()
    };
    let apply = |log: &MemoryLog| {
        engine.run_workflow_ops("on_start", &ops, &a_run(), None, log, &default_initialize())
    };
    assert!(apply(&log).is_err());
    log.lose_outcomes = false;
    let results = apply(&log).unwrap();
    assert!(matches!(results[0].result, Some(StepRun::Succeeded { .. })));
    assert_eq!(provider.applied().len(), 1);
}

/// `setStatus { category }`, as the collide pack writes it.
fn by_category() -> WorkflowOp {
    WorkflowOp {
        op: "setStatus".to_string(),
        args: BTreeMap::from([("category".to_string(), "active".into())]),
        when: None,
    }
}

#[test]
fn a_killed_apply_by_category_is_checked_against_the_status_of_the_category() {
    // (the task's status after the kill, the `apply` calls the next attempt makes)
    for (status, calls) in [("doing", 0), ("todo", 1)] {
        let provider =
            FakeProvider::new().with_task(fake_task("fake-0001", "Task", status, Category::Active));
        let hooks = FakeHookRunner::new();
        let engine = Engine {
            adapters: BTreeMap::<String, &dyn AgentAdapter>::new(),
            hooks: &hooks,
            provider: &provider,
        };
        let log = MemoryLog::default();
        log.append(EventBody::StepIntent {
            step: "on_start-0-fake:fake-0001".to_string(),
            kind: StepKind::SourceOp,
            action: "apply".to_string(),
        })
        .unwrap();
        let results = engine
            .run_workflow_ops(
                "on_start",
                &[by_category()],
                &a_run(),
                None,
                &log,
                &default_initialize(),
            )
            .unwrap();
        assert_eq!(provider.applied().len(), calls, "{status}");
        if calls == 0 {
            assert!(matches!(results[0].result, Some(StepRun::Succeeded { .. })));
        }
    }
}
