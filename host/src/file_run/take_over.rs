//! Taking over a running headless phase in an interactive terminal (0.11; ts-0410-tx).
//!
//! Switches the phase's shim from headless pipes to a PTY running `claude --resume <session_id>`, with the agent
//! scrub recorded in `env_removed`, `--mcp-config`/`--strict-mcp-config`, no `--max-budget-usd` (measured S2), and a
//! minimal `--settings` file holding only a `SessionStart` hook so `/clear` updates the session id used by later
//! headless resumes.

use super::{
    FileRuns, Halt, RUN_TEMP_DIR, find_on_path, layered_env, locked,
};
use crate::adapters::acp::antigravity::is_antigravity;
use crate::adapters::claude::PROGRAM;
use crate::adapters::claude::launch::{
    latest_recorded_session_id, take_over_launch_spec, write_session_hook_settings,
};
use crate::builtin_roles::BUILDER_ROLE_NAME;
use crate::env_keep;
use crate::phases::{PhaseKey, PhaseSpec, Phases, TAKE_OVER_NOTICE};
use crate::shim::ChildStdio;
use collide_core::adapter::LaunchRequest;
use collide_core::agent::SessionStart;
use collide_core::state::RunState;
use collide_core::workflow::{AgentPhase, Prompt};
use std::fs;
use std::path::{Path, PathBuf};

fn halt_message(halt: Halt) -> String {
    match halt {
        Halt::Refused(problems) => problems
            .into_iter()
            .map(|p| p.message)
            .collect::<Vec<_>>()
            .join("; "),
        Halt::Disk(pause) => pause.queue_item().title,
        Halt::Unverified { message, .. } => message,
    }
}

impl FileRuns {
    /// Whether `FileRuns` holds a live context for `run`.
    pub fn has_run(&self, run: &str) -> bool {
        self.live_of(run).is_some()
    }

    /// The active session id of `phase` in `run`: checks the take-over `SessionStart` hook log first (so `/clear`
    /// updates are visible immediately), then falls back to `RunContext::session_id`.
    pub fn session_id_of(&self, run: &str, phase: &str) -> Option<String> {
        if let Some(latest) =
            latest_recorded_session_id(&self.config.runs_dir.join(run).join(phase))
        {
            return Some(latest);
        }
        let live = self.live_of(run)?;
        let live = locked(&live);
        (live.ctx.phase_id() == phase).then(|| live.ctx.session_id.clone())
    }

