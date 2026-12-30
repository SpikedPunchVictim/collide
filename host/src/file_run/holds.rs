//! What holds a run for a person between two phases (0.7, `human` and `ask_human`; 0.5, `unverified`), and the gates
//! of the phase that ended, which are what can answer `unverified` here.
//!
//! - A held run has no live phase. What it waits for is kept in its stored context (`ask_phase`, `human_phase`,
//!   `gate_next`) and its Queue item in the store, so a daemon that restarts holds it still.
//! - A `human` phase, and an `ask_human` whose tokens the engine knows, takes one token, and the workflow's table says
//!   what follows it, as it does for a decision script's token.
//! - A phase's `gates:` run in order when it ends. `unverified` holds the run before anything follows: Retry runs that
//!   gate again, Proceed counts it as passed, Stop ends the run. Any other verdict than `ok` fails the run.

use super::next_phase::NextStep;
use super::quick_run::QuickRun;
use super::{BudgetWait, FileRuns, Live, PointWait, RunContext, locked, new_uuid};
use crate::adapters::acp::{
    AcpAdapter,
    antigravity::{antigravity_profile, is_antigravity},
};
use crate::adapters::claude::ClaudeAdapter;
use crate::hooks::HookExecutor;
use crate::instruction_warning::changed_agent_config_files;
use crate::metrics_store::WaitKind;
use crate::phases::Phases;
use crate::phases::read_identity;
use crate::stop::{Root, StopReport, Survivor, SurvivorKind};
use collide_core::adapter::{AgentAdapter, ConfigPath, PhaseOutcome};
use collide_core::agent::Money;
use collide_core::engine::{
    PhaseEnded, advance, hook_task_of, matching_point_bindings, protected_phase_end_globs,
};
use collide_core::events::{BudgetScope, EventBody};
use collide_core::hook::WorkspaceKind;
use collide_core::hook::{
    HookInput, HookKind, HookPhase, HookResult, HookState, HookStatus, HookWorkspace,
};
use collide_core::owner::{AnswerKind, QueueItem, QueueKind, RunQuestion, RunQuestionKind};
use collide_core::pack::{PackManifest, Role};
use collide_core::points::Point;
use collide_core::ports::HookRequest;
use collide_core::state::{PauseCause, RunState};
use collide_core::workflow::{ASK_HUMAN, HumanPhase, Phase, Target, Then, Workflow};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a stop waits for a gate to end, and how long between two sweeps for it.
const GATE_STOP_WAIT: Duration = Duration::from_secs(10);
const GATE_SWEEP_EVERY: Duration = Duration::from_millis(500);

/// Outcome of inspecting the next phase gate entry.
enum GateStep {
    Run(HookExecutor, HookRequest),
    Skip,
    Done,
}

/// Outcome of executing a phase point's bindings (`phase.before_start` or `phase.after_end`).
pub(super) enum PointOutcome {
    Passed,
    Unverified {
        gate: String,
        message: String,
        index: usize,
        state: BTreeMap<String, serde_json::Value>,
    },
    Failed(String),
}

/// The `ask_human` cause of a report the agent did not finish.
pub(super) const AGENT_REPORT: &str = "agent_report";

/// The tokens a person may answer with at `phase`: those of its `human` `on:` or of its decision. A token that only
/// asks a person again is not an answer.
pub(super) fn answer_tokens(table: &Workflow, phase: &str) -> Vec<String> {
    let on = match table.phases.get(phase) {
        Some(Phase::Human(human)) => &human.on,
        Some(phase) => match phase.then() {
            Some(Then::Decision(decision)) => &decision.on,
            _ => return Vec::new(),
        },
        None => return Vec::new(),
    };
    on.iter()
        .filter(|(_, target)| !matches!(target, Target::Name(name) if name == ASK_HUMAN))
        .map(|(token, _)| token.clone())
        .collect()
}

/// Whether the run waits between two phases: for a person, or for its gates.
pub(super) fn is_held(live: &Live) -> bool {
    let ctx = &live.ctx;
    let waits = matches!(
        ctx.run_state,
        RunState::Running {}
            | RunState::Paused {
                cause: PauseCause::AskHuman
            }
    );
    waits
        && (ctx.ask_phase.is_some()
            || ctx.human_phase.is_some()
            || ctx.gate_next.is_some()
            || ctx.point_wait.is_some())
}

/// Applies a USD raise to whichever cap(s) apply for the current hold (`budget_usd` when `run_over`, and
/// `role.budget + session_budget_extra_usd` when `role_over` or on a phase/role cap hold with `!run_over`),
/// leaving `ctx` unchanged if the raise does not clear the spend.
fn apply_session_raise(ctx: &mut RunContext, spent: f64, amount: f64) -> Result<(), String> {
    let run_left = ctx.budget_usd.map(|budget| budget - spent);
    let session_spent = (spent - ctx.replaced_spent_usd).max(0.0);
    let role_cap = ctx
        .role()
        .budget
        .as_ref()
        .map(|b| b.usd + ctx.session_budget_extra_usd);
    let role_left = role_cap.map(|cap| cap - session_spent);
    let run_over = run_left.is_some_and(|left| left <= 0.0);
    let role_over = role_left.is_some_and(|left| left <= 0.0);
    let (raise_run, raise_role) = if run_over || role_over {
        (run_over, role_over)
    } else {
        match (run_left, role_left) {
            (Some(rl), Some(pl)) if rl < pl => (true, false),
            (Some(rl), Some(pl)) if rl == pl => (true, true),
            (_, Some(_)) => (false, true),
            (Some(_), None) => (true, false),
            (None, None) => (false, false),
        }
    };
    let before = (ctx.budget_usd, ctx.session_budget_extra_usd);
    if raise_run {
        let current = ctx.budget_usd.unwrap_or(spent);
        let next = current + amount;
        if next <= spent {
            return Err(format!(
                "raising the budget to {} is still at or below the {} already spent",
                format_usd(next),
                format_usd(spent)
            ));
        }
        ctx.budget_usd = Some(next);
    }
    if raise_role {
        let current = role_cap.unwrap_or(session_spent);
        let next = current + amount;
        if next <= session_spent {
            ctx.budget_usd = before.0;
            ctx.session_budget_extra_usd = before.1;
            return Err(format!(
                "raising the phase budget to {} is still at or below the {} already spent",
                format_usd(next),
                format_usd(session_spent)
            ));
        }
        ctx.session_budget_extra_usd += amount;
    }
    if !raise_run && !raise_role {
        if let Some(current) = ctx.budget_usd {
            ctx.budget_usd = Some(current + amount);
        } else {
            ctx.session_budget_extra_usd += amount;
        }
    }
    Ok(())
}

