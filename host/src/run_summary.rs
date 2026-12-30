//! A run as `run.list` and `run.get` give it (ts-0076-cw; 0.8, Run): the run's row in the store ([`crate::run_store`]),
//! its phases and the times of their spans ([`crate::metrics_store`]), and its workspace folder. The function here is
//! plain: the daemon reads the parts and this puts them together, so a test hands it the parts.
//!
//! - **A run's state is its row's**, not the phases': the row is what the run's own `run.transition` events said, and
//!   it is the same after a restart.
//! - **A phase is `agent`, with one instance.** Every phase the daemon has run is an agent phase: the other kinds come
//!   with the workflow engine. The instance is named for the phase, has no session id here, and its
//!   model is the last one that answered it.
//! - **A phase's times are its spans'**: it started when its first span opened, and ended when its last one closed. A
//!   phase whose last span is open has no end. A phase entered again has a span for each round, so its round is the
//!   number of its spans (at least one).
//! - **The text of a task's status is not read.** The status is carried as it was given.

use crate::metrics_store::{Span, SpanKind, UsageRow};
use crate::run_record::recorded_calls;
use crate::run_store::{PhaseHeads, RunRow};
use collide_core::owner::{InstanceSummary, PhaseKindWire, PhaseSummary, RunSummary};
use collide_core::state::PhaseState;
use std::collections::BTreeMap;

/// The USD cost of `usage` rows, counted once per recorded model call (`Turn`, `Compaction`, `OtherCalls`).
/// `RunningTotal` and `Step` rows are excluded by [`recorded_calls`] so resumed sessions are never double-counted.
/// `None` with no USD figure.
fn sum_usd_costs(spans: &[Span], usage: &[UsageRow]) -> Option<f64> {
    // The clock only times a call, and no time is read here.
    recorded_calls(spans, usage, 0)
        .into_iter()
        .filter_map(|call| call.cost)
        .filter(|cost| cost.currency == "USD")
        .map(|cost| cost.amount)
        .reduce(|a, b| a + b)
}

/// The USD cost of the phase's model calls, counted as `run.record` counts them. `None` with no figure.
pub(crate) fn spend_of(phase: &str, spans: &[Span], usage: &[UsageRow]) -> Option<f64> {
    let own: Vec<UsageRow> = usage
        .iter()
        .filter(|row| row.phase == phase)
        .cloned()
        .collect();
    sum_usd_costs(spans, &own)
}

/// The total USD cost of the run across every phase, fan-out instance, and resumed session, counted once per recorded
/// model call. `None` when no USD cost has been reported.
pub(crate) fn run_spend(spans: &[Span], usage: &[UsageRow]) -> Option<f64> {
    sum_usd_costs(spans, usage)
}

/// The last model that answered the phase's own session. `None` before its first response, and for a run recorded
/// before models were kept.
fn model_of(phase: &str, usage: &[UsageRow]) -> Option<String> {
    let own = usage.iter().filter(|row| row.phase == phase);
    own.filter_map(|row| row.usage.model.clone()).next_back()
}

/// The summary of the run, and how often each of its phases was entered. `heads` are the commits its phases started
/// and ended at; a phase with none (a run from before they were kept) shows none.
pub fn summarize(
    row: &RunRow,
    phases: &[(String, PhaseState)],
    spans: &[Span],
    heads: &[PhaseHeads],
    usage: &[UsageRow],
    workspace: Option<String>,
) -> (RunSummary, BTreeMap<String, u32>) {
    let mut rounds = BTreeMap::new();
    let mut summaries: Vec<PhaseSummary> = phases
        .iter()
        .map(|(name, state)| {
            let own: Vec<&Span> = spans
                .iter()
                .filter(|span| span.kind == SpanKind::Phase && span.phase.as_deref() == Some(name))
                .collect();
            let round = u32::try_from(own.len()).unwrap_or(u32::MAX).max(1);
            rounds.insert(name.clone(), round);
            let own_heads = heads.iter().find(|heads| &heads.phase == name);
            PhaseSummary {
                name: name.clone(),
                kind: PhaseKindWire::Agent,
                round,
                instances: vec![InstanceSummary {
                    id: name.clone(),
                    model: model_of(name, usage),
                    session_id: None,
                    state: state.clone(),
                }],
                started_ms: own.first().map(|span| wall_ms(span.started_wall_ms)),
                ended_ms: own.last().and_then(|span| span.ended_wall_ms).map(wall_ms),
                gate_results: BTreeMap::new(),
                take_over: None,
                start_head: own_heads.map(|heads| heads.start_head.clone()),
                end_head: own_heads.and_then(|heads| heads.end_head.clone()),
                spend_usd: spend_of(name, spans, usage),
            }
        })
        .collect();
    summaries.sort_by(|a, b| (a.started_ms, &a.name).cmp(&(b.started_ms, &b.name)));
    let summary = RunSummary {
        id: row.run.clone(),
        board: row.board.clone(),
        tasks: row.tasks.clone(),
        line: row.line.clone(),
        workflow: row.workflow.clone(),
        state: row.state.clone(),
        started_ms: row.started_ms,
        ended_ms: row.ended_ms,
        workspace,
        task_file: row.task_file.clone(),
        from_desk: false,
        budget_usd: None,
        progress: None,
        last_output_ms: None,
        phases: summaries,
        warnings: Vec::new(),
        config_edits: Vec::new(),
    };
    (summary, rounds)
}

