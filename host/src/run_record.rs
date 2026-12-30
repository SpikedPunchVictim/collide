//! The record of a file-task run (`run.record`; ts-0069-bn; 0.13, Missing is not zero): what `collide run` prints at the
//! end of a run, and when it reattaches to one. It is read from the store's metrics tables ([`crate::metrics_store`])
//! and the phase's record ([`crate::store::PhaseRecord`]); nothing here is stored again.
//!
//! **One line for each model call.** A `Turn` usage row is a turn, a `Compaction` row and an `OtherCalls` row are
//! model calls of their own, and none is summed into another ([`crate::metrics::usage_totals`]'s rule). A figure the row
//! lacks is absent in the line, so the CLI says "not reported" and never prints a zero.
//!
//! **Wall time is Collide's own.** A turn span exists for each turn the daemon sent. Usage rows are tagged with the turn
//! span that is open when the daemon polls the agent's stream, so a poll that finds several turns' rows (a session
//! that answers a `/compact` and a blocked prompt at once) tags all of them with one span. The span's length therefore
//! goes to the first `Turn` row that names it, and the others have no wall time: Collide did not send those turns and
//! has no clock of its own for them.
//!
//! **A turn cut before its `result`** (a phase stopped or killed) has no `Turn` row. Its `Step` rows, one for each
//! response the agent got to, are the tokens it did spend: their input and cache counts are summed into one `step`
//! line with `partial` quality, whose output, cost and model time are absent.

use crate::metrics::span_times;
use crate::metrics_store::{
    ColdReturnRow, CompactionRow, FindingRow, PhaseEndRow, Span, SpanKind, ToolSignalRow, UsageRow,
};
use collide_core::agent::{UsageQuality, UsageScope};
use collide_core::owner::{
    RecordedCall, RecordedColdReturn, RecordedCompaction, RecordedFinding, RecordedOversizedOutput,
    RecordedPhase, RecordedPhaseContext, RecordedRepeatedFailure,
};
use std::collections::{HashMap, HashSet};

fn ms(ns: Option<u64>) -> Option<u64> {
    ns.map(|ns| ns / 1_000_000)
}

/// The wall time of the run's span, in milliseconds, or `None` when the clock cannot give it.
pub fn run_wall_ms(spans: &[Span], now_ns: u64) -> Option<u64> {
    let run = spans.iter().find(|span| span.kind == SpanKind::Run)?;
    ms(span_times(run, spans, now_ns).elapsed_ns)
}

fn sum(rows: &[&UsageRow], figure: impl Fn(&UsageRow) -> Option<u64>) -> Option<u64> {
    rows.iter()
        .filter_map(|row| figure(row))
        .fold(None, |total, value| Some(total.unwrap_or(0) + value))
}

/// The length of the spans together, or `None` when one is still open or the clock cannot measure it.
fn closed_ns<'a>(spans: impl Iterator<Item = &'a Span>) -> Option<u64> {
    spans
        .map(|span| span.ended_ns?.checked_sub(span.started_ns))
        .try_fold(0, |total, length| Some(total + length?))
}

