//! `run.rewind` (ts-0399-wn): a paused run's branch goes back to one of its checkpoints ([`crate::rewind`]).

use super::{FileRuns, locked};
use crate::phases::Phases;
use crate::rewind::{RewindRequest, rewind_worktree};
use collide_core::change::ActorKind;
use collide_core::events::{EventBody, StepKind, StepResult};
use collide_core::owner::{RunRewindResult, RunRewound};
use std::path::PathBuf;

/// The name of the rewind step in the event log.
const STEP: &str = "collide/rewind";

impl FileRuns {
    /// What the run's last rewind kept, for a run the daemon holds a context of.
    pub fn rewound_of(&self, run: &str) -> Option<RunRewound> {
        self.live_of(run)
            .and_then(|live| locked(&live).ctx.rewound.clone())
    }

    /// Rewinds the run to `commit`. The run's lock is held throughout, so no answer or timer resumes it meanwhile.
    pub fn rewind(&self, phases: &Phases, run: &str, commit: &str) -> RunRewindResult {
        match self.try_rewind(phases, run, commit) {
            Ok(rewound) => RunRewindResult::Rewound { rewound },
            Err(message) => RunRewindResult::Refused { message },
        }
    }

    fn try_rewind(&self, phases: &Phases, run: &str, commit: &str) -> Result<RunRewound, String> {
        let live = self
            .live_of(run)
            .ok_or_else(|| format!("Collide holds no run {run} that can be rewound"))?;
        let mut live = locked(&live);
        let heads = self
            .config
            .store
            .phase_heads(run)
            .map_err(|e| format!("the run's checkpoints could not be read: {e}"))?;
        if !heads
            .iter()
            .any(|h| h.start_head == commit || h.end_head.as_deref() == Some(commit))
        {
            return Err(format!("{commit} is not a checkpoint of run {run}"));
        }
        self.check_folder(&live)?;
        let worktree = PathBuf::from(&live.ctx.workspace_path);
        let request = RewindRequest {
            run_id: run.to_string(),
            worktree: worktree.clone(),
            branch: live.ctx.branch.clone(),
            target_commit: commit.to_string(),
            current_state: live.ctx.run_state.clone(),
            actor: ActorKind::Person,
        };
        let done = rewind_worktree(&request, &self.config.git_env).map_err(|e| e.to_string())?;
        let folder = shell_quoted(&live.ctx.workspace_path);
        let mut restore = format!("git -C {folder} reset --hard {}", done.safety_ref);
        if done.snapshot {
            // The snapshot's commit is undone, which leaves its changes uncommitted as they were.
            restore.push_str(&format!(" && git -C {folder} reset HEAD~1"));
        }
        let rewound = RunRewound {
            commit: done.target_commit,
            safety_ref: done.safety_ref.clone(),
            restore,
        };
        live.ctx.rewound = Some(rewound.clone());
        self.save(&live.ctx);
        let written = self.write_event(
            phases,
            run,
            EventBody::StepOutcome {
                step: STEP.to_string(),
                kind: StepKind::Rewind,
                result: StepResult::Succeeded,
                detail: format!("{} kept in {}", done.previous_head, done.safety_ref),
            },
        );
        if let Err(error) = written {
            self.log(&format!("run {run}: the rewind was not recorded: {error}"));
        }
        Ok(rewound)
    }
}

fn shell_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}
