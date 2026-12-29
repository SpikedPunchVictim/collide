//! A run held `integrating` while its merge is pending (ts-0370-hy): a fake `integrate` that answers `pending` twice
//! and then `merged`, with a restart between.

mod common;

use collide_core::adapter::AgentAdapter;
use collide_core::domain::Run;
use collide_core::engine::{Accept, Engine, Integrated, WaitingAt, waiting_at};
use collide_core::events::EventBody;
use collide_core::hook::{HookKind, HookResult, HookStatus};
use collide_core::item::Category;
use collide_core::resolve::ImplementationRef;
use collide_core::run_rules::Finding;
use collide_core::state::RunState;
use collide_core::steps::{StepLog, StepRun};
use collide_core::testing::{
    FakeHookRunner, FakeProvider, default_initialize, fake_task, hook_request, hook_result,
};
use collide_core::workflow::WorkflowOp;
use common::{MemoryLog, a_run};
use serde_json::json;
use std::collections::BTreeMap;

const INTEGRATE: &str = "fake/pr";
const AFTER: &str = "fake/notify";

fn answer(status: HookStatus, outputs: serde_json::Value) -> HookResult {
    let mut result = hook_result(status, "");
    result.outputs = serde_json::from_value(outputs).unwrap();
    result
}

fn pending() -> HookResult {
    answer(
        HookStatus::Pending,
        json!({ "url": "https://example.test/pr/7", "head": "b2c3" }),
    )
}

fn merged() -> HookResult {
    answer(HookStatus::Ok, json!({ "commit": "abc123" }))
}

fn finished_run() -> Run {
    let mut run = a_run();
    run.state = RunState::Ended {
        outcome: "closed".to_string().try_into().unwrap(),
    };
    run.implementations.integrate = Some(ImplementationRef::Pack {
        pack: "fake".to_string(),
        name: "pr".to_string(),
    });
    run
}

fn hooks(answers: &[HookResult]) -> FakeHookRunner {
    FakeHookRunner::new()
        .on(INTEGRATE, answers.iter().cloned().map(Ok))
        .on(AFTER, [Ok(hook_result(HookStatus::Ok, ""))])
}

fn not_merged() -> Finding {
    Finding::NotDone
}

/// One call of a new engine, as after a restart: only the log, the provider and the hooks' world carry over.
fn poll(
    hooks: &FakeHookRunner,
    provider: &FakeProvider,
    run: &Run,
    log: &MemoryLog,
) -> Result<Integrated, String> {
    let engine = Engine {
        adapters: BTreeMap::<String, &dyn AgentAdapter>::new(),
        hooks,
        provider,
    };
    let accept = Accept {
        integrate: hook_request(INTEGRATE, HookKind::IntegratePullRequest),
        check: &not_merged,
        after: vec![hook_request(AFTER, HookKind::Point)],
        ops: vec![WorkflowOp {
            op: "setStatus".to_string(),
            args: BTreeMap::from([("status".to_string(), "done".into())]),
            when: Some("outcome == \"closed\"".to_string()),
        }],
    };
    engine
        .integrate(run, &accept, log, &default_initialize())
        .map_err(|error| error.to_string())
}

fn provider() -> FakeProvider {
    FakeProvider::new().with_task(fake_task("fake-0001", "Task", "doing", Category::Active))
}

fn hooks_run(hooks: &FakeHookRunner) -> Vec<String> {
    hooks.calls().into_iter().map(|c| c.input.hook).collect()
}

