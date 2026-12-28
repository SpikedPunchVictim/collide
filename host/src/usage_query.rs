//! The rows of `run.usage` (ts-0562-us): one run's stored calls and spans as dated figures. Each figure has its own
//! time, so a run across midnight counts on both days.

use crate::metrics_store::{Span, SpanKind, UsagePoint, WaitKind};
use crate::run_store::RunRow;
use collide_core::owner::UsageStep;
use std::collections::HashSet;

/// A run, with what the store's run row does not say.
pub struct UsageRun<'a> {
    pub row: &'a RunRow,
    pub epic: Option<String>,
    /// When its work was merged, or `None` while it was not.
    pub merged_ms: Option<u64>,
}

/// One step for each call, then one for each phase that has a span, with the phase's agent time and waits. A merged
/// run's time from its end to the merge was spent waiting for the person, and is a step of its own.
pub fn steps(run: &UsageRun<'_>, spans: &[Span], points: &[UsagePoint]) -> Vec<UsageStep> {
    let entered = |name: &str| {
        spans
            .iter()
            .filter(|span| span.kind == SpanKind::Phase && span.phase.as_deref() == Some(name))
            .count()
    };
    let accepted = run.merged_ms.is_some();
    let first_time = accepted
        && spans
            .iter()
            .filter(|span| span.kind == SpanKind::Phase)
            .filter_map(|span| span.phase.as_deref())
            .all(|name| entered(name) == 1);
    let model_of = |name: &str| {
        points
            .iter()
            .filter(|point| point.phase == name)
            .filter_map(|point| point.model.clone())
            .next_back()
    };
    let step = |phase: &str, at_ms: i64| UsageStep {
        run: run.row.run.clone(),
        board: run.row.board.clone(),
        epic: run.epic.clone(),
        workflow: run.row.workflow.clone(),
        phase: phase.to_string(),
        model: model_of(phase),
        accepted,
        first_time,
        phase_first_time: entered(phase) <= 1,
        at_ms: at_ms.max(0) as u64,
        ..UsageStep::default()
    };

    let mut steps: Vec<UsageStep> = points
        .iter()
        .map(|point| UsageStep {
            model: point.model.clone().or_else(|| model_of(&point.phase)),
            cost_usd: point.cost_usd,
            tokens: point.tokens,
            output_tokens: point.output,
            model_ms: point.model_ms,
            ..step(&point.phase, point.wall_ms)
        })
        .collect();
    let times = crate::run_record::recorded_phases(spans, &[], &HashSet::new());
    for time in times {
        let own = |span: &&Span| span.phase.as_deref() == Some(time.phase.as_str());
        let Some(at) = spans.iter().find(own).map(|span| span.started_wall_ms) else {
            continue;
        };
        let person: Vec<u64> = spans
            .iter()
            .filter(own)
            .filter(|span| matches!(span.wait, Some(WaitKind::Permission | WaitKind::Person)))
            .filter_map(|span| Some(span.ended_ns?.checked_sub(span.started_ns)? / 1_000_000))
            .collect();
        steps.push(UsageStep {
            agent_ms: time.active_ms,
            wait_ms: (!person.is_empty()).then(|| person.iter().sum()),
            ..step(&time.phase, at)
        });
    }
    if let (Some(merged), Some(ended), Some(last)) = (run.merged_ms, run.row.ended_ms, steps.last())
    {
        let phase = last.phase.clone();
        steps.push(UsageStep {
            wait_ms: Some(merged.saturating_sub(ended)),
            ..step(&phase, i64::try_from(merged).unwrap_or(i64::MAX))
        });
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use collide_core::state::RunState;

    fn row() -> RunRow {
        RunRow {
            run: "r".to_string(),
            board: None,
            line: String::new(),
            workflow: "w".to_string(),
            state: RunState::Failed {},
            opened_seq: 1,
            started_ms: 0,
            ended_ms: Some(5_000),
            tasks: Vec::new(),
            task_file: None,
        }
    }

    fn phase(id: i64, started_wall_ms: i64) -> Span {
        Span {
            id,
            run: "r".to_string(),
            phase: Some("build".to_string()),
            parent: None,
            kind: SpanKind::Phase,
            wait: None,
            item: None,
            started_wall_ms,
            started_ns: 0,
            ended_wall_ms: Some(started_wall_ms + 2_000),
            ended_ns: Some(2_000_000_000),
            outcome: None,
        }
    }

    #[test]
    fn a_merged_runs_wait_and_a_phase_entered_twice_are_counted() {
        let row = row();
        let run = UsageRun {
            row: &row,
            epic: None,
            merged_ms: Some(8_000),
        };
        let got = steps(&run, &[phase(1, 0), phase(2, 3_000)], &[]);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].agent_ms, Some(4_000));
        assert_eq!(got[1].wait_ms, Some(3_000));
        assert!(got[0].accepted && !got[0].first_time && !got[0].phase_first_time);
    }

    #[test]
    fn a_run_with_no_cost_reported_has_none_rather_than_zero() {
        let row = row();
        let run = UsageRun {
            row: &row,
            epic: None,
            merged_ms: None,
        };
        let got = steps(&run, &[phase(1, 0)], &[]);
        assert_eq!((got[0].cost_usd, got[0].accepted), (None, false));
    }
}