/// What each phase took: its time from its spans, as `scripts/dogfood.ts` counts it, and its CPU, memory and disk from
/// how its attempts ended. A paused attempt with no exit totals is left out: its process's totals come with its end.
/// A phase in `running` has an attempt with no row yet, so its CPU and memory are absent.
pub fn recorded_phases(
    spans: &[Span],
    ends: &[PhaseEndRow],
    running: &HashSet<String>,
) -> Vec<RecordedPhase> {
    let mut names: Vec<&str> = Vec::new();
    let spanned = |kind| {
        spans
            .iter()
            .filter(move |span| span.kind == kind)
            .filter_map(|span| span.phase.as_deref())
    };
    // A run can be stopped while a phase waits to start, so a phase can have a wait and nothing else.
    for name in spanned(SpanKind::Phase)
        .chain(ends.iter().map(|end| end.phase.as_str()))
        .chain(spanned(SpanKind::Wait))
    {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
        .into_iter()
        .map(|name| {
            let own = |kind| {
                spans
                    .iter()
                    .filter(move |span| span.kind == kind && span.phase.as_deref() == Some(name))
            };
            let phase_ns = own(SpanKind::Phase)
                .next()
                .and_then(|_| closed_ns(own(SpanKind::Phase)));
            let times = phase_ns.zip(closed_ns(own(SpanKind::Wait)));
            // Every finished wait counts, whether or not the phase ran. With none finished, zero is known only for a
            // phase that ran and never waited.
            let finished = || own(SpanKind::Wait).filter(|span| span.ended_ns.is_some());
            let wait_ns = if finished().next().is_some() {
                closed_ns(finished())
            } else {
                phase_ns
                    .filter(|_| own(SpanKind::Wait).next().is_none())
                    .map(|_| 0)
            };
            // Only the part of a wait inside a phase span is taken from it: a phase can wait before its span opens.
            let waits: Vec<Span> = own(SpanKind::Wait).cloned().collect();
            let active_ns: Option<u64> = times.and_then(|_| {
                own(SpanKind::Phase)
                    .map(|span| span_times(span, &waits, 0).active_ns())
                    .sum()
            });
            let ended: Vec<&PhaseEndRow> = ends.iter().filter(|end| end.phase == name).collect();
            // Stores hold a second row for a paused phase that was then stopped, with the paused process's totals
            // again: it is one process, so it counts once.
            let repeats = |at: usize| {
                at > 0
                    && ended[at - 1].state == "paused"
                    && ended[at].state != "paused"
                    && ended[at].cpu_us.is_some()
                    && ended[at].cpu_us == ended[at - 1].cpu_us
                    && ended[at].max_rss_bytes == ended[at - 1].max_rss_bytes
            };
            let exits: Vec<&PhaseEndRow> = if running.contains(name) {
                Vec::new()
            } else {
                ended
                    .iter()
                    .enumerate()
                    .filter(|(at, end)| {
                        !repeats(*at) && (end.state != "paused" || end.cpu_us.is_some())
                    })
                    .map(|(_, end)| *end)
                    .collect()
            };
            // One attempt with no totals makes the phase's unknown: a sum of the others would read as all of it.
            let cpu_us: Option<Vec<u64>> = exits.iter().map(|end| end.cpu_us).collect();
            // A process has some resident memory, so a zero is a reading that failed.
            let rss: Option<Vec<u64>> = exits
                .iter()
                .map(|end| end.max_rss_bytes.filter(|bytes| *bytes > 0))
                .collect();
            RecordedPhase {
                phase: name.to_string(),
                active_ms: ms(active_ns),
                wait_ms: ms(wait_ns),
                cpu_ms: cpu_us
                    .filter(|all| !all.is_empty())
                    .map(|all| all.iter().sum::<u64>() / 1000),
                max_rss_bytes: rss.and_then(|all| all.into_iter().max()),
                workspace_bytes: ended.iter().rev().find_map(|end| end.workspace_bytes),
                never_ran: !running.contains(name)
                    && own(SpanKind::Phase).next().is_none()
                    && ended
                        .iter()
                        .all(|end| end.cpu_us.is_none() && end.max_rss_bytes.is_none()),
                context: None,
            }
        })
        .collect()
}

/// Attaches context metrics and detector inputs (0.13, ts-0443-yp) to each phase in `phases`, adding an entry for any
/// phase that has context rows without a span or end row. Missing figures stay `None`, never 0.
pub fn attach_phase_contexts(
    phases: &mut Vec<RecordedPhase>,
    usage_rows: &[UsageRow],
    compactions: &[CompactionRow],
    cold_returns: &[ColdReturnRow],
    findings: &[FindingRow],
    tool_signals: &[ToolSignalRow],
) {
    let mut order: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |phase: &str| {
        if seen.insert(phase.to_string()) {
            order.push(phase.to_string());
        }
    };
    for u in usage_rows {
        push(&u.phase);
    }
    for c in compactions {
        push(&c.phase);
    }
    for c in cold_returns {
        push(&c.phase);
    }
    for f in findings {
        push(&f.phase);
    }
    for t in tool_signals {
        push(&t.phase);
    }

    // Track compaction usage rows by `(phase, turn)` to match cost in any currency without double-counting.
    let mut compaction_costs: HashMap<(&str, Option<i64>), Vec<Option<collide_core::agent::Money>>> =
        HashMap::new();
    for u in usage_rows {
        if u.usage.scope == UsageScope::Compaction {
            compaction_costs
                .entry((u.phase.as_str(), u.turn))
                .or_default()
                .push(u.usage.cost.clone());
        }
    }

    let mut by_phase: HashMap<String, RecordedPhaseContext> = HashMap::new();
    for name in &order {
        let mut ctx = RecordedPhaseContext::default();
        // Start weight is the first `step` response's context; peak is the largest reported context in the phase.
        for u in usage_rows.iter().filter(|u| u.phase == *name) {
            if let Some(used) = u.usage.context_used {
                if u.usage.scope == UsageScope::Step && ctx.start_weight.is_none() {
                    ctx.start_weight = Some(used);
                }
                ctx.peak_context = Some(ctx.peak_context.map_or(used, |peak| peak.max(used)));
            }
        }
        let mut used_cost_idx: HashMap<(&str, Option<i64>), usize> = HashMap::new();
        for c in compactions.iter().filter(|c| c.phase == *name) {
            let key = (c.phase.as_str(), c.turn);
            let cost = compaction_costs.get(&key).and_then(|list| {
                let idx = *used_cost_idx.get(&key).unwrap_or(&0);
                used_cost_idx.insert(key, idx + 1);
                list.get(idx).cloned().flatten()
            });
            ctx.compactions.push(RecordedCompaction {
                trigger: c.trigger.clone(),
                tokens_before: c.tokens_before,
                tokens_after: c.tokens_after,
                duration_ms: c.duration_ms,
                mid_task: c.mid_task,
                wall_ms: c.wall_ms.max(0) as u64,
                cost,
            });
        }
        for c in cold_returns.iter().filter(|c| c.phase == *name) {
            ctx.cold_returns.push(RecordedColdReturn {
                cause: c.cause.clone(),
                idle_ms: c.idle_ms,
                wall_ms: c.wall_ms.max(0) as u64,
                context_before: c.context_before,
            });
        }
        let flush_streak =
            |out: &mut Vec<RecordedRepeatedFailure>, cmd: &str, rows: &[&ToolSignalRow]| {
                if rows.len() >= 2 {
                    let repeated_ms = rows[1..]
                        .iter()
                        .map(|t| match (t.started_ms, t.ended_ms) {
                            (Some(s), Some(e)) if e >= s => Some((e - s) as u64),
                            _ => None,
                        })
                        .try_fold(0u64, |acc, d| Some(acc + d?));
                    out.push(RecordedRepeatedFailure {
                        command: cmd.to_string(),
                        failures: rows.len() as u64,
                        repeated_ms,
                    });
                }
            };
        let mut failed_cmds: HashMap<&str, Vec<&ToolSignalRow>> = HashMap::new();
        let mut failed_cmd_order: Vec<&str> = Vec::new();
        for t in tool_signals.iter().filter(|t| t.phase == *name) {
            if t.oversized {
                let duration_ms = match (t.started_ms, t.ended_ms) {
                    (Some(s), Some(e)) if e >= s => Some((e - s) as u64),
                    _ => None,
                };
                ctx.oversized_outputs.push(RecordedOversizedOutput {
                    call_id: t.call_id.clone(),
                    tool: t.tool.clone(),
                    bytes: t.bytes,
                    duration_ms,
                });
            }
            if !t.refused
                && t.failed == Some(false)
                && t.ended_ms.is_some()
                && matches!(t.kind.as_deref(), Some("edit" | "delete" | "move"))
            {
                for cmd in failed_cmd_order.drain(..) {
                    if let Some(rows) = failed_cmds.remove(cmd) {
                        flush_streak(&mut ctx.repeated_failures, cmd, &rows);
                    }
                }
                failed_cmds.clear();
            } else if let Some(cmd) = t.command.as_deref() {
                if t.failed == Some(true) && !t.refused {
                    let bucket = failed_cmds.entry(cmd).or_insert_with(|| {
                        failed_cmd_order.push(cmd);
                        Vec::new()
                    });
                    bucket.push(t);
                } else if t.failed == Some(false) && !t.refused && t.ended_ms.is_some() {
                    if let Some(rows) = failed_cmds.remove(cmd) {
                        failed_cmd_order.retain(|c| *c != cmd);
                        flush_streak(&mut ctx.repeated_failures, cmd, &rows);
                    }
                }
            }
        }
        for cmd in failed_cmd_order {
            if let Some(rows) = failed_cmds.remove(cmd) {
                flush_streak(&mut ctx.repeated_failures, cmd, &rows);
            }
        }
        for f in findings.iter().filter(|f| f.phase == *name) {
            ctx.findings.push(RecordedFinding {
                turn: f.turn,
                detector: f.detector.clone(),
                name: f.name.clone(),
                event: f.event.clone(),
                tool_call_id: f.tool_call_id.clone(),
                cause: f.cause.clone(),
                cost: f.cost.clone(),
                cost_basis: f.cost_basis.clone(),
            });
        }
        by_phase.insert(name.clone(), ctx);
    }

    for p in phases.iter_mut() {
        if let Some(ctx) = by_phase.remove(&p.phase) {
            p.context = Some(ctx);
        }
    }
    for name in order {
        if let Some(ctx) = by_phase.remove(&name) {
            phases.push(RecordedPhase {
                phase: name,
                context: Some(ctx),
                ..RecordedPhase::default()
            });
        }
    }
}

/// The model calls of a run's one phase, in the order they were recorded.
pub fn recorded_calls(spans: &[Span], rows: &[UsageRow], now_ns: u64) -> Vec<RecordedCall> {
    let turns: HashMap<i64, &Span> = spans
        .iter()
        .filter(|span| span.kind == SpanKind::Turn)
        .map(|span| (span.id, span))
        .collect();
    let wall = |id: i64| {
        turns
            .get(&id)
            .and_then(|turn| ms(span_times(turn, spans, now_ns).elapsed_ns))
    };
    // A turn span that a `Turn` row names has its tokens from `result.usage`: its steps are the same tokens again.
    let with_turn_row: HashSet<i64> = rows
        .iter()
        .filter(|row| row.usage.scope == UsageScope::Turn)
        .filter_map(|row| row.turn)
        .collect();
    // The last step of a turn that was cut, which is where its line goes.
    let mut last_step: HashMap<i64, usize> = HashMap::new();
    for (at, row) in rows.iter().enumerate() {
        if let (UsageScope::Step, Some(turn)) = (row.usage.scope, row.turn)
            && !with_turn_row.contains(&turn)
        {
            last_step.insert(turn, at);
        }
    }
    let mut walled: HashSet<i64> = HashSet::new();
    let mut calls = Vec::new();
    for (at, row) in rows.iter().enumerate() {
        let usage = &row.usage;
        match usage.scope {
            UsageScope::Turn | UsageScope::Compaction | UsageScope::OtherCalls => {
                let wall_ms = match (usage.scope, row.turn) {
                    (UsageScope::Turn, Some(turn)) if walled.insert(turn) => wall(turn),
                    _ => None,
                };
                calls.push(RecordedCall {
                    phase: row.phase.clone(),
                    scope: usage.scope,
                    quality: usage.quality,
                    wall_ms,
                    model_ms: usage.model_time_ms,
                    input: usage.input,
                    output: usage.output,
                    cache_read: usage.cache_read,
                    cache_write: usage.cache_write,
                    cost: usage.cost.clone(),
                });
            }
            UsageScope::Step => {
                let Some(turn) = row.turn else { continue };
                if last_step.get(&turn) != Some(&at) {
                    continue;
                }
                let steps: Vec<&UsageRow> = rows
                    .iter()
                    .filter(|r| r.usage.scope == UsageScope::Step && r.turn == Some(turn))
                    .collect();
                calls.push(RecordedCall {
                    phase: row.phase.clone(),
                    scope: UsageScope::Step,
                    quality: UsageQuality::Partial,
                    wall_ms: wall(turn),
                    model_ms: None,
                    input: sum(&steps, |r| r.usage.input),
                    output: None,
                    cache_read: sum(&steps, |r| r.usage.cache_read),
                    cache_write: sum(&steps, |r| r.usage.cache_write),
                    cost: None,
                });
            }
            UsageScope::RunningTotal => {}
        }
    }
    calls
}

#[cfg(test)]
mod tests {
    use super::*;
    use collide_core::agent::{Money, Usage};

    fn span(id: i64, kind: SpanKind, started_ns: u64, ended_ns: Option<u64>) -> Span {
        Span {
            id,
            run: "r".to_string(),
            phase: (kind != SpanKind::Run).then(|| "build".to_string()),
            parent: None,
            kind,
            wait: None,
            item: None,
            started_wall_ms: 0,
            started_ns,
            ended_wall_ms: None,
            ended_ns,
            outcome: None,
        }
    }

    fn usage(scope: UsageScope, quality: UsageQuality) -> Usage {
        Usage {
            scope,
            quality,
            input: None,
            output: None,
            cache_read: None,
            cache_write: None,
            cache_write_1h: None,
            cache_write_5m: None,
            thought: None,
            context_used: None,
            context_size: None,
            cost: None,
            model_time_ms: None,
            first_answer_ms: None,
            model: None,
        }
    }

    fn row(turn: Option<i64>, usage: Usage) -> UsageRow {
        UsageRow {
            phase: "build".to_string(),
            turn,
            usage,
        }
    }

    fn turn_usage(model: Option<u64>, cost: Option<f64>) -> Usage {
        Usage {
            input: Some(4),
            output: Some(270),
            cache_read: Some(46_000),
            cache_write: Some(38_000),
            cost: cost.map(|amount| Money {
                amount,
                currency: "USD".to_string(),
            }),
            model_time_ms: model,
            ..usage(UsageScope::Turn, UsageQuality::Exact)
        }
    }

    const SECOND: u64 = 1_000_000_000;

    #[test]
    fn a_turns_line_has_the_spans_wall_time_and_the_rows_own_figures() {
        let spans = [span(1, SpanKind::Turn, SECOND, Some(4 * SECOND))];
        let rows = [row(Some(1), turn_usage(Some(2300), Some(0.0084)))];
        let calls = recorded_calls(&spans, &rows, 10 * SECOND);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].wall_ms, Some(3000));
        assert_eq!(calls[0].model_ms, Some(2300));
        assert_eq!(calls[0].output, Some(270));
        assert_eq!(calls[0].cost.as_ref().map(|c| c.amount), Some(0.0084));
    }

    #[test]
    fn a_figure_the_row_lacks_stays_absent_and_is_never_zero() {
        let spans = [span(1, SpanKind::Turn, 0, Some(SECOND))];
        let rows = [row(
            Some(1),
            Usage {
                input: Some(2),
                ..usage(UsageScope::Turn, UsageQuality::Partial)
            },
        )];
        let call = &recorded_calls(&spans, &rows, SECOND)[0];
        assert_eq!(
            (
                call.output,
                call.cache_read,
                call.cost.clone(),
                call.model_ms
            ),
            (None, None, None, None)
        );
        assert_eq!(call.input, Some(2));
    }

    #[test]
    fn rows_tagged_with_one_turn_span_give_its_wall_time_to_the_first_turn_row_only() {
        let spans = [span(1, SpanKind::Turn, 0, Some(5 * SECOND))];
        let rows = [
            row(Some(1), turn_usage(Some(2300), Some(0.0084))),
            row(Some(1), usage(UsageScope::Compaction, UsageQuality::Exact)),
            row(Some(1), turn_usage(None, Some(0.0))),
            row(Some(1), turn_usage(Some(8000), Some(0.005))),
        ];
        let calls = recorded_calls(&spans, &rows, 9 * SECOND);
        let walls: Vec<Option<u64>> = calls.iter().map(|c| c.wall_ms).collect();
        assert_eq!(walls, [Some(5000), None, None, None]);
        let models: Vec<Option<u64>> = calls.iter().map(|c| c.model_ms).collect();
        assert_eq!(models, [Some(2300), None, None, Some(8000)]);
        assert_eq!(calls[1].scope, UsageScope::Compaction);
    }

    #[test]
    fn a_turn_cut_before_its_result_is_one_partial_line_from_its_steps() {
        let spans = [span(1, SpanKind::Turn, 0, Some(2 * SECOND))];
        let step = |input, cache_read, cache_write| {
            row(
                Some(1),
                Usage {
                    input: Some(input),
                    cache_read: Some(cache_read),
                    cache_write: Some(cache_write),
                    ..usage(UsageScope::Step, UsageQuality::Partial)
                },
            )
        };
        let rows = [step(2, 14_000, 18_000), step(2, 32_000, 20_000)];
        let calls = recorded_calls(&spans, &rows, 3 * SECOND);
        assert_eq!(calls.len(), 1);
        let call = &calls[0];
        assert_eq!(call.scope, UsageScope::Step);
        assert_eq!(call.quality, UsageQuality::Partial);
        assert_eq!(
            (call.input, call.cache_read, call.cache_write),
            (Some(4), Some(46_000), Some(38_000))
        );
        assert_eq!(
            (call.output, call.cost.clone(), call.model_ms),
            (None, None, None)
        );
        assert_eq!(call.wall_ms, Some(2000));
    }

    #[test]
    fn the_steps_of_a_turn_that_has_a_result_are_not_counted_again() {
        let spans = [span(1, SpanKind::Turn, 0, Some(SECOND))];
        let rows = [
            row(
                Some(1),
                Usage {
                    input: Some(2),
                    ..usage(UsageScope::Step, UsageQuality::Partial)
                },
            ),
            row(Some(1), turn_usage(Some(1), Some(0.1))),
            row(
                Some(1),
                usage(UsageScope::RunningTotal, UsageQuality::Exact),
            ),
        ];
        let calls = recorded_calls(&spans, &rows, SECOND);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].scope, UsageScope::Turn);
    }

    #[test]
    fn a_span_the_clock_cannot_measure_gives_no_wall_time() {
        // Closed at a reading below its start: the continuous clock restarted with a boot.
        let spans = [span(1, SpanKind::Turn, 10 * SECOND, Some(SECOND))];
        let rows = [row(Some(1), turn_usage(Some(5), Some(0.1)))];
        assert_eq!(recorded_calls(&spans, &rows, 20 * SECOND)[0].wall_ms, None);
    }

    fn end(state: &str, cpu_us: Option<u64>, rss: Option<u64>, disk: Option<u64>) -> PhaseEndRow {
        PhaseEndRow {
            phase: "build".to_string(),
            state: state.to_string(),
            cpu_us,
            max_rss_bytes: rss,
            workspace_bytes: disk,
        }
    }

    #[test]
    fn a_phases_figures_are_its_waits_apart_and_its_exit_totals() {
        let spans = [
            span(1, SpanKind::Phase, 0, Some(10 * SECOND)),
            span(2, SpanKind::Wait, SECOND, Some(4 * SECOND)),
        ];
        let ends = [
            end("paused", None, None, Some(10)),
            end("ended", Some(2_500_000), Some(4096), Some(20)),
        ];
        assert_eq!(
            recorded_phases(&spans, &ends, &HashSet::new()),
            [RecordedPhase {
                phase: "build".to_string(),
                active_ms: Some(7000),
                wait_ms: Some(3000),
                cpu_ms: Some(2500),
                max_rss_bytes: Some(4096),
                workspace_bytes: Some(20),
                never_ran: false,
                context: None,
            }]
        );
    }

    #[test]
    fn a_wait_before_the_phase_started_is_not_taken_from_its_active_time() {
        let spans = [
            span(1, SpanKind::Wait, 0, Some(60 * SECOND)),
            span(2, SpanKind::Phase, 60 * SECOND, Some(70 * SECOND)),
        ];
        let phase = &recorded_phases(&spans, &[], &HashSet::new())[0];
        assert_eq!(
            (phase.active_ms, phase.wait_ms),
            (Some(10_000), Some(60_000))
        );
    }

    #[test]
    fn a_phases_unrecorded_figures_are_absent_and_not_zero() {
        let spans = [span(1, SpanKind::Phase, 0, None)];
        let ends = [
            end("failed", None, None, None),
            end("ended", Some(5), Some(0), None),
        ];
        let phases = recorded_phases(&spans, &ends, &HashSet::new());
        assert_eq!(
            phases,
            [RecordedPhase {
                phase: "build".to_string(),
                ..RecordedPhase::default()
            }]
        );
    }

    #[test]
    fn a_paused_then_stopped_phase_counts_its_process_once() {
        let spans = [span(1, SpanKind::Phase, 0, Some(SECOND))];
        let ends = [
            end("paused", Some(2_000_000), Some(4096), None),
            end("stopped", Some(2_000_000), Some(4096), Some(30)),
        ];
        let phase = &recorded_phases(&spans, &ends, &HashSet::new())[0];
        assert_eq!(phase.cpu_ms, Some(2000));
        assert_eq!(phase.workspace_bytes, Some(30));
    }

    #[test]
    fn a_resumed_running_phase_has_no_cpu_or_memory_and_a_paused_one_has_them() {
        let spans = [span(1, SpanKind::Phase, 0, None)];
        let ends = [end("paused", Some(2_000_000), Some(4096), None)];
        let running = HashSet::from(["build".to_string()]);
        let resumed = &recorded_phases(&spans, &ends, &running)[0];
        assert_eq!((resumed.cpu_ms, resumed.max_rss_bytes), (None, None));
        let paused = &recorded_phases(&spans, &ends, &HashSet::new())[0];
        assert_eq!(
            (paused.cpu_ms, paused.max_rss_bytes),
            (Some(2000), Some(4096))
        );
    }

    #[test]
    fn only_a_phase_with_no_span_and_no_totals_never_ran() {
        let failed = [end("failed", None, None, Some(30))];
        let phase = &recorded_phases(&[], &failed, &HashSet::new())[0];
        assert!(phase.never_ran);
        assert_eq!(phase.workspace_bytes, Some(30));
        let spans = [span(1, SpanKind::Phase, 0, Some(SECOND))];
        assert!(!recorded_phases(&spans, &failed, &HashSet::new())[0].never_ran);
    }

    #[test]
    fn the_runs_wall_time_is_its_spans_length() {
        let spans = [span(1, SpanKind::Run, SECOND, Some(8 * SECOND))];
        assert_eq!(run_wall_ms(&spans, 20 * SECOND), Some(7000));
        assert_eq!(run_wall_ms(&[], 20 * SECOND), None);
    }

    #[test]
    fn a_wait_before_its_phase_started_is_counted() {
        let held = Span {
            phase: Some("review".into()),
            ..span(2, SpanKind::Wait, 10 * SECOND, Some(14 * SECOND))
        };
        let alone = recorded_phases(std::slice::from_ref(&held), &[], &HashSet::new());
        assert_eq!(alone[0].wait_ms, Some(4000));
        assert_eq!((alone[0].active_ms, alone[0].never_ran), (None, true));

        let built = Span {
            phase: Some("build".into()),
            ..span(1, SpanKind::Phase, 0, Some(5 * SECOND))
        };
        let both = recorded_phases(&[built, held.clone()], &[], &HashSet::new());
        assert_eq!(both.len(), 2);
        assert_eq!((both[0].wait_ms, both[1].wait_ms), (Some(0), Some(4000)));

        let open = Span {
            ended_ns: None,
            ..held
        };
        assert_eq!(
            recorded_phases(&[open], &[], &HashSet::new())[0].wait_ms,
            None
        );
    }

    #[test]
    fn phase_contexts_collect_all_seven_detector_inputs_and_skip_refused_errors() {
        let mut phases = vec![RecordedPhase {
            phase: "build".to_string(),
            ..RecordedPhase::default()
        }];
        let usage_rows = vec![
            row(
                Some(1),
                Usage {
                    context_used: Some(31_000),
                    ..usage(UsageScope::Step, UsageQuality::Partial)
                },
            ),
            row(
                Some(1),
                Usage {
                    context_used: Some(64_000),
                    ..usage(UsageScope::Step, UsageQuality::Partial)
                },
            ),
            row(
                Some(1),
                Usage {
                    cost: Some(Money {
                        amount: 0.03,
                        currency: "USD".into(),
                    }),
                    ..usage(UsageScope::Compaction, UsageQuality::Exact)
                },
            ),
        ];
        let compactions = vec![CompactionRow {
            phase: "build".into(),
            turn: Some(1),
            wall_ms: 500,
            trigger: Some("auto".into()),
            tokens_before: Some(60_000),
            tokens_after: Some(28_000),
            duration_ms: Some(9_000),
            mid_task: true,
        }];
        let cold_returns = vec![ColdReturnRow {
            phase: "build".into(),
            cause: "usage_limit".into(),
            idle_ms: 3_700_000,
            wall_ms: 1_000,
            context_before: Some(55_000),
        }];
        let findings = vec![FindingRow {
            phase: "build".into(),
            turn: Some(1),
            detector: "failed_open".into(),
            name: Some("PreToolUse:Bash".into()),
            event: Some("PreToolUse".into()),
            tool_call_id: Some("t1".into()),
            cause: "exit_error".into(),
            cost: Some(Money {
                amount: 0.1,
                currency: "USD".into(),
            }),
            cost_basis: "turn".into(),
        }];
        let tool_signals = vec![
            ToolSignalRow {
                phase: "build".into(),
                call_id: "o1".into(),
                tool: Some("Bash".into()),
                command: Some("seq".into()),
                kind: Some("execute".into()),
                bytes: Some(2_294),
                started_ms: Some(100),
                ended_ms: Some(600),
                failed: Some(false),
                refused: false,
                oversized: true,
            },
            ToolSignalRow {
                phase: "build".into(),
                call_id: "f1".into(),
                tool: Some("Bash".into()),
                command: Some("cargo test".into()),
                kind: Some("execute".into()),
                bytes: None,
                started_ms: Some(1_000),
                ended_ms: Some(2_000),
                failed: Some(true),
                refused: false,
                oversized: false,
            },
            ToolSignalRow {
                phase: "build".into(),
                call_id: "f2".into(),
                tool: Some("Bash".into()),
                command: Some("cargo test".into()),
                kind: Some("execute".into()),
                bytes: None,
                started_ms: Some(3_000),
                ended_ms: Some(5_500),
                failed: Some(true),
                refused: false,
                oversized: false,
            },
            ToolSignalRow {
                phase: "build".into(),
                call_id: "r1".into(),
                tool: Some("Bash".into()),
                command: Some("rm".into()),
                kind: Some("execute".into()),
                bytes: None,
                started_ms: Some(6_000),
                ended_ms: Some(6_100),
                failed: Some(true),
                refused: true,
                oversized: false,
            },
            ToolSignalRow {
                phase: "build".into(),
                call_id: "r2".into(),
                tool: Some("Bash".into()),
                command: Some("rm".into()),
                kind: Some("execute".into()),
                bytes: None,
                started_ms: Some(7_000),
                ended_ms: Some(7_100),
                failed: Some(true),
                refused: true,
                oversized: false,
            },
        ];
        attach_phase_contexts(
            &mut phases,
            &usage_rows,
            &compactions,
            &cold_returns,
            &findings,
            &tool_signals,
        );
        let ctx = phases[0].context.as_ref().expect("context attached");
        assert_eq!((ctx.start_weight, ctx.peak_context), (Some(31_000), Some(64_000)));
        assert_eq!(ctx.compactions.len(), 1);
        assert_eq!(ctx.compactions[0].cost.as_ref().map(|m| m.amount), Some(0.03));
        assert_eq!(ctx.cold_returns[0].context_before, Some(55_000));
        assert_eq!(ctx.oversized_outputs.len(), 1);
        assert_eq!(ctx.oversized_outputs[0].duration_ms, Some(500));
        assert_eq!(ctx.repeated_failures.len(), 1);
        assert_eq!(ctx.repeated_failures[0].command, "cargo test");
        assert_eq!(ctx.repeated_failures[0].failures, 2);
        assert_eq!(ctx.repeated_failures[0].repeated_ms, Some(2_500));
        assert_eq!(ctx.findings.len(), 1);
        assert_eq!(ctx.findings[0].turn, Some(1));
    }

    fn signal(
        call_id: &str,
        command: Option<&str>,
        kind: Option<&str>,
        started_ms: i64,
        ended_ms: i64,
        failed: bool,
        refused: bool,
    ) -> ToolSignalRow {
        ToolSignalRow {
            phase: "build".into(),
            call_id: call_id.into(),
            tool: Some(if kind == Some("execute") { "Bash" } else { "Edit" }.into()),
            command: command.map(str::to_string),
            kind: kind.map(str::to_string),
            bytes: None,
            started_ms: Some(started_ms),
            ended_ms: Some(ended_ms),
            failed: Some(failed),
            refused,
            oversized: false,
        }
    }

    #[test]
    fn repeated_failure_resets_on_edit_or_pass() {
        // fail -> fail fires
        let mut phases = vec![RecordedPhase {
            phase: "build".into(),
            ..RecordedPhase::default()
        }];
        let consecutive = [
            signal("c1", Some("cargo test"), Some("execute"), 0, 1_000, true, false),
            signal("c2", Some("cargo test"), Some("execute"), 1_500, 3_500, true, false),
        ];
        attach_phase_contexts(&mut phases, &[], &[], &[], &[], &consecutive);
        assert_eq!(
            phases[0].context.as_ref().unwrap().repeated_failures,
            vec![RecordedRepeatedFailure {
                command: "cargo test".into(),
                failures: 2,
                repeated_ms: Some(2_000),
            }]
        );

        // fail -> edit -> fail does not fire (same for delete / move)
        for mutating in ["edit", "delete", "move"] {
            let mut phases = vec![RecordedPhase {
                phase: "build".into(),
                ..RecordedPhase::default()
            }];
            let signals = [
                signal("c1", Some("cargo test"), Some("execute"), 0, 1_000, true, false),
                signal("e1", None, Some(mutating), 1_100, 1_200, false, false),
                signal("c2", Some("cargo test"), Some("execute"), 1_500, 3_500, true, false),
            ];
            attach_phase_contexts(&mut phases, &[], &[], &[], &[], &signals);
            assert!(
                phases[0].context.as_ref().unwrap().repeated_failures.is_empty(),
                "expected {mutating} to reset streak"
            );
        }

        // fail -> pass -> fail does not fire
        let mut phases = vec![RecordedPhase {
            phase: "build".into(),
            ..RecordedPhase::default()
        }];
        let passing = [
            signal("c1", Some("cargo test"), Some("execute"), 0, 1_000, true, false),
            signal("c2", Some("cargo test"), Some("execute"), 1_500, 2_500, false, false),
            signal("c3", Some("cargo test"), Some("execute"), 3_000, 4_500, true, false),
        ];
        attach_phase_contexts(&mut phases, &[], &[], &[], &[], &passing);
        assert!(phases[0].context.as_ref().unwrap().repeated_failures.is_empty());

        // fail -> fail -> edit -> fail -> fail records both distinct streaks accurately
        let mut phases = vec![RecordedPhase {
            phase: "build".into(),
            ..RecordedPhase::default()
        }];
        let two_streaks = [
            signal("c1", Some("cargo test"), Some("execute"), 0, 1_000, true, false),
            signal("c2", Some("cargo test"), Some("execute"), 1_000, 1_500, true, false),
            signal("e1", None, Some("edit"), 1_600, 1_700, false, false),
            signal("c3", Some("cargo test"), Some("execute"), 2_000, 3_000, true, false),
            signal("c4", Some("cargo test"), Some("execute"), 3_000, 3_700, true, false),
        ];
        attach_phase_contexts(&mut phases, &[], &[], &[], &[], &two_streaks);
        assert_eq!(
            phases[0].context.as_ref().unwrap().repeated_failures,
            vec![
                RecordedRepeatedFailure {
                    command: "cargo test".into(),
                    failures: 2,
                    repeated_ms: Some(500),
                },
                RecordedRepeatedFailure {
                    command: "cargo test".into(),
                    failures: 2,
                    repeated_ms: Some(700),
                },
            ]
        );
    }

    #[test]
    fn repeated_failure_ignores_failed_and_unanswered_mutations_and_commands() {
        // fail -> failed edit/delete/move -> fail still emits repeated_failures (failures: 2)
        for mutating in ["edit", "delete", "move"] {
            let mut phases = vec![RecordedPhase {
                phase: "build".into(),
                ..RecordedPhase::default()
            }];
            let signals = [
                signal("c1", Some("cargo test"), Some("execute"), 0, 1_000, true, false),
                signal("e1", None, Some(mutating), 1_100, 1_200, true, false),
                signal("c2", Some("cargo test"), Some("execute"), 1_500, 3_500, true, false),
            ];
            attach_phase_contexts(&mut phases, &[], &[], &[], &[], &signals);
            assert_eq!(
                phases[0].context.as_ref().unwrap().repeated_failures,
                vec![RecordedRepeatedFailure {
                    command: "cargo test".into(),
                    failures: 2,
                    repeated_ms: Some(2_000),
                }],
                "expected failed {mutating} not to reset streak"
            );
        }

        // fail -> unanswered edit/delete/move (failed: None, ended_ms: None) -> fail still emits
        for mutating in ["edit", "delete", "move"] {
            let mut phases = vec![RecordedPhase {
                phase: "build".into(),
                ..RecordedPhase::default()
            }];
            let signals = [
                signal("c1", Some("cargo test"), Some("execute"), 0, 1_000, true, false),
                ToolSignalRow {
                    ended_ms: None,
                    failed: None,
                    ..signal("e1", None, Some(mutating), 1_100, 1_200, false, false)
                },
                signal("c2", Some("cargo test"), Some("execute"), 1_500, 3_500, true, false),
            ];
            attach_phase_contexts(&mut phases, &[], &[], &[], &[], &signals);
            assert_eq!(
                phases[0].context.as_ref().unwrap().repeated_failures,
                vec![RecordedRepeatedFailure {
                    command: "cargo test".into(),
                    failures: 2,
                    repeated_ms: Some(2_000),
                }],
                "expected unanswered {mutating} not to reset streak"
            );
        }

        // fail -> unanswered command (failed: None, ended_ms: None) -> fail still emits
        let mut phases = vec![RecordedPhase {
            phase: "build".into(),
            ..RecordedPhase::default()
        }];
        let signals = [
            signal("c1", Some("cargo test"), Some("execute"), 0, 1_000, true, false),
            ToolSignalRow {
                ended_ms: None,
                failed: None,
                ..signal("c2", Some("cargo test"), Some("execute"), 1_100, 1_200, false, false)
            },
            signal("c3", Some("cargo test"), Some("execute"), 1_500, 3_500, true, false),
        ];
        attach_phase_contexts(&mut phases, &[], &[], &[], &[], &signals);
        assert_eq!(
            phases[0].context.as_ref().unwrap().repeated_failures,
            vec![RecordedRepeatedFailure {
                command: "cargo test".into(),
                failures: 2,
                repeated_ms: Some(2_000),
            }]
        );
    }

    #[test]
    fn phase_without_context_rows_keeps_context_none() {
        let mut phases = vec![
            RecordedPhase {
                phase: "review".into(),
                never_ran: true,
                ..RecordedPhase::default()
            },
            RecordedPhase {
                phase: "build".into(),
                ..RecordedPhase::default()
            },
        ];
        let cold_returns = vec![ColdReturnRow {
            phase: "build".into(),
            cause: "usage_limit".into(),
            idle_ms: 3_700_000,
            wall_ms: 1_000,
            context_before: None,
        }];
        attach_phase_contexts(&mut phases, &[], &[], &cold_returns, &[], &[]);
        assert_eq!(phases[0].phase, "review");
        assert!(phases[0].context.is_none());
        assert_eq!(phases[1].phase, "build");
        assert!(phases[1].context.is_some());
    }

    #[test]
    fn compaction_cost_is_consumed_at_most_once_per_phase_turn() {
        let mut phases = vec![RecordedPhase {
            phase: "build".into(),
            ..RecordedPhase::default()
        }];
        let usage_rows = vec![row(
            Some(1),
            Usage {
                cost: Some(Money {
                    amount: 0.03,
                    currency: "USD".into(),
                }),
                ..usage(UsageScope::Compaction, UsageQuality::Exact)
            },
        )];
        let compactions = vec![
            CompactionRow {
                phase: "build".into(),
                turn: Some(1),
                wall_ms: 500,
                trigger: Some("auto".into()),
                tokens_before: Some(60_000),
                tokens_after: Some(28_000),
                duration_ms: Some(9_000),
                mid_task: true,
            },
            CompactionRow {
                phase: "build".into(),
                turn: Some(1),
                wall_ms: 1_500,
                trigger: Some("auto".into()),
                tokens_before: Some(50_000),
                tokens_after: Some(25_000),
                duration_ms: Some(7_000),
                mid_task: true,
            },
        ];
        attach_phase_contexts(&mut phases, &usage_rows, &compactions, &[], &[], &[]);
        let ctx = phases[0].context.as_ref().unwrap();
        assert_eq!(ctx.compactions.len(), 2);
        assert_eq!(ctx.compactions[0].cost.as_ref().map(|m| m.amount), Some(0.03));
        assert!(ctx.compactions[1].cost.is_none());
    }
}
