//! The rows of `run.usage` (ts-0562-us): one run's stored calls and spans as dated figures. Each figure has its own
//! time, so a run across midnight counts on both days.

use crate::file_run::{is_report_retry, phase_of};
use crate::metrics_store::{Span, SpanKind, UsagePoint, WaitKind};
use crate::run_store::RunRow;
use collide_core::owner::UsageStep;
use std::collections::BTreeMap;

/// A run, with what the store's run row does not say.
pub struct UsageRun<'a> {
    pub row: &'a RunRow,
    pub epic: Option<String>,
    /// When its work was merged, or `None` while it was not.
    pub merged_ms: Option<u64>,
    /// When its work was thrown away, or `None` while it was not.
    pub discarded_ms: Option<u64>,
}

/// One step for each call, then each phase's agent time and waits, dated when they happened. A run's time from its end
/// to the merge or the discard was spent waiting for the person.
pub fn steps(run: &UsageRun<'_>, spans: &[Span], points: &[UsagePoint]) -> Vec<UsageStep> {
    // A phase is all its rounds: `name` here is the phase, not a round of it.
    let entered = |name: &str| {
        spans
            .iter()
            .filter(|span| span.kind == SpanKind::Phase)
            .filter_map(|span| span.phase.as_deref())
            .filter(|id| phase_of(id) == name && !is_report_retry(id))
            .count()
    };
    let accepted = run.merged_ms.is_some();
    let first_time = accepted
        && spans
            .iter()
            .filter(|span| span.kind == SpanKind::Phase)
            .filter_map(|span| span.phase.as_deref())
            .all(|id| entered(phase_of(id)) <= 1);
    let last_model = |matches: &dyn Fn(&str) -> bool| {
        points
            .iter()
            .filter(|point| matches(&point.phase))
            .filter_map(|point| point.model.clone())
            .next_back()
    };
    let model_of = |name: &str| last_model(&|id| phase_of(id) == name);
    let step = |phase: &str, at_ms: i64| UsageStep {
        run: run.row.run.clone(),
        board: run.row.board.clone(),
        epic: run.epic.clone(),
        workflow: run.row.workflow.clone(),
        phase: phase.to_string(),
        model: model_of(phase),
        accepted: false,
        first_time: false,
        phase_first_time: entered(phase) <= 1,
        at_ms: at_ms.max(0) as u64,
        ..UsageStep::default()
    };

    // A turn's model time is on its own line and covers its other calls (a helper, a compaction), so their output
    // counts toward its speed. A turn with no model time counts nothing: its tokens would have no time.
    // chisle: the other calls may be another model's; split by model if a row ever carries its own time.
    let turn_of = |point: &UsagePoint| point.turn.map(|turn| (point.phase.clone(), turn));
    let mut written: BTreeMap<(String, i64), u64> = BTreeMap::new();
    for point in points {
        if let (Some(key), Some(output)) = (turn_of(point), point.output) {
            *written.entry(key).or_default() += output;
        }
    }
    let mut steps: Vec<UsageStep> = points
        .iter()
        .map(|point| UsageStep {
            speed_tokens: point.model_ms.and_then(|_| match turn_of(point) {
                Some(key) => written.get(&key).copied(),
                None => point.output,
            }),
            first_ms: point.first_ms,
            model: point
                .model
                .clone()
                .or_else(|| last_model(&|id| id == point.phase))
                .or_else(|| model_of(phase_of(&point.phase))),
            cost_usd: point.cost_usd,
            tokens: point.tokens,
            output_tokens: point.output,
            model_ms: point.model_ms,
            ..step(phase_of(&point.phase), point.wall_ms)
        })
        .collect();
    let mut names: Vec<&str> = Vec::new();
    for name in spans
        .iter()
        .filter_map(|span| span.phase.as_deref().map(phase_of))
    {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    for name in names {
        steps.extend(timed(spans, name).into_iter().map(|time| UsageStep {
            agent_ms: time.agent_ms,
            wait_ms: time.wait_ms,
            ..step(name, time.at_ms)
        }));
    }
    // From the run's end to the merge or the discard, it waited for the person's review.
    let last = spans.iter().rev().find_map(|span| span.phase.as_deref());
    if let (Some(decided), Some(ended), Some(phase)) =
        (run.merged_ms.or(run.discarded_ms), run.row.ended_ms, last)
    {
        let ms = |at: u64| i64::try_from(at).unwrap_or(i64::MAX);
        steps.extend(
            slices(ms(ended), ms(decided)).map(|(at, length)| UsageStep {
                wait_ms: Some(length),
                ..step(phase_of(phase), at)
            }),
        );
    }
    // Count acceptance once, in the period of the merge (ts-0562-us r3-A-1).
    if let Some(merged_at) = run.merged_ms {
        let phase = last.map(phase_of).unwrap_or("build");
        steps.push(UsageStep {
            accepted: true,
            first_time,
            ..step(phase, i64::try_from(merged_at).unwrap_or(i64::MAX))
        });
    }
    steps
}

/// Every timezone's midnight, and each of its hours, is a multiple of this from the epoch.
// chisle: a row for each quarter hour waited; take the client's timezone if a long wait makes too many rows.
const SLICE_MS: i64 = 15 * 60 * 1000;

/// The parts of `from..to` on each side of the slice boundaries, each with its start and length.
fn slices(from: i64, to: i64) -> impl Iterator<Item = (i64, u64)> {
    let mut at = from;
    std::iter::from_fn(move || {
        (at < to).then(|| {
            let start = at;
            at = to.min((start.div_euclid(SLICE_MS) + 1) * SLICE_MS);
            (start, (at - start) as u64)
        })
    })
}

/// The intervals in order, with those that overlap made one.
fn union(mut intervals: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    intervals.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (from, to) in intervals {
        match merged.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => merged.push((from, to)),
        }
    }
    merged
}