/// Format a USD amount cleanly, keeping at least 2 decimals and up to 6 when sub-cent.
fn format_usd(amount: f64) -> String {
    let fixed = format!("{amount:.6}");
    let trimmed = fixed.trim_end_matches('0');
    let (whole, frac) = trimmed.split_once('.').unwrap_or((trimmed, ""));
    if frac.len() < 2 {
        format!("${amount:.2}")
    } else {
        format!("${whole}.{frac}")
    }
}

/// Formats the Queue item title for a budget `ask_human` hold. Phase-scoped holds report this session's own spend
/// rather than cumulative spend from earlier phases.
fn budget_ask_title(
    scope: BudgetScope,
    spent: f64,
    replaced_spent_usd: f64,
    budget: Option<f64>,
) -> String {
    match (scope, budget) {
        (BudgetScope::Run, Some(limit)) => format!(
            "The run used {} of its {} budget; raise the cap to go on or stop.",
            format_usd(spent),
            format_usd(limit)
        ),
        (BudgetScope::Phase, Some(limit)) => format!(
            "The phase used {} of its {} budget; raise the cap to go on or stop.",
            format_usd((spent - replaced_spent_usd).max(0.0)),
            format_usd(limit)
        ),
        _ => "The run used its budget; raise the cap to go on or stop.".to_string(),
    }
}

impl FileRuns {
    /// Holds the run with a Queue item of the run's own and counts the wait.
    pub(super) fn hold(&self, phases: &Phases, live: &mut Live, item: QueueItem) {
        self.hold_with_wait(phases, live, item, WaitKind::Person);
    }

    /// Records a run question (`AskHuman` or `HumanPhase`) for its task. Permission prompts and other Queue kinds
    /// are never stored as questions (0.8).
    pub(super) fn record_question_asked(&self, item: &QueueItem, live: &Live) {
        let kind = match item.kind {
            QueueKind::AskHuman => RunQuestionKind::AskHuman,
            QueueKind::HumanPhase => RunQuestionKind::HumanPhase,
            _ => return,
        };
        let (Some(task), Some(run)) = (&item.task, &item.run) else {
            return;
        };
        let round = match kind {
            RunQuestionKind::HumanPhase => live
                .ctx
                .human_phase
                .as_deref()
                .and_then(|name| live.ctx.rounds.get(name).copied()),
            _ => live.ctx.rounds.get(&live.ctx.phase).copied(),
        };
        let phase = match kind {
            RunQuestionKind::HumanPhase => live
                .ctx
                .human_phase
                .clone()
                .or_else(|| item.phase.clone()),
            _ => item.phase.clone(),
        };
        let question = RunQuestion {
            id: item.id.clone(),
            kind,
            task: task.clone(),
            run: run.clone(),
            phase,
            round,
            asked_ms: item.since_ms,
            text: item.title.clone(),
            tokens: item.tokens.clone(),
            answer: None,
            answered_by: None,
            answered_ms: None,
        };
        let board = live.ctx.quick.as_ref().map(|q| q.board.as_str());
        if let Err(error) = self.config.store.record_question_asked(&question, board) {
            self.log(&format!(
                "run {run}: question {} was not stored: {error}",
                item.id
            ));
        }
    }

    /// Holds the run with a Queue item of the run's own, counting the wait as `wait`.
    pub(super) fn hold_with_wait(
        &self,
        phases: &Phases,
        live: &mut Live,
        item: QueueItem,
        wait: WaitKind,
    ) {
        let run = live.ctx.run.clone();
        self.record_run_state(
            phases,
            live,
            RunState::Paused {
                cause: PauseCause::AskHuman,
            },
        );
        self.config.metrics.wait_started(
            &run,
            item.phase.as_deref().unwrap_or_default(),
            wait,
            Some(&item.id),
        );
        self.record_question_asked(&item, live);
        self.config.queue.push(item);
    }

    /// Holds a workflow run at `ask_human` with cause `budget`, offering `RaiseCap` and `Stop`.
    pub(super) fn hold_budget_ask(
        &self,
        phases: &Phases,
        live: &mut Live,
        spent: f64,
        budget: Option<f64>,
        scope: BudgetScope,
        wait: BudgetWait,
    ) {
        let run = live.ctx.run.clone();
        let id = format!("{run}-ask-budget");
        let title = budget_ask_title(scope, spent, live.ctx.replaced_spent_usd, budget);
        let is_resume = wait == BudgetWait::Resume;
        live.ctx.ask_token = Some("budget".to_string());
        live.ctx.ask_phase = (!is_resume).then(|| live.ctx.phase_id());
        live.ctx.budget_wait = Some(wait);
        live.ctx.spent_usd = spent;
        let mut item = self.hold_item(live, id.clone(), QueueKind::AskHuman, title);
        item.detail = Some("budget".to_string());
        item.answers = vec![AnswerKind::RaiseCap, AnswerKind::Stop];
        self.append(
            phases,
            &run,
            EventBody::BudgetExceeded {
                run: run.clone(),
                scope,
            },
        );
        self.append(
            phases,
            &run,
            EventBody::AskHumanAsked {
                run: run.clone(),
                cause: "budget".to_string(),
                queue_item: id,
            },
        );
        if is_resume {
            // `on_phase_pause` already recorded `Paused { cause: AskHuman }`; leave `ask_phase` unset so `Stop`
            // flows through `phases.stop_run` and `on_phase_end`. Persist before pushing the item so a restart
            // or immediate `RaiseCap` sees `budget_wait`.
            self.sync(live);
            self.config.metrics.wait_started(
                &run,
                item.phase.as_deref().unwrap_or_default(),
                WaitKind::Budget,
                Some(&item.id),
            );
            self.record_question_asked(&item, live);
            self.config.queue.push(item);
        } else {
            self.hold_with_wait(phases, live, item, WaitKind::Budget);
        }
    }