fn wall_ms(ms: i64) -> u64 {
    u64::try_from(ms).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use collide_core::agent::{Money, Usage, UsageQuality, UsageScope};
    use collide_core::owner::RunTaskRef;
    use collide_core::state::RunState;

    fn row() -> RunRow {
        RunRow {
            run: "run-1".to_string(),
            board: Some("board-1".to_string()),
            line: "main".to_string(),
            workflow: "collide/quick".to_string(),
            state: RunState::Running {},
            opened_seq: 4,
            started_ms: 1000,
            ended_ms: None,
            tasks: vec![RunTaskRef {
                key: "scratch:1".to_string(),
                status: "status-a".to_string(),
                title: None,
            }],
            task_file: None,
        }
    }

    #[test]
    fn a_summary_names_the_board_of_its_run() {
        let (summary, _) = summarize(&row(), &[], &[], &[], &[], None);
        assert_eq!(summary.board.as_deref(), Some("board-1"));
    }

    fn phase_span(phase: &str, started: i64, ended: Option<i64>) -> Span {
        Span {
            id: started,
            run: "run-1".to_string(),
            phase: Some(phase.to_string()),
            parent: None,
            kind: SpanKind::Phase,
            wait: None,
            item: None,
            started_wall_ms: started,
            started_ns: 0,
            ended_wall_ms: ended,
            ended_ns: ended.map(|_| 1),
            outcome: None,
        }
    }

    #[test]
    fn a_phase_carries_the_heads_it_started_and_ended_at_and_one_without_heads_carries_none() {
        let phases = [
            ("work".to_string(), PhaseState::Ended {}),
            ("old".to_string(), PhaseState::Ended {}),
        ];
        let heads = [PhaseHeads {
            phase: "work".to_string(),
            start_head: "aaa".to_string(),
            end_head: Some("bbb".to_string()),
        }];

        let (summary, _) = summarize(&row(), &phases, &[], &heads, &[], None);

        let of = |name: &str| summary.phases.iter().find(|p| p.name == name).unwrap();
        assert_eq!(of("work").start_head.as_deref(), Some("aaa"));
        assert_eq!(of("work").end_head.as_deref(), Some("bbb"));
        assert_eq!(
            (of("old").start_head.clone(), of("old").end_head.clone()),
            (None, None)
        );
    }

    #[test]
    fn the_row_gives_the_run_and_a_phase_gives_one_agent_instance_with_its_spans_times() {
        let phases = [("work".to_string(), PhaseState::Ended {})];
        let spans = [phase_span("work", 1100, Some(1900))];
        let (summary, rounds) = summarize(
            &row(),
            &phases,
            &spans,
            &[],
            &[],
            Some("/w/run-1".to_string()),
        );
        assert_eq!(summary.id, "run-1");
        assert_eq!(summary.workspace.as_deref(), Some("/w/run-1"));
        assert_eq!((summary.line.as_str(), summary.tasks.len()), ("main", 1));
        let phase = &summary.phases[0];
        assert_eq!(phase.kind, PhaseKindWire::Agent);
        assert_eq!((phase.started_ms, phase.ended_ms), (Some(1100), Some(1900)));
        assert_eq!(phase.instances.len(), 1);
        assert_eq!(phase.instances[0].state, PhaseState::Ended {});
        assert_eq!(rounds["work"], 1);
    }

    #[test]
    fn a_phase_entered_twice_is_round_two_and_ends_with_its_last_span() {
        let phases = [("work".to_string(), PhaseState::Running {})];
        let spans = [
            phase_span("work", 1100, Some(1200)),
            phase_span("work", 1300, None),
        ];
        let (summary, rounds) = summarize(&row(), &phases, &spans, &[], &[], None);
        let phase = &summary.phases[0];
        assert_eq!(
            (phase.round, phase.started_ms, phase.ended_ms),
            (2, Some(1100), None)
        );
        assert_eq!(rounds["work"], 2);
    }

    #[test]
    fn a_phase_carries_what_its_own_calls_cost_in_usd() {
        let phases = [
            ("work".to_string(), PhaseState::Ended {}),
            ("next".to_string(), PhaseState::Pending {}),
        ];
        let turn = |turn: i64, amount: f64| UsageRow {
            phase: "work".to_string(),
            turn: Some(turn),
            usage: Usage {
                scope: UsageScope::Turn,
                quality: UsageQuality::Exact,
                input: None,
                output: None,
                cache_read: None,
                cache_write: None,
                cache_write_1h: None,
                cache_write_5m: None,
                thought: None,
                context_used: None,
                context_size: None,
                cost: Some(Money {
                    amount,
                    currency: "USD".to_string(),
                }),
                model_time_ms: None,
                first_answer_ms: None,
                model: None,
            },
        };
        let usage = [turn(1, 0.25), turn(2, 0.5)];
        let (summary, _) = summarize(&row(), &phases, &[], &[], &usage, None);
        let of = |name: &str| summary.phases.iter().find(|p| p.name == name).unwrap();
        assert_eq!(of("work").spend_usd, Some(0.75));
        assert_eq!(of("next").spend_usd, None);
    }

    #[test]
    fn a_phase_has_the_last_model_that_answered_it() {
        let phases = ["work", "next"].map(|name| (name.to_string(), PhaseState::Ended {}));
        let step = |model: Option<&str>| UsageRow {
            phase: "work".to_string(),
            turn: None,
            usage: serde_json::from_value(serde_json::json!({
                "scope": "step", "quality": "exact", "model": model,
            }))
            .unwrap(),
        };
        let usage = [step(Some("first")), step(Some("second")), step(None)];
        let (summary, _) = summarize(&row(), &phases, &[], &[], &usage, None);
        let models: Vec<_> = summary
            .phases
            .iter()
            .map(|phase| (phase.name.as_str(), phase.instances[0].model.as_deref()))
            .collect();
        assert_eq!(models, [("next", None), ("work", Some("second"))]);
    }

    #[test]
    fn a_phase_with_no_span_has_no_times_and_is_round_one() {
        let phases = [("work".to_string(), PhaseState::Pending {})];
        let (summary, _) = summarize(&row(), &phases, &[], &[], &[], None);
        let phase = &summary.phases[0];
        assert_eq!(
            (phase.round, phase.started_ms, phase.ended_ms),
            (1, None, None)
        );
    }

    #[test]
    fn phases_are_in_the_order_they_started() {
        let phases = [
            ("a".to_string(), PhaseState::Ended {}),
            ("b".to_string(), PhaseState::Ended {}),
        ];
        let spans = [
            phase_span("b", 1100, Some(1200)),
            phase_span("a", 1300, Some(1400)),
        ];
        let (summary, _) = summarize(&row(), &phases, &spans, &[], &[], None);
        let names: Vec<&str> = summary.phases.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["b", "a"]);
    }

    #[test]
    fn a_run_with_no_phases_has_none() {
        let (summary, rounds) = summarize(&row(), &[], &[], &[], &[], None);
        assert!(summary.phases.is_empty() && rounds.is_empty());
    }

    #[test]
    fn run_spend_counts_every_phase_fanout_instance_and_resumed_session_once() {
        let money = |amount: f64| {
            Some(Money {
                amount,
                currency: "USD".to_string(),
            })
        };
        let usage_row = |phase: &str, turn: Option<i64>, scope: UsageScope, cost: Option<f64>| {
            UsageRow {
                phase: phase.to_string(),
                turn,
                usage: Usage {
                    scope,
                    quality: UsageQuality::Exact,
                    input: None,
                    output: None,
                    cache_read: None,
                    cache_write: None,
                    cache_write_1h: None,
                    cache_write_5m: None,
                    thought: None,
                    context_used: None,
                    context_size: None,
                    cost: cost.and_then(money),
                    model_time_ms: None,
                    first_answer_ms: None,
                    model: None,
                },
            }
        };
        // Phase 1 (`make`): turn 1 ($0.40) + cumulative RunningTotal ($0.40) + resumed turn 2 ($0.20)
        // + cumulative RunningTotal ($0.60) + partial Step ($9.99 ignored).
        // Fan-out phase (`review`): instance A ($0.35) + instance B ($0.30) + compaction ($0.05).
        // Cumulative = 0.40 + 0.20 + 0.35 + 0.30 + 0.05 = 1.30 (crosses a $1.00 total inside fan-out).
        let usage = [
            usage_row("make", Some(1), UsageScope::Turn, Some(0.40)),
            usage_row("make", Some(1), UsageScope::RunningTotal, Some(0.40)),
            usage_row("make", Some(2), UsageScope::Turn, Some(0.20)),
            usage_row("make", Some(2), UsageScope::RunningTotal, Some(0.60)),
            usage_row("make", Some(3), UsageScope::Step, Some(9.99)),
            usage_row("review/a", Some(4), UsageScope::Turn, Some(0.35)),
            usage_row("review/a", Some(4), UsageScope::RunningTotal, Some(0.35)),
            usage_row("review/b", Some(5), UsageScope::Turn, Some(0.30)),
            usage_row("review/b", Some(5), UsageScope::RunningTotal, Some(0.30)),
            usage_row("review/b", Some(6), UsageScope::Compaction, Some(0.05)),
        ];
        // Under $1.00 before fan-out instance B finishes; over $1.00 once all fan-out rows are counted.
        let before_b = run_spend(&[], &usage[..7]).unwrap();
        assert!((before_b - 0.95).abs() < 1e-9, "{before_b}");
        let total = run_spend(&[], &usage).unwrap();
        assert!((total - 1.30).abs() < 1e-9, "{total}");
        // Individual instance spends stay isolated.
        assert!((spend_of("review/a", &[], &usage).unwrap() - 0.35).abs() < 1e-9);
        assert!((spend_of("review/b", &[], &usage).unwrap() - 0.35).abs() < 1e-9);
    }
}
