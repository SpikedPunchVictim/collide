//! The table of held host allows as a view over the event log (ts-0253-et): an allow holds a host for a role in a run,
//! a Revoke ends it, a run's end drops it, and reading the log again gives the same table, which is how a restart keeps
//! it.

use collide_core::change::ActorKind;
use collide_core::events::{EventBody, GuardLayer, GuardScope, GuardVerdict};
use collide_core::non_empty::NonEmpty;
use collide_core::state::RunState;
use collide_host::held_hosts::{HeldHost, HeldHosts};

const BUILDER: &str = "collide/builder";
const REVIEWER: &str = "other/reviewer";

/// The role of a phase named `review`, the reviewer's; every other phase is the builder's.
fn role_of(_run: &str, phase: &str) -> String {
    if phase == "review" { REVIEWER } else { BUILDER }.to_string()
}

fn decision(
    run: &str,
    phase: &str,
    verdict: GuardVerdict,
    scope: GuardScope,
    host: Option<&str>,
) -> EventBody {
    EventBody::GuardDecision {
        run: run.into(),
        phase: phase.into(),
        tool_call_id: "toolu_01".into(),
        layer: GuardLayer::Person,
        verdict,
        rule: None,
        scope,
        actor: ActorKind::Person,
        program: None,
        host: host.map(String::from),
    }
}

fn allow_run(run: &str, phase: &str, host: &str) -> EventBody {
    decision(run, phase, GuardVerdict::Allow, GuardScope::Run, Some(host))
}

fn held(host: &str, role: &str) -> HeldHost {
    HeldHost {
        host: host.into(),
        role: role.into(),
    }
}

/// The time of the first event of a replay; each next one is a millisecond later.
const EVENT_MS: u64 = 5_000;

fn replayed(events: &[EventBody]) -> HeldHosts {
    let mut table = HeldHosts::default();
    for (at, event) in events.iter().enumerate() {
        table.apply(event, EVENT_MS + at as u64, &role_of);
    }
    table
}

#[test]
fn an_allow_for_the_run_holds_the_host_for_the_role_of_the_phase_and_no_other() {
    let table = replayed(&[allow_run("r1", "build", "registry.example.com")]);
    assert!(table.is_held("r1", "registry.example.com", BUILDER));
    assert!(!table.is_held("r1", "registry.example.com", REVIEWER));
    assert!(!table.is_held("r1", "other.example.com", BUILDER));
}

#[test]
fn another_run_holds_nothing_the_first_run_holds() {
    let table = replayed(&[allow_run("r1", "build", "registry.example.com")]);
    assert!(!table.is_held("r2", "registry.example.com", BUILDER));
    assert_eq!(table.of_run("r2"), []);
}

#[test]
fn a_phase_of_another_role_gets_its_own_hold() {
    let table = replayed(&[
        allow_run("r1", "build", "registry.example.com"),
        allow_run("r1", "review", "registry.example.com"),
    ]);
    assert_eq!(
        table.of_run("r1"),
        [
            held("registry.example.com", BUILDER),
            held("registry.example.com", REVIEWER)
        ]
    );
}

#[test]
fn a_deny_with_scope_run_ends_the_earlier_allow_for_every_role() {
    let table = replayed(&[
        allow_run("r1", "build", "registry.example.com"),
        allow_run("r1", "review", "registry.example.com"),
        allow_run("r1", "build", "other.example.com"),
        decision(
            "r1",
            "build",
            GuardVerdict::Deny,
            GuardScope::Run,
            Some("registry.example.com"),
        ),
    ]);
    assert_eq!(table.of_run("r1"), [held("other.example.com", BUILDER)]);
}

#[test]
fn an_allow_after_a_revoke_holds_again() {
    let table = replayed(&[
        allow_run("r1", "build", "registry.example.com"),
        decision(
            "r1",
            "build",
            GuardVerdict::Deny,
            GuardScope::Run,
            Some("registry.example.com"),
        ),
        allow_run("r1", "build", "registry.example.com"),
    ]);
    assert!(table.is_held("r1", "registry.example.com", BUILDER));
}

#[test]
fn a_decision_of_another_scope_or_with_no_host_holds_nothing() {
    let table = replayed(&[
        decision(
            "r1",
            "build",
            GuardVerdict::Allow,
            GuardScope::Phase,
            Some("github.com"),
        ),
        decision(
            "r1",
            "build",
            GuardVerdict::Allow,
            GuardScope::Once,
            Some("registry.example.com"),
        ),
        decision("r1", "build", GuardVerdict::Allow, GuardScope::Run, None),
    ]);
    assert_eq!(table.of_run("r1"), []);
}