    /// Raises the run's total budget (and/or the paused session's role cap) by `amount` and resumes execution.
    pub(super) fn raise_budget(
        self: &Arc<Self>,
        phases: &Phases,
        item: QueueItem,
        amount: &Money,
    ) -> Result<(), String> {
        let restore = |message: String| {
            self.config.queue.restore(item.clone());
            message
        };
        if amount.currency != "USD" {
            return Err(restore(format!(
                "budget must be raised in USD, not {}",
                amount.currency
            )));
        }
        if !amount.amount.is_finite() || amount.amount <= 0.0 {
            return Err(restore(format!(
                "the raise amount ({}) must be above zero",
                amount.amount
            )));
        }
        let run = item.run.clone().unwrap_or_default();
        let own = self
            .live_of(&run)
            .ok_or_else(|| restore(format!("run {run} is not live")))?;
        let wait = {
            let live = locked(&own);
            live.ctx.budget_wait.clone()
        }
        .ok_or_else(|| restore(format!("run {run} is not waiting on a budget")))?;
        // For mid-phase resume, capture the base environment before taking the run's lock.
        let base = if wait == BudgetWait::Resume {
            Some(
                (self.config.base_env)(self.config.capture_wait).ok_or_else(|| {
                    restore(
                        "the base environment was not captured in time, so no phase can resume"
                            .to_string(),
                    )
                })?,
            )
        } else {
            None
        };
        let mut live = locked(&own);
        if live.ctx.budget_wait.as_ref() != Some(&wait) {
            return Err(restore(format!("run {run} is no longer waiting on a budget")));
        }
        let spent = self.run_cost(&live).map_err(restore)?;
        let before = (
            live.ctx.budget_usd,
            live.ctx.session_budget_extra_usd,
            live.ctx.budget_wait.clone(),
            live.ctx.ask_token.clone(),
            live.ctx.ask_phase.clone(),
            live.ctx.spent_usd,
        );
        match wait {
            BudgetWait::Resume => {
                apply_session_raise(&mut live.ctx, spent, amount.amount).map_err(restore)?;
                live.ctx.spent_usd = spent;
                live.ctx.budget_wait = None;
                live.ctx.ask_token = None;
                live.ctx.ask_phase = None;
                let base = base.expect("base environment was captured for Resume");
                if let Err(message) = self.resume_session(phases, &mut live, &base) {
                    live.ctx.budget_usd = before.0;
                    live.ctx.session_budget_extra_usd = before.1;
                    live.ctx.budget_wait = before.2;
                    live.ctx.ask_token = before.3;
                    live.ctx.ask_phase = before.4;
                    live.ctx.spent_usd = before.5;
                    self.sync(&mut live);
                    return Err(restore(message));
                }
                self.answered(phases, &item, &format!("raise_cap:{}", amount.amount));
                Ok(())
            }
            BudgetWait::Phase { name, round, note } => {
                let current = live.ctx.budget_usd.unwrap_or(spent);
                let next = current + amount.amount;
                if next <= spent {
                    return Err(restore(format!(
                        "raising the budget to {} is still at or below the {} already spent",
                        format_usd(next),
                        format_usd(spent)
                    )));
                }
                let Some((quick, table)) = live
                    .ctx
                    .quick
                    .clone()
                    .and_then(|quick| quick.table.clone().map(|table| (quick, table)))
                else {
                    return Err(restore(format!("run {run} has no stored workflow table")));
                };
                let last_name = live.ctx.phase.clone();
                let last_phase_dir = self.config.runs_dir.join(&run).join(live.ctx.phase_id());
                live.ctx.budget_usd = Some(next);
                self.stage_phase(
                    &mut live,
                    &quick,
                    &table,
                    &name,
                    round,
                    &last_name,
                    &last_phase_dir,
                    spent,
                    note.as_deref(),
                )
                .map_err(|message| {
                    live.ctx.budget_usd = before.0;
                    restore(message)
                })?;
                self.answered(phases, &item, &format!("raise_cap:{}", amount.amount));
                self.go_on(phases, own.clone(), &mut live, Ok(NextStep::StartNext));
                Ok(())
            }
            BudgetWait::SectionRetry => {
                apply_session_raise(&mut live.ctx, spent, amount.amount).map_err(restore)?;
                live.ctx.budget_wait = None;
                live.ctx.ask_token = None;
                live.ctx.ask_phase = None;
                live.ctx.spent_usd = spent;
                live.ctx.phase_due = true;
                self.answered(phases, &item, &format!("raise_cap:{}", amount.amount));
                self.go_on(phases, own.clone(), &mut live, Ok(NextStep::StartNext));
                Ok(())
            }
        }
    }

    /// A Queue item of the run's last phase, with nothing but what every hold has.
    pub(super) fn hold_item(
        &self,
        live: &Live,
        id: String,
        kind: QueueKind,
        title: String,
    ) -> QueueItem {
        QueueItem {
            id,
            kind,
            run: Some(live.ctx.run.clone()),
            phase: Some(live.ctx.phase_id()),
            task: live.ctx.quick.as_ref().map(|q| q.task.clone()),
            since_ms: self.now_ms(),
            title,
            permission: None,
            untrusted_input: false,
            host: None,
            cache: None,
            reset_ms: None,
            show: Vec::new(),
            tokens: Vec::new(),
            answers: Vec::new(),
            source: None,
            detail: None,
            status: None,
        }
    }

    /// Holds the run at the `human` phase `name`.
    pub(super) fn hold_human(
        &self,
        phases: &Phases,
        live: &mut Live,
        table: &Workflow,
        name: &str,
        round: u32,
        human: &HumanPhase,
    ) {
        live.ctx.human_phase = Some(name.to_string());
        live.ctx.ask_token = None;
        live.ctx.ask_phase = None;
        live.ctx.rounds.insert(name.to_string(), round);
        let id = format!("{}-human-{name}-{round}", live.ctx.run);
        let mut item = self.hold_item(live, id, QueueKind::HumanPhase, human.human.clone());
        item.show = human.show.clone();
        item.tokens = answer_tokens(table, name);
        item.answers = vec![AnswerKind::Text, AnswerKind::Stop];
        self.hold(phases, live, item);
    }

    /// Answers a `human` phase or an `ask_human` with one of its item's tokens: the table says what follows.
    pub(super) fn answer_token(
        self: &Arc<Self>,
        phases: &Phases,
        item: QueueItem,
        token: &str,
    ) -> Result<(), String> {
        let restore = |message: String| {
            self.config.queue.restore(item.clone());
            message
        };
        if !item.tokens.iter().any(|known| known == token) {
            return Err(restore(format!(
                "item {:?} takes one of {:?}, not {token:?}",
                item.id, item.tokens
            )));
        }
        let run = item.run.clone().unwrap_or_default();
        let own = self
            .live_of(&run)
            .ok_or_else(|| restore(format!("run {run} is not live")))?;
        let mut live = locked(&own);
        let Some((quick, table)) = live
            .ctx
            .quick
            .clone()
            .and_then(|quick| quick.table.clone().map(|table| (quick, table)))
        else {
            return Err(restore(format!("run {run} has no stored workflow table")));
        };
        let source = live
            .ctx
            .human_phase
            .clone()
            .unwrap_or_else(|| live.ctx.phase.clone());
        let ended = PhaseEnded {
            round: live.ctx.rounds.get(&source).copied().unwrap_or(1),
            phase: source,
            outcome: PhaseOutcome::Ended,
            token: Some(token.to_string()),
        };
        let next = advance(&table, &quick.workflow, &live.ctx.rounds, &ended)
            .map_err(|error| restore(error.to_string()))?;
        // The item the answer leads to may have this one's id, so the answer is recorded and its wait ended first.
        self.answered(phases, &item, token);
        // The answer is final: when what follows cannot start, `go_on` sends the run to its review.
        let next = self.follow(phases, &mut live, &quick, &table, next, Vec::new());
        self.go_on(phases, own.clone(), &mut live, next);
        Ok(())
    }