#[test]
fn a_pending_integrate_holds_the_ops_and_after_steps_until_merged_across_a_restart() {
    let (provider, log, run) = (provider(), MemoryLog::default(), finished_run());
    let waiting = WaitingAt {
        url: "https://example.test/pr/7".to_string(),
        head: "b2c3".to_string(),
    };
    let before = hooks(&[pending()]);
    let step = poll(&before, &provider, &run, &log).unwrap();
    assert_eq!(step.run, RunState::Integrating {});
    assert_eq!(hooks_run(&before), [INTEGRATE]);
    assert!(provider.applied().is_empty());

    // The restart: the caller's record still says `ended`, and the log says where it really is.
    assert_eq!(
        waiting_at(&log.events().unwrap(), &run.id),
        Some(waiting.clone())
    );
    let after = hooks(&[pending(), merged()]);
    let step = poll(&after, &provider, &run, &log).unwrap();
    assert_eq!(step.run, RunState::Integrating {});
    assert!(provider.applied().is_empty());
    assert_eq!(waiting_at(&log.events().unwrap(), &run.id), Some(waiting));

    let step = poll(&after, &provider, &run, &log).unwrap();
    assert_eq!(step.run, run.state);
    assert_eq!(
        step.integrate,
        StepRun::Succeeded {
            detail: "abc123".to_string()
        }
    );
    assert_eq!(hooks_run(&after), [INTEGRATE, INTEGRATE, AFTER]);
    assert_eq!(provider.applied().len(), 1);
    assert_eq!(waiting_at(&log.events().unwrap(), &run.id), None);

    // Asked once more, nothing runs again.
    let idle = hooks(&[merged()]);
    poll(&idle, &provider, &run, &log).unwrap();
    assert!(hooks_run(&idle).is_empty());
    assert_eq!(provider.applied().len(), 1);
    let moves = log
        .events()
        .unwrap()
        .iter()
        .filter(|e| matches!(e.body, EventBody::RunTransition { .. }))
        .count();
    assert_eq!(moves, 2);
}

#[test]
fn a_pull_request_closed_unmerged_keeps_the_run_integrating_with_nothing_released() {
    let (provider, log, run) = (provider(), MemoryLog::default(), finished_run());
    let closed = hook_result(HookStatus::Fail, "closed unmerged");
    let hooks = hooks(&[pending(), closed]);
    poll(&hooks, &provider, &run, &log).unwrap();
    let step = poll(&hooks, &provider, &run, &log).unwrap();
    assert_eq!(step.run, RunState::Integrating {});
    assert!(matches!(step.integrate, StepRun::Failed { .. }));
    assert!(provider.applied().is_empty());
}

#[test]
fn a_run_that_is_not_finished_or_names_another_integrate_calls_no_hook() {
    let (provider, log) = (provider(), MemoryLog::default());
    let hooks = hooks(&[merged()]);
    let mut running = finished_run();
    running.state = RunState::Running {};
    let mut other = finished_run();
    other.implementations.integrate = None;
    for run in [running, other] {
        assert!(poll(&hooks, &provider, &run, &log).is_err());
    }
    assert!(hooks_run(&hooks).is_empty());
}

#[test]
fn a_crash_before_the_move_to_integrating_still_shows_the_wait_and_the_next_call_goes_on() {
    for (answered, released) in [(pending(), false), (merged(), true)] {
        let (provider, log, run) = (provider(), MemoryLog::default(), finished_run());
        poll(&hooks(&[pending()]), &provider, &run, &log).unwrap();
        // The crash: the log ends at `step.pending`, with no move.
        let moved = log.bodies.lock().unwrap().pop();
        assert!(matches!(moved, Some(EventBody::RunTransition { .. })));
        assert_eq!(
            waiting_at(&log.events().unwrap(), &run.id),
            Some(WaitingAt {
                url: "https://example.test/pr/7".to_string(),
                head: "b2c3".to_string(),
            })
        );

        let after = hooks(&[answered]);
        let step = poll(&after, &provider, &run, &log).unwrap();
        let (state, ran, applied) = if released {
            (run.state.clone(), vec![INTEGRATE, AFTER], 1)
        } else {
            (RunState::Integrating {}, vec![INTEGRATE], 0)
        };
        assert_eq!(step.run, state);
        assert_eq!(hooks_run(&after), ran);
        assert_eq!(provider.applied().len(), applied);
    }
}