#[test]
fn a_deny_with_another_scope_does_not_end_a_hold() {
    let table = replayed(&[
        allow_run("r1", "build", "registry.example.com"),
        decision(
            "r1",
            "build",
            GuardVerdict::Deny,
            GuardScope::Once,
            Some("registry.example.com"),
        ),
    ]);
    assert!(table.is_held("r1", "registry.example.com", BUILDER));
}

fn run_moves_to(run: &str, to: RunState) -> EventBody {
    EventBody::RunTransition {
        run: run.into(),
        from: Some(RunState::Running {}),
        to,
    }
}

#[test]
fn a_run_that_ended_failed_or_stopped_drops_what_it_held_and_another_run_keeps_its_own() {
    for over in [
        RunState::Ended {
            outcome: NonEmpty::new("every phase ended").unwrap(),
        },
        RunState::Failed {},
        RunState::Stopped {},
    ] {
        let table = replayed(&[
            allow_run("r1", "build", "registry.example.com"),
            allow_run("r2", "build", "registry.example.com"),
            run_moves_to("r1", over.clone()),
        ]);
        assert_eq!(table.of_run("r1"), [], "{over:?}");
        assert_eq!(table.of_run("r2"), [held("registry.example.com", BUILDER)]);
    }
}

#[test]
fn a_run_that_is_still_running_keeps_its_holds() {
    let table = replayed(&[
        allow_run("r1", "build", "registry.example.com"),
        run_moves_to("r1", RunState::Running {}),
    ]);
    assert!(table.is_held("r1", "registry.example.com", BUILDER));
}

#[test]
fn revoke_gives_the_phase_of_the_allow_and_a_second_revoke_gives_none() {
    let mut table = replayed(&[allow_run("r1", "build", "registry.example.com")]);
    assert_eq!(
        table.revoke("r1", "registry.example.com").as_deref(),
        Some("build")
    );
    assert_eq!(table.revoke("r1", "registry.example.com"), None);
    assert_eq!(table.revoke("r1", "never.example.com"), None);
}

#[test]
fn reading_the_same_log_twice_gives_the_same_table() {
    let log = [
        allow_run("r1", "build", "a.example.com"),
        allow_run("r1", "build", "b.example.com"),
        decision(
            "r1",
            "build",
            GuardVerdict::Deny,
            GuardScope::Run,
            Some("a.example.com"),
        ),
        allow_run("r2", "review", "a.example.com"),
    ];
    let (first, second) = (replayed(&log), replayed(&log));
    for run in ["r1", "r2"] {
        assert_eq!(first.of_run(run), second.of_run(run));
    }
    assert_eq!(first.of_run("r2"), [held("a.example.com", REVIEWER)]);
}

/// The daemon's own allow of a host it already holds (layer `harness`, scope `run`).
fn harness_allow(run: &str, phase: &str, host: &str) -> EventBody {
    EventBody::GuardDecision {
        run: run.into(),
        phase: phase.into(),
        tool_call_id: "toolu_02".into(),
        layer: GuardLayer::Harness,
        verdict: GuardVerdict::Allow,
        rule: None,
        scope: GuardScope::Run,
        actor: ActorKind::Workflow,
        program: None,
        host: Some(host.into()),
    }
}

#[test]
fn the_daemon_s_own_allow_written_after_a_revoke_does_not_hold_the_host_again() {
    let table = replayed(&[
        allow_run("R-1", "build", "example.com"),
        decision(
            "R-1",
            "build",
            GuardVerdict::Deny,
            GuardScope::Run,
            Some("example.com"),
        ),
        harness_allow("R-1", "build", "example.com"),
    ]);
    assert_eq!(table.of_run("R-1"), Vec::<HeldHost>::new());
}

#[test]
fn the_daemon_s_own_allow_alone_holds_nothing() {
    let table = replayed(&[harness_allow("R-1", "build", "example.com")]);
    assert!(!table.is_held("R-1", "example.com", BUILDER));
}

#[test]
fn an_allow_is_held_since_the_time_of_its_event() {
    let table = replayed(&[
        allow_run("R-1", "build", "pypi.org"),
        allow_run("R-1", "build", "crates.io"),
    ]);
    assert_eq!(
        table.of_run_since("R-1"),
        [
            (held("crates.io", BUILDER), EVENT_MS + 1),
            (held("pypi.org", BUILDER), EVENT_MS),
        ]
    );
}