    /// Records a person's answer to a hold and ends its wait.
    pub(super) fn answered(&self, phases: &Phases, item: &QueueItem, answer: &str) {
        let run = item.run.clone().unwrap_or_default();
        self.append(
            phases,
            &run,
            EventBody::AskHumanAnswered {
                run: run.clone(),
                answer: answer.to_string(),
                queue_item: item.id.clone(),
            },
        );
        if let Some(phase) = item.phase.as_deref() {
            self.config
                .metrics
                .wait_ended_for_item(&run, phase, &item.id);
        }
    }

    /// Does what a choice of the next step leaves to do, for a run whose phase has ended or whose hold was answered.
    pub(super) fn go_on(
        self: &Arc<Self>,
        phases: &Phases,
        own: Arc<Mutex<Live>>,
        live: &mut Live,
        next: Result<NextStep, String>,
    ) {
        match next {
            Ok(NextStep::AskedHuman) => self.sync(live),
            Ok(NextStep::Gates) => {
                self.record_running(phases, live);
                self.sync(live);
                self.start_gates(phases, own);
            }
            Ok(NextStep::StartNext) => {
                if std::mem::take(&mut live.ctx.pause_asked) {
                    self.hold_between_phases(phases, live);
                } else {
                    self.record_running(phases, live);
                    self.sync(live);
                    self.start_due_phase(phases, own);
                }
            }
            Ok(NextStep::EndRun(outcome)) => self.end_held_state(phases, live, outcome, true),
            Ok(NextStep::FailPhase(message)) => {
                let run = live.ctx.run.clone();
                let phase = live.ctx.phase_id();
                self.log(&format!("run {run}: phase `{phase}` failed: {message}"));
                self.record_phase_failure(&run, &phase, &message);
                self.end_held_state(phases, live, Some(RunState::Failed {}), false);
            }
            Err(message) => {
                self.log(&format!(
                    "run {}: it goes to its review: {message}",
                    live.ctx.run
                ));
                self.end_held(phases, live, true);
            }
        }
    }

    /// Records that a held run runs again. A run that was not held is running already.
    fn record_running(&self, phases: &Phases, live: &mut Live) {
        if live.ctx.run_state != (RunState::Running {}) {
            self.record_run_state(phases, live, RunState::Running {});
        }
    }

    /// Sends a run with no live phase to its review.
    fn end_held(&self, phases: &Phases, live: &mut Live, ended: bool) {
        self.end_held_state(phases, live, None, ended);
    }

    fn end_held_state(
        &self,
        phases: &Phases,
        live: &mut Live,
        outcome: Option<RunState>,
        ended: bool,
    ) {
        live.ctx.gate_next = None;
        live.ctx.point_wait = None;
        live.ctx.human_phase = None;
        live.ctx.ask_phase = None;
        live.ctx.budget_wait = None;
        let to = outcome.unwrap_or_else(|| {
            if ended {
                RunState::Ended {
                    outcome: collide_core::non_empty::NonEmpty::new("done")
                        .expect("the text is not empty"),
                }
            } else {
                RunState::Failed {}
            }
        });
        let to = self.finish_quick(phases, live, to);
        self.record_run_state(phases, live, to);
        self.sync(live);
        self.forget_context(live);
    }

    /// Runs the gates the run waits for, on a thread and with the run's lock free, so a run can be read and stopped
    /// meanwhile. `gate_next` says which is next; a stop or another answer makes the thread's result stale.
    pub(super) fn start_gates(self: &Arc<Self>, phases: &Phases, own: Arc<Mutex<Live>>) {
        let (runs, phases) = (self.clone(), phases.clone());
        std::thread::spawn(move || {
            let base = (runs.config.base_env)(runs.config.capture_wait);
            loop {
                let (executor, request, index, request_run, phase_id) = {
                    let mut live = locked(&own);
                    if live.ctx.run_state != (RunState::Running {}) {
                        return;
                    }
                    let Some(index) = live.ctx.gate_next else {
                        return;
                    };
                    let Some(base) = &base else {
                        let message = "the base environment was not captured in time";
                        runs.hold_unverified(&phases, &mut live, "gates", message);
                        runs.sync(&mut live);
                        return;
                    };
                    match runs.gate_request(&live, index) {
                        Ok(GateStep::Run(executor, request)) => {
                            let run = live.ctx.run.clone();
                            let phase_id = live.ctx.phase_id();
                            let mut env = base.vars.clone();
                            // What a stop finds the gate and its descendants by.
                            env.insert(crate::stop::RUN_MARKER.to_string(), run.clone());
                            // Under the run's lock, so a stop sees every gate that is about to start.
                            let folder = executor.run_dir.clone();
                            locked(&runs.gates_running).insert(run.clone(), folder);
                            (executor.with_base_env(env), request, index, run, phase_id)
                        }
                        Ok(GateStep::Skip) => {
                            live.ctx.gate_next = Some(index + 1);
                            runs.sync(&mut live);
                            continue;
                        }
                        Ok(GateStep::Done) => {
                            live.ctx.gate_next = None;
                            let next = runs.run_after_end_or_route(
                                &phases,
                                &mut live,
                                0,
                                BTreeMap::new(),
                            );
                            runs.go_on(&phases, own.clone(), &mut live, next);
                            return;
                        }
                        Err(message) => {
                            let run = live.ctx.run.clone();
                            let phase_id = live.ctx.phase_id();
                            runs.log(&format!("run {run}: {message}"));
                            runs.record_phase_failure(&run, &phase_id, &message);
                            runs.end_held(&phases, &mut live, false);
                            return;
                        }
                    }
                };
                let result = executor.run_with_report(&request);
                // Before the lock: a stop holds it while it waits for this.
                locked(&runs.gates_running).remove(&request_run);
                let mut live = locked(&own);
                if live.ctx.run_state != (RunState::Running {}) || live.ctx.gate_next != Some(index)
                {
                    return;
                }
                let pack = request.input.pack.clone();
                let gate = request.input.hook.clone();
                let result = result.map(|(result, _)| result);
                match result {
                    Ok(HookResult {
                        status: HookStatus::Ok,
                        message,
                        ..
                    }) => {
                        runs.append(
                            &phases,
                            &request_run,
                            EventBody::GateVerdict {
                                pack,
                                gate,
                                status: HookStatus::Ok,
                                run: Some(request_run.clone()),
                                phase: Some(phase_id),
                                point: None,
                                message,
                            },
                        );
                        live.ctx.gate_next = Some(index + 1);
                        runs.sync(&mut live);
                    }
                    Ok(HookResult {
                        status: HookStatus::Unverified,
                        message,
                        ..
                    }) => {
                        runs.append(
                            &phases,
                            &request_run,
                            EventBody::GateVerdict {
                                pack,
                                gate: gate.clone(),
                                status: HookStatus::Unverified,
                                run: Some(request_run.clone()),
                                phase: Some(phase_id),
                                point: None,
                                message: message.clone(),
                            },
                        );
                        runs.hold_unverified(&phases, &mut live, &gate, &message);
                        runs.sync(&mut live);
                        return;
                    }
                    other => {
                        let (status, why) = match other {
                            Ok(result) => (result.status, result.message),
                            Err(error) => (HookStatus::Error, error.to_string()),
                        };
                        runs.append(
                            &phases,
                            &request_run,
                            EventBody::GateVerdict {
                                pack,
                                gate: gate.clone(),
                                status,
                                run: Some(request_run.clone()),
                                phase: Some(phase_id.clone()),
                                point: None,
                                message: why.clone(),
                            },
                        );
                        let failure = format!("gate `{gate}` failed: {why}");
                        runs.log(&format!("run {request_run}: {failure}"));
                        runs.record_phase_failure(&request_run, &phase_id, &failure);
                        runs.end_held(&phases, &mut live, false);
                        return;
                    }
                }
            }
        });
    }

