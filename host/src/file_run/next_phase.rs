//! What follows a phase of a prompt run (0.7; ts-0361-yk): the workflow engine says, from the workflow the run was
//! started with, and this does it.
//!
//! - **The next phase** runs in the same worktree, once what the last one left is committed, with a session of its own.
//!   The choice is stored before the phase starts, so a daemon that stops between the two starts it when it is back.
//! - **One budget holds the run.** A phase gets what the phases before it left. When their cost is not known, or none
//!   is left, the run goes to its review.
//! - **A run ends for review** when the workflow ends, when the next phase is one the daemon cannot run yet, and when a
//!   phase would be entered more than [`MAX_ROUNDS`] times. The log says which.

use super::quick_run::cannot_run;
use super::{FileRuns, Halt, Head, Live, locked, new_uuid};
use crate::phases::{PhaseKey, Phases};
use crate::run_summary::spend_of;
use collide_core::adapter::PhaseOutcome;
use collide_core::engine::{Advance, PhaseEnded, advance};
use collide_core::state::{PhaseState, RunState};
use std::sync::{Arc, Mutex};

/// How often a run may enter one phase: a workflow that goes back with no decision between would never end.
pub(super) const MAX_ROUNDS: u32 = 20;

impl FileRuns {
    /// Starts the phase that follows the one that ended in `state`. `false` when none does, and the run is to end.
    pub(super) fn go_to_next_phase(
        self: &Arc<Self>,
        phases: &Phases,
        live: &mut Live,
        state: &PhaseState,
    ) -> bool {
        if *state != (PhaseState::Ended {}) {
            return false;
        }
        let run = live.ctx.run.clone();
        match self.choose_next(live) {
            Ok(true) => {}
            Ok(false) => return false,
            Err(message) => {
                self.log(&format!("run {run}: it goes to its review: {message}"));
                return false;
            }
        }
        if std::mem::take(&mut live.ctx.pause_asked) {
            self.hold_between_phases(phases, live);
            return true;
        }
        self.sync(live);
        if let Some(own) = self.live_of(&run) {
            self.start_due_phase(phases, own);
        }
        true
    }

    /// Puts the run at the phase that follows, not started yet. `Ok(false)` when the workflow ends here.
    fn choose_next(&self, live: &mut Live) -> Result<bool, String> {
        let Some(quick) = live.ctx.quick.as_ref() else {
            return Ok(false);
        };
        let Some(table) = quick.table.as_ref() else {
            return Ok(false);
        };
        let last = live.ctx.phase.clone();
        let ended = PhaseEnded {
            phase: last.clone(),
            round: live.ctx.rounds.get(&last).copied().unwrap_or(1),
            outcome: PhaseOutcome::Ended,
            token: None,
        };
        let next = advance(table, &quick.workflow, &live.ctx.rounds, &ended)
            .map_err(|error| error.to_string())?;
        let Advance::Phase { name, round } = next else {
            return Ok(false);
        };
        if let Some(reason) = table
            .phases
            .get(&name)
            .and_then(|phase| cannot_run(&name, phase))
        {
            return Err(reason);
        }
        if round > MAX_ROUNDS {
            return Err(format!("`{name}` has run {MAX_ROUNDS} times"));
        }
        let first_turn = format!(
            "{}\n\n---\nThis is the phase `{name}` of the workflow {}, after `{last}`. The work of the phases before it \
             is committed on this branch.",
            live.ctx.goal(),
            quick.workflow
        );
        let spent = live.ctx.replaced_spent_usd + self.phase_cost(live)?;
        if live.ctx.budget_usd.is_some_and(|budget| spent >= budget) {
            return Err("its budget is spent".to_string());
        }
        self.commit_leftovers(&live.workspace)?;
        let session = new_uuid().map_err(|error| format!("making a session id: {error}"))?;
        self.record_head(
            &live.ctx.run,
            &live.ctx.phase_id(),
            &live.workspace,
            Head::End,
        );
        let ctx = &mut live.ctx;
        ctx.goal = ctx.goal().to_string();
        ctx.task_text = first_turn;
        ctx.phase = name.clone();
        ctx.rounds.insert(name, round);
        ctx.phase_due = true;
        ctx.session_id = session;
        ctx.attempt = 0;
        ctx.cache_written_ms = None;
        ctx.replaced_spent_usd = spent;
        ctx.spent_usd = spent;
        Ok(true)
    }

    /// What the phase that ended cost. With no budget to keep, a cost nobody knows counts as nothing.
    fn phase_cost(&self, live: &Live) -> Result<f64, String> {
        let run = &live.ctx.run;
        let store = &self.config.store;
        let read = || -> Result<Option<f64>, crate::store::StoreError> {
            let spans = store.spans(run)?;
            let usage = store.usage_rows(run, None)?;
            Ok(spend_of(&live.ctx.phase_id(), &spans, &usage))
        };
        match read() {
            Ok(Some(cost)) => Ok(cost),
            _ if live.ctx.budget_usd.is_none() => Ok(0.0),
            Ok(None) => Err("the cost of its last phase is not known, and it has a budget".into()),
            Err(error) => Err(format!("the cost of its last phase was not read: {error}")),
        }
    }

    /// Starts the phase the run is at, on a thread: a phase's end is told while a daemon starts too, before it answers
    /// and before the base environment is captured. The wait for that holds no lock, so the run can be read and stopped
    /// meanwhile. The run's caller is long answered, so a start that is refused sends the run to its review as failed.
    pub(super) fn start_due_phase(self: &Arc<Self>, phases: &Phases, own: Arc<Mutex<Live>>) {
        let (runs, phases) = (self.clone(), phases.clone());
        std::thread::spawn(move || {
            let base = (runs.config.base_env)(runs.config.capture_wait);
            let mut live = locked(&own);
            if !is_due(&live) {
                return;
            }
            let run = live.ctx.run.clone();
            let started = match base {
                Some(base) => {
                    let launched = runs.launch(&phases, &run, &mut live, &base);
                    runs.settle_wait(&phases, &mut live, launched)
                }
                None => Err(Halt::from(super::problem(
                    "the base environment was not captured in time, so no phase can start",
                ))),
            };
            live.ctx.phase_due = false;
            match started {
                Ok(()) => {}
                Err(Halt::Disk(pause)) => runs.pause_for_disk(&phases, &mut live, &pause),
                Err(Halt::Refused(problems)) => {
                    let reason = problems
                        .into_iter()
                        .map(|each| each.message)
                        .collect::<Vec<_>>()
                        .join("\n");
                    runs.fail_after_answer(&phases, &mut live, &reason);
                }
            }
            runs.sync(&mut live);
        });
    }

    /// Starts the phase of each run that was between two when the last daemon stopped.
    pub(super) fn recover_due_phases(self: &Arc<Self>, phases: &Phases) {
        let runs: Vec<Arc<Mutex<Live>>> = locked(&self.live).values().cloned().collect();
        for own in runs {
            let mut live = locked(&own);
            if !is_due(&live) {
                continue;
            }
            // It had started, and the daemon stopped before it kept that.
            let started = PhaseKey::new(&live.ctx.run, &live.ctx.phase_id())
                .is_ok_and(|key| phases.state(&key).is_some());
            if started {
                live.ctx.phase_due = false;
                self.sync(&mut live);
                continue;
            }
            drop(live);
            self.start_due_phase(phases, own);
        }
    }
}

/// Whether the run waits for its phase to start: a stop meanwhile has ended it.
pub(super) fn is_due(live: &Live) -> bool {
    live.ctx.phase_due && live.ctx.run_state == (RunState::Running {})
}