#[derive(Default)]
struct Timed {
    at_ms: i64,
    agent_ms: Option<u64>,
    wait_ms: Option<u64>,
}

/// A phase's agent time and waits for the person, each in the slice it happened in. A span that is open, or whose
/// length the clock cannot give (a reboot), has none.
fn timed(spans: &[Span], phase: &str) -> Vec<Timed> {
    let own = |kind| {
        spans.iter().filter(move |span| {
            span.kind == kind && span.phase.as_deref().map(phase_of) == Some(phase)
        })
    };
    let waits: Vec<Span> = own(SpanKind::Wait).cloned().collect();
    let mut slots: BTreeMap<i64, Timed> = BTreeMap::new();
    let mut add = |from: i64, to: i64, waited: bool| {
        for (at, length) in slices(from, to) {
            let slot = slots.entry(at.div_euclid(SLICE_MS)).or_insert(Timed {
                at_ms: at,
                ..Timed::default()
            });
            let sum = if waited {
                &mut slot.wait_ms
            } else {
                &mut slot.agent_ms
            };
            *sum = Some(sum.unwrap_or(0) + length);
        }
    };

    for span in own(SpanKind::Phase) {
        let Some(end) = span.ended_ns else { continue };
        if crate::metrics::span_times(span, &waits, 0)
            .active_ns()
            .is_none()
        {
            continue;
        }
        let wall = |ns: u64| span.started_wall_ms + ((ns - span.started_ns) / 1_000_000) as i64;
        let inside = waits.iter().filter_map(|wait| {
            let from = wait.started_ns.max(span.started_ns);
            let to = wait.ended_ns.unwrap_or(0).min(end);
            (from < to).then_some((from, to))
        });
        let mut from = span.started_ns;
        for (wait_from, wait_to) in union(inside.collect()) {
            add(wall(from), wall(wait_from), false);
            from = wait_to;
        }
        add(wall(from), wall(end), false);
    }

    // Usage limits and sleep are not waits for the person.
    let person = own(SpanKind::Wait)
        .filter(|span| {
            matches!(
                span.wait,
                Some(WaitKind::Permission | WaitKind::Person | WaitKind::Budget | WaitKind::Disk)
            )
        })
        .filter_map(|span| {
            let from = u64::try_from(span.started_wall_ms).ok()?;
            let length = span.ended_ns?.checked_sub(span.started_ns)? / 1_000_000;
            Some((from, from + length))
        });
    for (from, to) in union(person.collect()) {
        add(from as i64, to as i64, true);
    }
    slots.into_values().collect()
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
            discarded_ms: None,
        };
        let got = steps(&run, &[phase(1, 0), phase(2, 3_000)], &[]);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].agent_ms, Some(4_000));
        assert_eq!(got[1].wait_ms, Some(3_000));
        assert!(!got[0].accepted && !got[0].first_time && !got[0].phase_first_time);
        assert!(got[2].accepted && !got[2].first_time && got[2].at_ms == 8_000);
    }

    #[test]
    fn every_round_of_a_phase_is_one_phase() {
        let row = row();
        let run = UsageRun {
            row: &row,
            epic: None,
            merged_ms: Some(5_000),
            discarded_ms: None,
        };
        let named = |name: &str, at| Span {
            phase: Some(name.to_string()),
            ..phase(1, at)
        };
        for (first, later) in [("review", "rev.2"), ("build", "build.2")] {
            let got = steps(&run, &[named(first, 0), named(later, 3_000)], &[]);
            assert!(got.iter().all(|step| step.phase == first));
            assert!(got.iter().all(|s| !s.first_time && !s.phase_first_time));
            assert_eq!(
                got.iter().filter_map(|step| step.agent_ms).sum::<u64>(),
                4_000
            );
        }
        // A second try at a round's report is not another round.
        let got = steps(&run, &[named("review", 0), named("rev.f", 3_000)], &[]);
        assert!(got.iter().all(|s| s.phase == "review"));
        let accepted: Vec<&UsageStep> = got.iter().filter(|s| s.accepted).collect();
        assert_eq!(accepted.len(), 1);
        assert!(accepted[0].first_time && accepted[0].at_ms == 5_000);
        assert!(got.iter().filter(|s| !s.accepted).all(|s| !s.first_time));
    }

    #[test]
    fn a_run_with_no_cost_reported_has_none_rather_than_zero() {
        let row = row();
        let run = UsageRun {
            row: &row,
            epic: None,
            merged_ms: None,
            discarded_ms: None,
        };
        let got = steps(&run, &[phase(1, 0)], &[]);
        assert_eq!((got[0].cost_usd, got[0].accepted), (None, false));
    }

    fn wait(kind: WaitKind, started_wall_ms: i64, length_ms: u64) -> Span {
        Span {
            kind: SpanKind::Wait,
            wait: Some(kind),
            ended_wall_ms: Some(started_wall_ms + length_ms as i64),
            ended_ns: Some(length_ms * 1_000_000),
            ..phase(9, started_wall_ms)
        }
    }

    #[test]
    fn time_is_dated_when_it_happened_across_midnight_and_a_later_round() {
        const DAY: i64 = 86_400_000;
        let row = row();
        let run = UsageRun {
            row: &row,
            epic: None,
            merged_ms: None,
            discarded_ms: None,
        };
        // One second each side of midnight, then a second round two days on.
        let spans = [phase(1, DAY - 1_000), phase(2, 3 * DAY)];
        let got: Vec<_> = steps(&run, &spans, &[])
            .iter()
            .map(|step| (step.at_ms as i64, step.agent_ms))
            .collect();
        assert_eq!(
            got,
            [
                (DAY - 1_000, Some(1_000)),
                (DAY, Some(1_000)),
                (3 * DAY, Some(2_000))
            ]
        );
    }

    #[test]
    fn every_wait_on_the_person_counts_once_and_a_limit_or_sleep_does_not() {
        let mut row = row();
        row.ended_ms = Some(100_000);
        let run = UsageRun {
            row: &row,
            epic: None,
            merged_ms: None,
            discarded_ms: Some(107_000),
        };
        let spans = [
            phase(1, 0),
            wait(WaitKind::Budget, 10_000, 1_000),
            wait(WaitKind::Disk, 20_000, 2_000),
            // Overlaps the disk wait by one second.
            wait(WaitKind::Person, 21_000, 3_000),
            wait(WaitKind::UsageLimit, 30_000, 50_000),
            wait(WaitKind::Sleep, 80_000, 9_000),
        ];
        let waited: u64 = steps(&run, &spans, &[])
            .iter()
            .filter_map(|step| step.wait_ms)
            .sum();
        assert_eq!(waited, 1_000 + 4_000 + 7_000);
    }

    #[test]
    fn a_turns_speed_counts_all_its_output_and_none_of_an_untimed_turns() {
        let row = row();
        let run = UsageRun {
            row: &row,
            epic: None,
            merged_ms: None,
            discarded_ms: None,
        };
        let call = |turn, output, model_ms| UsagePoint {
            phase: "build".to_string(),
            wall_ms: 0,
            model: None,
            cost_usd: None,
            tokens: None,
            output: Some(output),
            model_ms,
            first_ms: None,
            turn: Some(turn),
        };
        let got = steps(
            &run,
            &[],
            &[
                call(1, 20, None),
                call(1, 100, Some(2_000)),
                call(2, 500, None),
            ],
        );
        let speed: Vec<_> = got.iter().map(|step| step.speed_tokens).collect();
        assert_eq!(speed, [None, Some(120), None]);
    }
}