    /// What runs the gate at `index` of the phase that ended: runs it, skips it when its pack is switched off by
    /// the run's profile, or reports that no more gates remain.
    fn gate_request(&self, live: &Live, index: usize) -> Result<GateStep, String> {
        let quick = live.ctx.quick.as_ref().ok_or("the run has no workflow")?;
        let phase = &live.ctx.phase;
        let Some(name) = gates_of(quick.table.as_ref(), phase).get(index) else {
            return Ok(GateStep::Done);
        };
        let workflow_pack = quick
            .workflow
            .split_once('/')
            .map_or("collide", |(pack, _)| pack);
        let (pack, local) = name.split_once('/').unwrap_or((workflow_pack, name));
        if !quick.pack_enabled(pack) {
            return Ok(GateStep::Skip);
        }
        let (manifest, pack_dir) =
            if let Some(pinned) = quick.extra_packs.iter().find(|p| p.name == pack) {
                (pinned.manifest.clone(), pinned.dir.clone())
            } else {
                self.read_pack_files(&quick.board, &live.ctx.repo, pack)?
            };
        let entry = manifest
            .gates
            .get(local)
            .ok_or_else(|| format!("pack `{pack}` has no gate `{local}`"))?;
        let location = live
            .workspace
            .location()
            .ok_or("the run has no worktree for its gates")?;
        let tasks = self
            .task_now(&quick.board, &quick.task)
            .ok()
            .map(|task| hook_task_of(&task))
            .into_iter()
            .collect();
        let phase_id = live.ctx.phase_id();
        let phase_dir = self.config.runs_dir.join(&live.ctx.run).join(&phase_id);
        let request = HookRequest {
            kind: HookKind::Gate,
            entry: entry.clone(),
            input: HookInput {
                protocol: collide_core::hook::HOOK_PROTOCOL,
                hook: local.to_string(),
                pack: pack.to_string(),
                workflow: Some(quick.workflow.clone()),
                board: quick.board.clone(),
                line: quick.base_branch.clone(),
                experiment: None,
                run: Some(live.ctx.run.clone()),
                launch: quick.launch.clone(),
                config: BTreeMap::new(),
                tasks,
                phase: Some(HookPhase {
                    name: phase.clone(),
                    kind: "agent".to_string(),
                    round: live.ctx.rounds.get(phase).copied().unwrap_or(1),
                    dir: phase_dir.to_string_lossy().into_owned(),
                }),
                workspace: Some(HookWorkspace {
                    kind: WorkspaceKind::Task,
                    path: location.path,
                    git_dir: location.git_dir,
                }),
                history: Vec::new(),
                state: HookState::default(),
                change: None,
                latest_run: None,
            },
        };
        // A folder of its own for each try: a result file an earlier try wrote must not answer this one.
        let id = new_uuid().map_err(|error| format!("naming the gate's folder: {error}"))?;
        let executor = HookExecutor::new(phase_dir.join("gates").join(id)).with_pack_dir(pack_dir);
        Ok(GateStep::Run(executor, request))
    }

    pub(super) fn hold_unverified(
        &self,
        phases: &Phases,
        live: &mut Live,
        gate: &str,
        message: &str,
    ) {
        let id = format!("{}-unverified", live.ctx.run);
        let title = format!("`{gate}` could not check here: {message}");
        let mut item = self.hold_item(live, id, QueueKind::Unverified, title);
        item.detail = Some(gate.to_string());
        item.answers = vec![AnswerKind::Retry, AnswerKind::Proceed, AnswerKind::Stop];
        self.hold(phases, live, item);
    }

    /// Holds a run whose `phase.before_start` hook answered `unverified`, releasing the workspace back to `idle`.
    pub(super) fn pause_for_point_unverified(
        &self,
        phases: &Phases,
        live: &mut Live,
        wait: PointWait,
        gate: &str,
        message: &str,
    ) {
        if live.workspace.state() == collide_core::state::WorkspaceState::InUse {
            self.end_workspace_phase(phases, live);
        }
        live.ctx.point_wait = Some(wait);
        self.hold_unverified(phases, live, gate, message);
        self.sync(live);
    }

    /// Retry runs the suspended gate or phase-point handler again; Proceed counts it as passed and goes on.
    pub(super) fn answer_unverified(
        self: &Arc<Self>,
        phases: &Phases,
        item: QueueItem,
        proceed: bool,
    ) -> Result<(), String> {
        let run = item.run.clone().unwrap_or_default();
        let Some(own) = self.live_of(&run) else {
            let message = format!("run {run} is not live");
            self.config.queue.restore(item);
            return Err(message);
        };
        let mut live = locked(&own);
        if let Some(wait) = live.ctx.point_wait.take() {
            self.answered(phases, &item, if proceed { "proceed" } else { "retry" });
            let next_index = wait.index + usize::from(proceed);
            match wait.point {
                Point::PhaseBeforeStart => {
                    live.ctx.point_wait = Some(PointWait {
                        point: Point::PhaseBeforeStart,
                        index: next_index,
                        state: wait.state,
                    });
                    live.ctx.phase_due = true;
                    self.go_on(phases, own.clone(), &mut live, Ok(NextStep::StartNext));
                }
                Point::PhaseAfterEnd => {
                    self.record_running(phases, &mut live);
                    let next =
                        self.run_after_end_or_route(phases, &mut live, next_index, wait.state);
                    self.go_on(phases, own.clone(), &mut live, next);
                }
                other => {
                    self.config.queue.restore(item);
                    live.ctx.point_wait = Some(wait);
                    return Err(format!(
                        "run {run} waits for unsupported point {}",
                        other.name()
                    ));
                }
            }
            return Ok(());
        }
        let Some(index) = live.ctx.gate_next else {
            return Err(format!("run {run} waits for no gate"));
        };
        self.answered(phases, &item, if proceed { "proceed" } else { "retry" });
        live.ctx.gate_next = Some(index + usize::from(proceed));
        self.go_on(phases, own.clone(), &mut live, Ok(NextStep::Gates));
        Ok(())
    }

