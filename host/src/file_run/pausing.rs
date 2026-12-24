//! A person's pause (ts-0556-pz). The agent's current step ends, its turn is interrupted, and the run is held with no
//! process of its own, so it costs nothing. It is not a Queue item: the person knows. Carrying on resumes the same
//! session, or starts the phase that was due when the run was held between two.

use super::{FileRuns, Live, locked, next_phase};
use crate::metrics_store::WaitKind;
use crate::phases::{PhaseKey, Phases};
use collide_core::state::{PauseCause, PhaseState, RunState};
use std::sync::{Arc, Mutex};

const HELD: RunState = RunState::Paused {
    cause: PauseCause::Person,
};

fn wait_id(run: &str) -> String {
    format!("pause-{run}")
}

impl FileRuns {
    /// Asks for the run to be held. Asking twice is the same as asking once. The error says why the run cannot be.
    pub fn pause(self: &Arc<Self>, phases: &Phases, run: &str) -> Result<(), String> {
        let own = self
            .live_of(run)
            .ok_or_else(|| format!("run {run} is over, or Collide does not hold it"))?;
        let mut live = locked(&own);
        match &live.ctx.run_state {
            RunState::Running {} => {}
            state if *state == HELD => return Ok(()),
            RunState::Paused { .. } => {
                return Err(format!(
                    "run {run} is already paused and waits for something else"
                ));
            }
            _ => return Err(format!("run {run} is over")),
        }
        if next_phase::is_due(&live) {
            self.hold_between_phases(phases, &mut live);
            return Ok(());
        }
        live.ctx.pause_asked = true;
        self.sync(&mut live);
        let key = PhaseKey::new(run, &live.ctx.phase_id()).map_err(|error| error.to_string())?;
        drop(live);
        phases.ask_pause(&key);
        Ok(())
    }

    /// Carries on a run its person paused.
    pub fn resume(self: &Arc<Self>, phases: &Phases, run: &str) -> Result<(), String> {
        let own = self
            .live_of(run)
            .ok_or_else(|| format!("run {run} is over, or Collide does not hold it"))?;
        // Before the lock: the wait for it can be long.
        let base = (self.config.base_env)(self.config.capture_wait).ok_or_else(|| {
            "the base environment was not captured in time, so the run cannot carry on".to_string()
        })?;
        let mut live = locked(&own);
        if live.ctx.run_state != HELD {
            return Err(if live.ctx.pause_asked {
                format!("run {run} is still ending its step; carry on once it is paused")
            } else {
                format!("run {run} is not paused by you")
            });
        }
        if !live.ctx.phase_due {
            return self.resume_session(phases, &mut live, &base);
        }
        self.record_run_state(phases, &mut live, RunState::Running {});
        self.sync(&mut live);
        drop(live);
        self.start_due_phase(phases, own);
        Ok(())
    }

    /// Holds a run whose next phase is chosen and not started.
    pub(super) fn hold_between_phases(&self, phases: &Phases, live: &mut Live) {
        self.record_run_state(phases, live, HELD);
        self.sync(live);
        self.held_by_person(&live.ctx.run, &live.ctx.phase_id());
    }

    pub(super) fn held_by_person(&self, run: &str, phase: &str) {
        self.config
            .metrics
            .wait_started(run, phase, WaitKind::Person, Some(&wait_id(run)));
        self.log(&format!("run {run}: paused by a person"));
    }

    /// After a start: a pause that was asked for and had not come when the last daemon ended is asked for again.
    pub(super) fn recover_pauses(self: &Arc<Self>, phases: &Phases) {
        let runs: Vec<Arc<Mutex<Live>>> = locked(&self.live).values().cloned().collect();
        for own in runs {
            let live = locked(&own);
            if !live.ctx.pause_asked || live.ctx.run_state != (RunState::Running {}) {
                continue;
            }
            let Ok(key) = PhaseKey::new(&live.ctx.run, &live.ctx.phase_id()) else {
                continue;
            };
            drop(live);
            if phases.state(&key) == Some(PhaseState::Running {}) {
                phases.ask_pause(&key);
            }
        }
    }
}