    /// Switches a running headless phase into an interactive PTY terminal in the same session.
    ///
    /// Returns the session id resumed. The phase stays `running` across the switch; closing the terminal detaches,
    /// and `claude` exiting or `run.end_take_over` ends the phase and runs its gates.
    pub fn take_over(
        &self,
        phases: &Phases,
        run: &str,
        phase: &str,
        cols: u16,
        rows: u16,
    ) -> Result<String, String> {
        let own = self
            .live_of(run)
            .ok_or_else(|| format!("the daemon has no live run {run}"))?;
        let base = (self.config.base_env)(self.config.capture_wait).ok_or_else(|| {
            "the base environment was not captured in time, so the phase cannot be taken over"
                .to_string()
        })?;
        let key = PhaseKey::new(run, phase).map_err(|error| error.to_string())?;
        let (session_id, removed, spec) = {
            let live = locked(&own);
            if live.ctx.run_state != (RunState::Running {}) {
                return Err(format!("run {run} is not running"));
            }
            if live.ctx.phase_id() != phase {
                return Err(format!(
                    "phase {phase} is not the active phase of run {run} (active: {})",
                    live.ctx.phase_id()
                ));
            }
            let role = live.ctx.role();
            if is_antigravity(&role.agent) {
                return Err(
                    "this adapter does not support taking over a running phase in a terminal"
                        .to_string(),
                );
            }
            let location = live
                .workspace
                .location()
                .ok_or_else(|| "the run's worktree has no location".to_string())?;
            let run_dir = self.config.runs_dir.join(run);
            let phase_dir = run_dir.join(phase);
            let snapshot_dir = run_dir.join("snapshot");
            let board = live.ctx.quick.as_ref().map(|quick| quick.board.as_str());
            let plan = self
                .sandbox_plan(&run_dir, &location, &live.ctx, board, None)
                .map_err(halt_message)?;
            let run_temp = run_dir.join(RUN_TEMP_DIR);
            fs::create_dir_all(&run_temp)
                .map_err(|error| format!("creating {}: {error}", run_temp.display()))?;
            let session_id = latest_recorded_session_id(&phase_dir)
                .unwrap_or_else(|| live.ctx.session_id.clone());
            let hook_settings = write_session_hook_settings(&run_dir, &phase_dir)
                .map_err(|error| format!("preparing session hook settings: {error}"))?;
            let active_role_name = live
                .ctx
                .phase_role_name
                .as_deref()
                .unwrap_or(BUILDER_ROLE_NAME)
                .to_string();
            let request = LaunchRequest {
                role_name: active_role_name.clone(),
                role,
                phase_name: phase.to_string(),
                phase: AgentPhase {
                    role: active_role_name,
                    prompt: Prompt::Name("task".to_string()),
                    label: None,
                    gates: Vec::new(),
                    outputs: live.ctx.phase_outputs.clone(),
                    required_sections: live.ctx.phase_required_sections.clone(),
                    record: false,
                    sandbox: None,
                    on_cold: live.ctx.on_cold,
                    fanout: None,
                    env: Default::default(),
                    then: None,
                },
                model: live.ctx.model.clone(),
                session: SessionStart::Resume {
                    id: session_id.clone(),
                },
                cwd: PathBuf::from(&location.path),
                snapshot_dir,
                prompt: String::new(),
                budget_left_usd: None,
                sandbox: plan,
            };
            let launch = take_over_launch_spec(&request, hook_settings.as_deref())
                .map_err(|error| format!("the take-over launch line: {error}"))?;
            let start_us = phases.run_start_us(run).unwrap_or_default();
            let extra = layered_env(&request.role.env, &launch.env, run, start_us);
            let keep = env_keep::read(self.config.home.as_deref().map(Path::new), board)
                .map_err(|message| format!("the keep list of the scrub: {message}"))?;
            let scrubbed = base.for_scrubbed_child(&launch.env_strip, &keep, &extra);
            let mut env = scrubbed.env;
            let removed = scrubbed.removed;
            let temp_names: &[&str] = if cfg!(windows) {
                &["TMPDIR", "TEMP", "TMP"]
            } else {
                &["TMPDIR"]
            };
            for name in temp_names {
                env.retain(|known, _| !(cfg!(windows) && known.eq_ignore_ascii_case(name)));
                env.insert(name.to_string(), run_temp.to_string_lossy().into_owned());
            }
            self.put_collide_first(&run_dir, &mut env)
                .map_err(halt_message)?;
            let program = find_on_path(PROGRAM, env.get("PATH").map(String::as_str))
                .ok_or_else(|| {
                    format!("`{PROGRAM}` is not on the PATH of the base environment")
                })?;
            let spec = PhaseSpec {
                program,
                args: launch.argv,
                env,
                cwd: launch.cwd,
                stdio: ChildStdio::Pty { rows, cols },
            };
            (session_id, removed, spec)
        };

        phases.prepare_take_over(&key)?;
        if let Err(error) = phases.start_take_over_phase(&key, &spec) {
            phases.cancel_take_over(&key);
            return Err(format!("starting take-over terminal: {error}"));
        }

        {
            let mut live = locked(&own);
            live.ctx.env_removed = removed;
            live.ctx.cache_written_ms = Some(self.now_ms());
            self.save(&live.ctx);
        }
        self.log(&format!(
            "run {run}: phase {phase} taken over in terminal; {TAKE_OVER_NOTICE}"
        ));
        Ok(session_id)
    }
}