    /// Stops the gate `run` is running, with its descendants, and waits for it to end. The caller holds the run's lock,
    /// so no other gate starts. The sweep is repeated because a gate that was just asked for may not have spawned yet.
    /// Nothing is signalled when no gate is running.
    pub(super) fn stop_gate(
        &self,
        phases: &Phases,
        run: &str,
        grace: Option<Duration>,
    ) -> StopReport {
        let folder = || locked(&self.gates_running).get(run).cloned();
        let in_flight = || folder().is_some();
        let mut report = StopReport::default();
        let until = Instant::now() + GATE_STOP_WAIT;
        while in_flight() {
            // The gate's own process is a root: macOS hides the marker in the environment of `/bin/sh` and its like.
            let roots = folder().map(|dir| gate_roots(&dir)).unwrap_or_default();
            match phases.stop_run_with(run, grace, roots) {
                Ok(swept) => {
                    report.signalled.extend(swept.signalled);
                    report.killed.extend(swept.killed);
                    report.survivors = swept.survivors;
                    report.problems.extend(swept.problems);
                }
                Err(error) => {
                    report.problems.push(error.to_string());
                    break;
                }
            }
            let next_sweep = Instant::now() + GATE_SWEEP_EVERY;
            while in_flight() && Instant::now() < next_sweep {
                std::thread::sleep(Duration::from_millis(20));
            }
            if !report.survivors.is_empty() || Instant::now() >= until {
                break;
            }
        }
        if let Some(dir) = folder() {
            report.problems.push("the gate did not end".to_string());
            // The reply carries survivors and no problems: it must not read as a clean stop.
            if report.survivors.is_empty() {
                report.survivors = gate_roots(&dir)
                    .into_iter()
                    .map(|root| Survivor {
                        pid: root.pid,
                        command: "a gate that did not end".to_string(),
                        kind: SurvivorKind::Found,
                    })
                    .collect();
            }
        }
        report
    }

    /// Runs the gates of each run whose gates had not answered when the last daemon stopped.
    pub(super) fn recover_gates(self: &Arc<Self>, phases: &Phases) {
        let runs: Vec<Arc<Mutex<Live>>> = locked(&self.live).values().cloned().collect();
        for own in runs {
            let live = locked(&own);
            if live.ctx.gate_next.is_some() && live.ctx.run_state == (RunState::Running {}) {
                drop(live);
                self.start_gates(phases, own);
            }
        }
    }

    /// Loads every enabled pack available for `quick.board`, filtering out packs switched off by the run's profile
    /// (`packs.off`, honoring user-profile origin rules) and including extra packs pinned by `packs.on`. Ensures the
    /// workflow's own pack is present unless disabled.
    pub(super) fn loaded_packs_with_dirs(
        &self,
        quick: &QuickRun,
        repo: &str,
    ) -> (BTreeMap<String, PackManifest>, BTreeMap<String, PathBuf>) {
        let mut manifests = BTreeMap::new();
        let mut dirs = BTreeMap::new();
        if let Some(ops) = self.task_ops.get()
            && let Ok(loaded) = ops.loaded_packs(&quick.board, repo)
        {
            for (name, manifest, dir) in loaded {
                if quick.pack_enabled(&name) {
                    manifests.insert(name.clone(), manifest);
                    dirs.insert(name, dir);
                }
            }
        }
        for pinned in &quick.extra_packs {
            if quick.pack_enabled(&pinned.name) {
                manifests
                    .entry(pinned.name.clone())
                    .or_insert_with(|| pinned.manifest.clone());
                dirs.entry(pinned.name.clone())
                    .or_insert_with(|| pinned.dir.clone());
            }
        }
        let workflow_pack = quick
            .workflow
            .split_once('/')
            .map_or("collide", |(pack, _)| pack);
        if quick.pack_enabled(workflow_pack)
            && !manifests.contains_key(workflow_pack)
            && let Ok((manifest, dir)) = self.read_pack_files(&quick.board, repo, workflow_pack)
        {
            manifests.insert(workflow_pack.to_string(), manifest);
            dirs.insert(workflow_pack.to_string(), dir);
        }
        (manifests, dirs)
    }

    /// All `protectedPaths` globs declared with `at: phase-end` across the run's loaded packs.
    pub(super) fn protected_at_phase_end_globs(&self, quick: &QuickRun, repo: &str) -> Vec<String> {
        let (manifests, _) = self.loaded_packs_with_dirs(quick, repo);
        protected_phase_end_globs(&manifests)
    }

    /// Runs `phase.after_end` starting at `start_index` with `initial_state`, holding in `QueueKind::Unverified` if a
    /// binding answers `unverified`, failing the phase on refusal/failure/error, or continuing to [`Self::route`]
    /// once all bindings pass.
    pub(super) fn run_after_end_or_route(
        &self,
        phases: &Phases,
        live: &mut Live,
        start_index: usize,
        initial_state: BTreeMap<String, serde_json::Value>,
    ) -> Result<NextStep, String> {
        if let Some(quick) = live.ctx.quick.clone()
            && let Some(location) = live.workspace.location()
        {
            let phase_name = live.ctx.phase.clone();
            let phase_id = live.ctx.phase_id();
            let round = live.ctx.rounds.get(&phase_name).copied().unwrap_or(1);
            match self.run_phase_point(
                phases,
                &live.ctx.run,
                &quick,
                &live.ctx.repo,
                &location,
                Point::PhaseAfterEnd,
                &phase_name,
                &phase_id,
                round,
                start_index,
                initial_state,
            ) {
                PointOutcome::Passed => {}
                PointOutcome::Unverified {
                    gate,
                    message,
                    index,
                    state,
                } => {
                    live.ctx.point_wait = Some(PointWait {
                        point: Point::PhaseAfterEnd,
                        index,
                        state,
                    });
                    self.hold_unverified(phases, live, &gate, &message);
                    return Ok(NextStep::AskedHuman);
                }
                PointOutcome::Failed(message) => {
                    return Ok(NextStep::FailPhase(message));
                }
            }
        }
        self.route(phases, live)
    }

    /// Fires every binding attached to a phase point (`phase.before_start` or `phase.after_end`) starting at
    /// `start_index`, recording a `gate.verdict` event for each invocation and stopping on
    /// refusal/failure/error/unverified.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_phase_point(
        &self,
        phases: &Phases,
        run: &str,
        quick: &QuickRun,
        repo: &str,
        location: &HookWorkspace,
        point: Point,
        phase_name: &str,
        phase_id: &str,
        round: u32,
        start_index: usize,
        initial_state: BTreeMap<String, serde_json::Value>,
    ) -> PointOutcome {
        let (manifests, pack_dirs) = self.loaded_packs_with_dirs(quick, repo);
        let bindings = matching_point_bindings(&manifests, point, Some(phase_name));
        if start_index >= bindings.len() {
            return PointOutcome::Passed;
        }
        let Some(base) = (self.config.base_env)(self.config.capture_wait) else {
            return PointOutcome::Failed(format!(
                "{} handler could not start: the base environment was not captured in time",
                point.name()
            ));
        };
        let tasks: Vec<_> = self
            .task_now(&quick.board, &quick.task)
            .ok()
            .map(|task| hook_task_of(&task))
            .into_iter()
            .collect();
        let run_dir = self.config.runs_dir.join(run);
        let phase_dir = run_dir.join(phase_id);
        let mut point_state = initial_state;
        for (index, (pack_name, binding, mut entry, handler_name)) in
            bindings.into_iter().enumerate().skip(start_index)
        {
            if binding.timeout.is_some() {
                entry.timeout = binding.timeout;
            }
            let input = HookInput {
                protocol: collide_core::hook::HOOK_PROTOCOL,
                hook: handler_name.clone(),
                pack: pack_name.to_string(),
                workflow: Some(quick.workflow.clone()),
                board: quick.board.clone(),
                line: quick.base_branch.clone(),
                experiment: None,
                run: Some(run.to_string()),
                launch: quick.launch.clone(),
                config: BTreeMap::new(),
                tasks: tasks.clone(),
                phase: Some(HookPhase {
                    name: phase_name.to_string(),
                    kind: "agent".to_string(),
                    round,
                    dir: phase_dir.to_string_lossy().into_owned(),
                }),
                workspace: Some(location.clone()),
                history: Vec::new(),
                state: HookState {
                    run: BTreeMap::new(),
                    workspace: BTreeMap::new(),
                    point: point_state.clone(),
                },
                change: None,
                latest_run: None,
            };
            let request = HookRequest {
                kind: HookKind::Point,
                entry,
                input,
            };
            let mut env = base.vars.clone();
            env.insert(crate::stop::RUN_MARKER.to_string(), run.to_string());
            let id = match new_uuid() {
                Ok(id) => id,
                Err(error) => {
                    return PointOutcome::Failed(format!("naming the hook's folder: {error}"));
                }
            };
            // Keep point hook scratch dirs under `<run>/points/<phase>/<id>` so `phase.before_start` does not
            // pre-create `<run>/<phase>` before `Phases::start_phase_with` initializes it. Omit `line_root` so
            // `HookKind::Point` runs with `cwd` set to `location.path` (the workspace worktree, 0.5).
            let mut executor =
                HookExecutor::new(run_dir.join("points").join(phase_id).join(id)).with_base_env(env);
            if let Some(dir) = pack_dirs.get(pack_name) {
                executor = executor.with_pack_dir(dir);
            }
            let (status, message, outputs) = match executor.run_with_report(&request) {
                Ok((result, _)) => (result.status, result.message, result.outputs),
                Err(error) => (HookStatus::Error, error.to_string(), BTreeMap::new()),
            };
            self.append(
                phases,
                run,
                EventBody::GateVerdict {
                    pack: pack_name.to_string(),
                    gate: handler_name.clone(),
                    status,
                    run: Some(run.to_string()),
                    phase: Some(phase_id.to_string()),
                    point: Some(point),
                    message: message.clone(),
                },
            );
            if status == HookStatus::Unverified {
                return PointOutcome::Unverified {
                    gate: handler_name,
                    message,
                    index,
                    state: point_state,
                };
            }
            if matches!(
                status,
                HookStatus::Refused | HookStatus::Fail | HookStatus::Error
            ) {
                return PointOutcome::Failed(if message.is_empty() {
                    format!(
                        "{} refused by `{pack_name}/{handler_name}` ({status:?})",
                        point.name()
                    )
                } else {
                    format!(
                        "{} refused by `{pack_name}/{handler_name}`: {message}",
                        point.name()
                    )
                });
            }
            for (k, v) in outputs {
                point_state.insert(k, v);
            }
        }
        PointOutcome::Passed
    }

    /// The agent tool's config paths for a phase role (0.3).
    pub(super) fn adapter_config_paths(&self, role: &Role) -> Vec<ConfigPath> {
        if is_antigravity(&role.agent) {
            AcpAdapter::new(antigravity_profile()).config_paths()
        } else {
            ClaudeAdapter.config_paths()
        }
    }

    /// Repo-relative agent tool config paths edited across `live`'s range (`base_commit`..working tree), unioned with
    /// any previously recorded `config_edits`.
    pub(super) fn run_config_edits(&self, live: &Live, quick: &QuickRun) -> Vec<String> {
        let mut edits: BTreeSet<String> = live.ctx.config_edits.iter().cloned().collect();
        let Some(location) = live.workspace.location() else {
            return edits.into_iter().collect();
        };
        let mut paths = self.adapter_config_paths(&live.ctx.role());
        if let Some(table) = quick.table.as_ref() {
            let workflow_pack = quick
                .workflow
                .split_once('/')
                .map_or("collide", |(pack, _)| pack);
            let (manifests, _) = self.loaded_packs_with_dirs(quick, &live.ctx.repo);
            for (_, phase) in table.phases.iter() {
                if let Phase::Agent(agent) = phase {
                    let (pack_name, local_role) = agent
                        .role
                        .split_once('/')
                        .unwrap_or((workflow_pack, agent.role.as_str()));
                    if let Some(role) = manifests
                        .get(pack_name)
                        .and_then(|manifest| manifest.roles.get(local_role))
                    {
                        for cp in self.adapter_config_paths(role) {
                            if !paths.contains(&cp) {
                                paths.push(cp);
                            }
                        }
                    }
                }
            }
        }
        match changed_agent_config_files(
            &self.config.git_env,
            Path::new(&location.path),
            Path::new(&location.git_dir),
            &quick.base_commit,
            &paths,
        ) {
            Ok(found) => {
                edits.extend(found);
            }
            Err(error) => {
                self.log(&format!(
                    "run {}: could not check agent config edits: {error}",
                    live.ctx.run
                ));
            }
        }
        edits.into_iter().collect()
    }

    /// Refreshes `live.ctx.config_edits` without holding the run.
    pub(super) fn record_config_edits(&self, live: &mut Live, quick: &QuickRun) {
        let edits = self.run_config_edits(live, quick);
        if edits != live.ctx.config_edits {
            live.ctx.config_edits = edits;
            self.sync(live);
        }
    }

    /// Pushes (or replaces) the `QueueKind::Acknowledge` item for a run whose range edits agent config paths.
    pub(super) fn push_config_ack(&self, live: &Live, quick: &QuickRun, files: &[String]) {
        let run = &live.ctx.run;
        self.config.queue.push(QueueItem {
            id: format!("{run}-config-ack"),
            kind: QueueKind::Acknowledge,
            run: Some(run.clone()),
            phase: None,
            task: Some(quick.task.clone()),
            since_ms: self.now_ms(),
            title: format!(
                "The run edits agent config ({}); acknowledge before integrating",
                files.join(", ")
            ),
            permission: None,
            untrusted_input: false,
            host: None,
            cache: None,
            reset_ms: None,
            show: Vec::new(),
            tokens: Vec::new(),
            answers: vec![AnswerKind::Acknowledge, AnswerKind::Dismiss],
            source: None,
            detail: Some(files.join("\n")),
            status: None,
        });
    }

    /// Records the person's acknowledgement of the flagged agent config files so integrate can proceed.
    pub(super) fn acknowledge_config(&self, item: QueueItem) -> Result<(), String> {
        let run = item
            .run
            .clone()
            .ok_or_else(|| "acknowledge item has no run".to_string())?;
        let Some(own) = self.live_of(&run) else {
            let message = format!("run {run} is not live");
            self.config.queue.restore(item);
            return Err(message);
        };
        let mut live = locked(&own);
        let files: Vec<String> = match item.detail.as_deref() {
            Some(detail) if !detail.is_empty() => detail.lines().map(str::to_string).collect(),
            _ => live.ctx.config_edits.clone(),
        };
        live.ctx.config_ack_files = files;
        self.sync(&mut live);
        Ok(())
    }
}

/// The gates the phase `name` of `table` names.
pub(super) fn gates_of<'a>(table: Option<&'a Workflow>, name: &str) -> &'a [String] {
    match table.and_then(|table| table.phases.get(name)) {
        Some(Phase::Agent(agent)) => &agent.gates,
        _ => &[],
    }
}

/// The processes of the gate in `folder`, as each of its shims recorded them. None before the gate has spawned.
fn gate_roots(folder: &std::path::Path) -> Vec<Root> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| read_identity(&entry.path().join(crate::phases::CHILD_FILE)))
        .map(|child| Root {
            pid: child.pid,
            started_us: child.started_unix_us,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gate_s_child_record_is_a_root_of_its_stop() {
        let folder = std::env::temp_dir().join(format!("gate-roots-{}", std::process::id()));
        assert!(gate_roots(&folder).is_empty());
        std::fs::create_dir_all(folder.join("hook-0")).unwrap();
        let child = r#"{"pid":7,"started_unix_us":9}"#;
        std::fs::write(folder.join("hook-0/child.json"), child).unwrap();
        let roots = gate_roots(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(
            roots,
            [Root {
                pid: 7,
                started_us: 9
            }]
        );
    }

    fn pack(text: &str) -> collide_core::pack::PackManifest {
        let text =
            format!("apiVersion: collide/v0\nname: mine\nversion: 1.0.0\nworkflows:\n{text}");
        collide_core::yaml::load_yaml(text.as_bytes(), "pack.yaml").unwrap()
    }

    const HOLDS: &str = "  approve:
    phases:
      make: { role: collide/builder, prompt: make, gates: [env], then: check }
      check:
        human: Is it right?
        show: [make/notes.md]
        on: { reject: { end: rejected }, accept: verify, again: ask_human }
      verify:
        role: collide/builder
        prompt: verify
        then: { script: next.js, tokens: [make, unsure], on: { make: make, unsure: ask_human } }
gates:
  env: { script: env.js }
";

    #[test]
    fn a_person_answers_with_the_tokens_that_lead_somewhere() {
        let manifest = pack(HOLDS);
        let table = &manifest.workflows["approve"];

        assert_eq!(answer_tokens(table, "check"), ["accept", "reject"]);
        assert_eq!(answer_tokens(table, "verify"), ["make"]);
        assert!(answer_tokens(table, "make").is_empty());
        assert_eq!(gates_of(Some(table), "make"), ["env"]);
        assert!(gates_of(Some(table), "verify").is_empty());
        assert!(manifest.gates.contains_key("env"));
        collide_core::workflow_check::validate(table).unwrap();
    }

    #[test]
    fn budget_ask_title_uses_session_spend_for_phase_scope_and_total_for_run_scope() {
        assert_eq!(
            budget_ask_title(BudgetScope::Phase, 0.75, 0.40, Some(0.30)),
            "The phase used $0.35 of its $0.30 budget; raise the cap to go on or stop."
        );
        assert_eq!(
            budget_ask_title(BudgetScope::Phase, 0.20, 0.40, Some(0.30)),
            "The phase used $0.00 of its $0.30 budget; raise the cap to go on or stop."
        );
        assert_eq!(
            budget_ask_title(BudgetScope::Run, 0.75, 0.40, Some(0.70)),
            "The run used $0.75 of its $0.70 budget; raise the cap to go on or stop."
        );
    }

    #[test]
    fn apply_session_raise_routes_phase_cap_fp_boundary_to_session_extra() {
        use collide_core::pack::{Role, RunBudget};

        let mut role = super::super::builder_role();
        role.budget = Some(RunBudget { usd: 0.1 });
        let mut ctx = RunContext::new_for_test(role, Some(1.0), 0.6, 0.7);
        // IEEE-754 boundary: (0.7 - 0.6) == 0.09999999999999998 < 0.1.
        let session_spent = (ctx.spent_usd - ctx.replaced_spent_usd).max(0.0);
        assert!(session_spent < 0.1, "expected fp boundary below 0.1, got {session_spent}");

        apply_session_raise(&mut ctx, 0.7, 0.25).unwrap();
        assert!((ctx.session_budget_extra_usd - 0.25).abs() < 1e-12);
        assert_eq!(ctx.budget_usd, Some(1.0));
        let role_left = ctx
            .role()
            .budget
            .unwrap()
            .usd
            + ctx.session_budget_extra_usd
            - session_spent;
        assert!(
            (role_left - 0.25).abs() < 1e-12,
            "expected role_left ~0.25, got {role_left}"
        );

        // When the run cap is exceeded, `apply_session_raise` still raises `budget_usd`.
        let mut run_over_ctx = RunContext::new_for_test(Role { ..ctx.role() }, Some(0.7), 0.6, 0.7);
        apply_session_raise(&mut run_over_ctx, 0.7, 0.25).unwrap();
        assert!((run_over_ctx.budget_usd.unwrap() - 0.95).abs() < 1e-12);
        assert_eq!(run_over_ctx.session_budget_extra_usd, 0.0);

        // A raise that stays at or below session_spent returns Err and leaves ctx unchanged.
        let mut under_ctx = RunContext::new_for_test(ctx.role(), Some(1.0), 0.6, 0.7);
        assert!(apply_session_raise(&mut under_ctx, 0.7, -0.05).is_err());
        assert_eq!(under_ctx.budget_usd, Some(1.0));
        assert_eq!(under_ctx.session_budget_extra_usd, 0.0);
    }
}
