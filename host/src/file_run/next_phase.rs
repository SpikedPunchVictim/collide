//! What follows a phase of a prompt run (0.7; ts-0361-yk, ts-0363-by, ts-0365-ce):
//! the workflow engine says, from the workflow the run was started with, and this does it.
//!
//! - **The next phase** runs in the same worktree, once what the last mutating phase left is committed, with a fresh
//!   session of its own (Rule 4 of `docs/REVIEW_STRATEGY_BEST_PRACTICES.md`). The choice is stored before the phase
//!   starts, so a daemon that stops between the two starts it when it is back.
//! - **Read-only phases** (`review`, `adjudicate`, `acceptance`) never commit leftovers and are checked against the
//!   baseline `HEAD` + `git status --porcelain` captured at launch.
//! - **Required report sections** (`review.required_sections`) are verified on the phase's primary output; a missing
//!   section resumes that same session once with "finish the report", then asks the owner.
//! - **Decision scripts** (`then.script`) execute via `node` with `COLLIDE_RESULT` and a bounded timeout, preferring
//!   the compiled `.js` file in staged built-in packs and falling back to `.ts`. Tokens are validated by
//!   `collide_core::engine::advance`, refusing any undeclared token.
//! - **Owner asks** (`ask_human`) push a `QueueKind::AskHuman` item and pause the run cleanly; answering
//!   `ask_budget` with "Allow N more rounds" raises the round budget and routes back to `fix`.
//! - **One budget holds the run.** A phase gets what the phases before it left. When their cost is not known, or none
//!   is left, the run goes to its review.

use super::holds::{AGENT_REPORT, answer_tokens, gates_of};
use super::quick_run::cannot_run;
use super::{BudgetWait, FileRuns, Halt, Head, Live, locked, new_uuid, phase_id};
use crate::adapters::acp::antigravity::{is_antigravity, resolve_model_id};
use crate::builtin_roles::{BUILDER_ROLE_NAME, builder_role};
use crate::phases::{PhaseKey, Phases};
use crate::run_summary::{run_spend, spend_of};
use crate::workspace::Git;
use collide_core::adapter::PhaseOutcome;
use collide_core::domain::AskHumanCause;
use collide_core::engine::{
    Advance, PhaseEnded, ReadOnlyViolation, WorkspaceSnapshot, advance, check_protected_paths,
    check_read_only, path_glob_matches,
};
use collide_core::events::{BudgetScope, EventBody};
use collide_core::owner::{AnswerKind, QueueItem, QueueKind};
use collide_core::pack::PackManifest;
use collide_core::prompt::{PromptBody, PromptValues, phase_instruction, resolve_launch};
use collide_core::state::{PhaseState, RunState};
use collide_core::workflow::{Phase, Prompt, Then};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often a run may enter one phase: a workflow that goes back with no decision between would never end.
pub(super) const MAX_ROUNDS: u32 = 20;

/// Default round budget backstop matching `packs/collide/pack.yaml` (`launch.review_budget.default`).
const DEFAULT_REVIEW_BUDGET_ROUNDS: u32 = 5;

/// Default extra rounds added when the owner clicks Proceed on an `ask_budget` item without typing a number.
const DEFAULT_EXTRA_ROUNDS: u32 = 2;

/// The `ask_human` tokens of the review loop, which have answers of their own.
const REVIEW_ASKS: [&str; 5] = [
    "ask_budget",
    "ask_reversal",
    "ask_acceptance",
    "ask_missing_criteria",
    "ask_incomplete_report",
];

/// Wall-clock timeout for a workflow `then:` decision script.
const DECISION_SCRIPT_TIMEOUT: Duration = Duration::from_secs(30);

pub(super) enum AfterPhase {
    Continued,
    End(Option<RunState>),
}

pub(super) enum NextStep {
    /// The ended phase has gates, which run before anything follows it.
    Gates,
    /// A new phase (or single section-retry resume) was staged with `phase_due = true`.
    StartNext,
    /// The run paused waiting for the owner at `QueueKind::AskHuman`.
    AskedHuman,
    /// The workflow ended (or cannot proceed) and the run should finish for Review, with the workflow's outcome when
    /// `advance` produced one.
    EndRun(Option<RunState>),
    /// A phase check or `phase.after_end` hook failed the phase; record `message` and end the run as failed.
    FailPhase(String),
}

impl FileRuns {
    /// Initializes the first phase's role, definition, model, outputs, and required sections from the workflow table
    /// (for workflows such as `collide/review-agy` whose start phase uses a non-default agent or model).
    pub(super) fn init_start_phase(&self, ctx: &mut super::RunContext) -> Result<(), String> {
        let Some(quick) = ctx.quick.clone() else {
            return Ok(());
        };
        let Some(table) = quick.table.as_ref() else {
            return Ok(());
        };
        let Some(start) = table.start_phase() else {
            return Ok(());
        };
        let Some(Phase::Agent(agent)) = table.phases.get(start) else {
            return Ok(());
        };
        let pack_name = quick
            .workflow
            .split_once('/')
            .map(|(p, _)| p)
            .unwrap_or("collide");
        let pack_loaded = self
            .read_pack_files_with_extra(&quick.board, &ctx.repo, pack_name, &quick.extra_packs)
            .ok();
        let profile = quick.profile_def();
        let (role_key, role, definition) = self.resolve_phase_role(
            &quick.board,
            &ctx.repo,
            pack_name,
            pack_loaded.as_ref(),
            &quick.extra_packs,
            &agent.role,
            profile,
        );
        let Some(role) = role else {
            return Ok(());
        };
        if is_antigravity(&role.agent)
            && let Some(model) = role.model.as_deref()
        {
            let resolved = match ctx.phase_models.get(start).cloned() {
                Some(explicit) => explicit,
                None => {
                    let chosen =
                        if let Some(override_name) = profile.and_then(|p| p.models.get(model)) {
                            collide_core::resolve::check_model_name(model, override_name, None)
                                .map_err(|error| error.to_string())?;
                            override_name.as_str()
                        } else {
                            model
                        };
                    collide_core::agent::ModelRef {
                        name: resolve_model_id(chosen),
                        id: None,
                    }
                }
            };
            ctx.model = Some(resolved);
            ctx.default_model = None;
        } else if let Some(explicit) = ctx.phase_models.get(start).cloned() {
            ctx.model = Some(explicit);
        } else if let Some(alias) = role.model.as_deref() {
            if let Some(resolved) =
                self.resolve_claude_phase_model(alias, profile, ctx.default_model.as_ref())?
            {
                ctx.model = Some(resolved);
            }
        }
        ctx.phase = start.to_string();
        ctx.rounds.entry(start.to_string()).or_insert(1);
        ctx.phase_role_name = Some(role_key);
        ctx.phase_role = Some(role);
        ctx.phase_definition = definition;
        ctx.phase_outputs = agent.outputs.clone();
        ctx.phase_required_sections = agent.required_sections.clone();
        Ok(())
    }

    /// Resolves a phase's `role` string against the workflow pack (when unqualified or matching `pack_name`), the
    /// built-in `collide/builder` fallback (for non-`collide` workflows declaring `role: collide/builder`), or the
    /// named pack's manifest (for cross-pack roles), then applies any matching `profile.roles` options.
    fn resolve_phase_role(
        &self,
        board: &str,
        repo: &str,
        pack_name: &str,
        workflow_pack: Option<&(PackManifest, PathBuf)>,
        extra_packs: &[super::quick_run::PinnedPack],
        agent_role: &str,
        profile: Option<&collide_core::profile::Profile>,
    ) -> (String, Option<collide_core::pack::Role>, Option<String>) {
        let (role_pack, local_role) = agent_role
            .split_once('/')
            .unwrap_or((pack_name, agent_role));
        let role_key = format!("{role_pack}/{local_role}");
        let (mut role, pack_dir) = if role_pack == pack_name {
            match workflow_pack {
                Some((manifest, dir)) => {
                    (manifest.roles.get(local_role).cloned(), Some(dir.clone()))
                }
                None => (None, None),
            }
        } else if role_key == BUILDER_ROLE_NAME {
            (Some(builder_role()), None)
        } else {
            match self.read_pack_files_with_extra(board, repo, role_pack, extra_packs) {
                Ok((manifest, dir)) => (manifest.roles.get(local_role).cloned(), Some(dir)),
                Err(_) => (None, None),
            }
        };
        if let (Some(role_mut), Some(options)) = (
            role.as_mut(),
            profile.and_then(|p| p.roles.get(&role_key)),
        ) {
            collide_core::profile::apply_role_options(role_mut, options);
        }
        let definition = role
            .as_ref()
            .and_then(|r| r.definition.as_deref())
            .zip(pack_dir.as_deref())
            .and_then(|(rel, dir)| fs::read_to_string(dir.join(rel)).ok())
            .map(|text| ensure_agent_frontmatter(local_role, &text));
        (role_key, role, definition)
    }

    /// Resolves a Claude role's declared model alias using `profile.models` (when overriding `alias`) and the user's
    /// `models.yaml`. Returns errors from `load_user_models` or `resolve_profile_model` instead of swallowing them
    /// into raw unvalidated strings. Only an unmapped alias without a profile override falls back to `default_model`.
    fn resolve_claude_phase_model(
        &self,
        alias: &str,
        profile: Option<&collide_core::profile::Profile>,
        default_model: Option<&collide_core::agent::ModelRef>,
    ) -> Result<Option<collide_core::agent::ModelRef>, String> {
        let has_override = profile.is_some_and(|p| p.models.contains_key(alias));
        let models = crate::models::load_user_models(self.config.home.as_deref())
            .map_err(|error| error.to_string())?;
        let mapping = models.mapping_for("claude");
        if has_override {
            return collide_core::profile::resolve_profile_model(alias, profile, &mapping, None)
                .map(Some)
                .map_err(|error| error.to_string());
        }
        match collide_core::resolve::resolve_model_alias(alias, &mapping, None) {
            Ok(model) => Ok(Some(model)),
            Err(collide_core::resolve::ResolveError::UnmappedAlias { .. }) => {
                Ok(default_model.cloned())
            }
            Err(error) => Err(error.to_string()),
        }
    }

    /// Starts the phase that follows the one that ended in `state`. Returns [`AfterPhase::End`] when none does and
    /// the run is to end (carrying the workflow's outcome when `advance` produced one).
    pub(super) fn go_to_next_phase(
        self: &Arc<Self>,
        phases: &Phases,
        live: &mut Live,
        state: &PhaseState,
    ) -> AfterPhase {
        if *state != (PhaseState::Ended {}) {
            return AfterPhase::End(None);
        }
        let Some(own) = self.live_of(&live.ctx.run) else {
            return AfterPhase::End(None);
        };
        match self.choose_next(phases, live) {
            Ok(NextStep::EndRun(outcome)) => return AfterPhase::End(outcome),
            Ok(NextStep::FailPhase(message)) => {
                let run = live.ctx.run.clone();
                let phase = live.ctx.phase_id();
                self.log(&format!("run {run}: phase `{phase}` failed: {message}"));
                self.record_phase_failure(&run, &phase, &message);
                return AfterPhase::End(Some(RunState::Failed {}));
            }
            Err(message) => {
                let run = &live.ctx.run;
                self.log(&format!("run {run}: it goes to its review: {message}"));
                return AfterPhase::End(None);
            }
            next => self.go_on(phases, own, live, next),
        }
        AfterPhase::Continued
    }

    /// Puts the run at the phase that follows, not started yet.
    fn choose_next(&self, phases: &Phases, live: &mut Live) -> Result<NextStep, String> {
        let Some(quick) = live.ctx.quick.clone() else {
            return Ok(NextStep::EndRun(None));
        };
        let Some(table) = quick.table.clone() else {
            return Ok(NextStep::EndRun(None));
        };
        let last = live.ctx.phase.clone();
        let last_phase_id = live.ctx.phase_id();
        let last_phase_dir = self
            .config
            .runs_dir
            .join(&live.ctx.run)
            .join(&last_phase_id);
        let last_read_only = live.ctx.role().read_only;

        // 1. Read-only verification, protectedPaths (`at: phase-end`), and leftover commit.
        let mut after_snapshot: Option<WorkspaceSnapshot> = None;
        if last_read_only && let Some(location) = live.workspace.location() {
            let worktree = Path::new(&location.path);
            let git_dir = Path::new(&location.git_dir);
            let rel_phase_dir = phase_dir_rel(worktree, &last_phase_dir);
            if let Some(before) = live.ctx.read_only_snapshot.as_ref() {
                let after = capture_workspace_snapshot(&self.config.git_env, worktree, git_dir)?;
                if let Err(violation) = check_read_only(before, &after, &rel_phase_dir) {
                    live.ctx.skip_leftover_commit = true;
                    return Ok(NextStep::FailPhase(format_read_only_violation(
                        &last, violation,
                    )));
                }
                after_snapshot = Some(after);
            } else if let (Some(before_head), Some(before_status)) = (
                live.ctx.read_only_head.as_deref(),
                live.ctx.read_only_status.as_deref(),
            ) && let Err(msg) =
                check_read_only_unchanged(&self.config.git_env, worktree, before_head, before_status)
            {
                live.ctx.skip_leftover_commit = true;
                return Ok(NextStep::FailPhase(format!(
                    "read-only phase `{last}` modified the checkout: {msg}"
                )));
            }
        }
        let protected_globs = self.protected_at_phase_end_globs(&quick, &live.ctx.repo);
        if !protected_globs.is_empty()
            && let Some(before) = live.ctx.protected_snapshot.as_ref()
            && let Some(location) = live.workspace.location()
        {
            let worktree = Path::new(&location.path);
            let git_dir = Path::new(&location.git_dir);
            let rel_phase_dir = phase_dir_rel(worktree, &last_phase_dir);
            let after = match after_snapshot.take() {
                Some(snap) => snap,
                None => capture_filtered_snapshot(
                    &self.config.git_env,
                    worktree,
                    git_dir,
                    &protected_globs,
                )?,
            };
            if let Err(paths) =
                check_protected_paths(before, &after, &rel_phase_dir, &protected_globs)
            {
                live.ctx.skip_leftover_commit = true;
                return Ok(NextStep::FailPhase(format!(
                    "phase `{last}` modified protected paths: {}",
                    paths.join(", ")
                )));
            }
        }
        if !last_read_only {
            self.commit_leftovers(&live.workspace)?;
        }

        // Flag agent tool config edits without pausing the next automatic phase (0.3).
        self.record_config_edits(live, &quick);

        self.record_head(&live.ctx.run, &last_phase_id, &live.workspace, Head::End);

        // 1b. Save any declared phase outputs returned in the agent's final reply (`stdout.log`) when writing outside
        // the worktree was refused (e.g. read-only phases under `--away`).
        if !live.ctx.phase_outputs.is_empty() {
            let out_dir = live
                .ctx
                .report_dir_override
                .as_deref()
                .map(Path::new)
                .unwrap_or(&last_phase_dir);
            capture_phase_outputs_from_stdout(&last_phase_dir, out_dir, &live.ctx.phase_outputs);
        }

        // 2. Check required sections on the ended phase's primary output (e.g. `review/findings.md`).
        if !live.ctx.phase_required_sections.is_empty() {
            let output_name = live
                .ctx
                .phase_outputs
                .first()
                .map(String::as_str)
                .unwrap_or("findings.md");
            let report_dir = live
                .ctx
                .report_dir_override
                .as_deref()
                .map(PathBuf::from)
                .unwrap_or_else(|| last_phase_dir.clone());
            let report_path = report_dir.join(output_name);
            let missing =
                missing_required_sections(&report_path, &live.ctx.phase_required_sections);
            if !missing.is_empty() {
                if !live.ctx.review_section_retried {
                    let spent = self.run_cost(live)?;
                    let run_over = live.ctx.budget_usd.is_some_and(|budget| spent >= budget);
                    let session_spent = (spent - live.ctx.replaced_spent_usd).max(0.0);
                    let role_cap = live
                        .ctx
                        .role()
                        .budget
                        .as_ref()
                        .map(|b| b.usd + live.ctx.session_budget_extra_usd);
                    let role_over = role_cap.is_some_and(|cap| session_spent >= cap);
                    let ctx = &mut live.ctx;
                    ctx.review_section_retried = true;
                    ctx.report_dir_override = Some(report_dir.to_string_lossy().into_owned());
                    ctx.attempt += 1;
                    ctx.fresh_session = false;
                    ctx.task_text = format!(
                        "Finish the report in `{}`. Your previous report was missing these required section heading(s): {}. \
                         Do not edit repository files or move HEAD.",
                        report_path.display(),
                        missing.join(", ")
                    );
                    ctx.cache_written_ms = None;
                    // Keep `replaced_spent_usd` unchanged: this resumes the same phase session, and `run_cost`
                    // already counts every phase, instance, and resumed session once.
                    ctx.spent_usd = spent;
                    if run_over || role_over {
                        let (scope, budget) = if run_over {
                            (BudgetScope::Run, ctx.budget_usd)
                        } else {
                            (BudgetScope::Phase, role_cap)
                        };
                        ctx.phase_due = false;
                        self.hold_budget_ask(
                            phases,
                            live,
                            spent,
                            budget,
                            scope,
                            BudgetWait::SectionRetry,
                        );
                        return Ok(NextStep::AskedHuman);
                    }
                    ctx.phase_due = true;
                    return Ok(NextStep::StartNext);
                }
                live.ctx.report_dir_override = None;
                self.push_ask_human(
                    phases,
                    live,
                    "ask_incomplete_report",
                    AGENT_REPORT,
                    &format!(
                        "The reviewer report is still missing required section(s): {}",
                        missing.join(", ")
                    ),
                    vec![format!("{last_phase_id}/{output_name}")],
                    Vec::new(),
                );
                return Ok(NextStep::AskedHuman);
            }
            live.ctx.report_dir_override = None;
        }

        if !gates_of(Some(&table), &last).is_empty() {
            live.ctx.gate_next = Some(0);
            return Ok(NextStep::Gates);
        }
        self.run_after_end_or_route(phases, live, 0, BTreeMap::new())
    }

    /// What the ended phase's `then:` says, once its checks and gates have passed.
    pub(super) fn route(&self, phases: &Phases, live: &mut Live) -> Result<NextStep, String> {
        let Some(quick) = live.ctx.quick.clone() else {
            return Ok(NextStep::EndRun(None));
        };
        let Some(table) = quick.table.clone() else {
            return Ok(NextStep::EndRun(None));
        };
        let last = live.ctx.phase.clone();
        let last_round = live.ctx.rounds.get(&last).copied().unwrap_or(1);
        let last_phase_dir = self
            .config
            .runs_dir
            .join(&live.ctx.run)
            .join(live.ctx.phase_id());

        // 3. Evaluate `then:` decision script if declared.
        let last_phase_def = table.phases.get(&last);
        let token = match last_phase_def.and_then(Phase::then) {
            Some(Then::Decision(decision)) => {
                let pack_name = quick
                    .workflow
                    .split_once('/')
                    .map(|(p, _)| p)
                    .unwrap_or("collide");
                let (_, pack_dir) = self.read_pack_files_with_extra(
                    &quick.board,
                    &live.ctx.repo,
                    pack_name,
                    &quick.extra_packs,
                )?;
                let payload = build_decision_payload(
                    pack_name,
                    &last,
                    &last_phase_dir,
                    &self.config.runs_dir.join(&live.ctx.run),
                    live.ctx.last_adjudicate_phase_id.as_deref(),
                )?;
                let result = run_decision_script(
                    &pack_dir,
                    &decision.script,
                    &last_phase_dir,
                    &payload,
                    DECISION_SCRIPT_TIMEOUT,
                )?;
                Some(result.token)
            }
            _ => None,
        };

        let ended = PhaseEnded {
            phase: last.clone(),
            round: last_round,
            outcome: PhaseOutcome::Ended,
            token,
        };
        let next = advance(&table, &quick.workflow, &live.ctx.rounds, &ended)
            .map_err(|error| error.to_string())?;

        let show = match last_phase_def.and_then(Phase::then) {
            Some(Then::Decision(decision)) => decision.show.clone(),
            _ => Vec::new(),
        };
        self.follow(phases, live, &quick, &table, next, show)
    }

    /// Does what the table says follows. `show` is what an `ask_human` it leads to lists.
    pub(super) fn follow(
        &self,
        phases: &Phases,
        live: &mut Live,
        quick: &super::quick_run::QuickRun,
        table: &collide_core::workflow::Workflow,
        next: Advance,
        show: Vec<String>,
    ) -> Result<NextStep, String> {
        let last = live.ctx.phase.clone();
        let last_phase_id = live.ctx.phase_id();
        let last_phase_dir = self
            .config
            .runs_dir
            .join(&live.ctx.run)
            .join(&last_phase_id);
        // The phase whose `on:` the person answers: a `human` phase that leads to `ask_human`, else the last one.
        let source = live.ctx.human_phase.clone().unwrap_or_else(|| last.clone());

        match next {
            Advance::Ended { outcome } => Ok(NextStep::EndRun(Some(RunState::Ended { outcome }))),
            Advance::AskHuman {
                cause: AskHumanCause::Budget,
            } => {
                let spent = self.run_cost(live).unwrap_or(live.ctx.spent_usd);
                let budget = live.ctx.budget_usd;
                self.hold_budget_ask(
                    phases,
                    live,
                    spent,
                    budget,
                    BudgetScope::Run,
                    BudgetWait::Resume,
                );
                Ok(NextStep::AskedHuman)
            }
            Advance::AskHuman { cause } => {
                let (ask_token, title, cause) = match cause {
                    AskHumanCause::Decision { token } => (
                        token.clone(),
                        ask_human_title(&token, live.ctx.review_budget_rounds),
                        format!("decision:{token}"),
                    ),
                    AskHumanCause::Budget => unreachable!("handled above"),
                    AskHumanCause::AgentReport => (
                        "ask_human".to_string(),
                        "The agent stopped and reported".to_string(),
                        AGENT_REPORT.to_string(),
                    ),
                };
                let tokens = answer_tokens(table, &source);
                self.push_ask_human(phases, live, &ask_token, &cause, &title, show, tokens);
                Ok(NextStep::AskedHuman)
            }
            Advance::Failed => Ok(NextStep::EndRun(Some(RunState::Failed {}))),
            Advance::Stopped => Ok(NextStep::EndRun(Some(RunState::Stopped {}))),
            Advance::Phase { name, round } => {
                if round > MAX_ROUNDS {
                    return Err(format!("`{name}` has run {MAX_ROUNDS} times"));
                }
                if let Some(Phase::Human(human)) = table.phases.get(&name) {
                    self.hold_human(phases, live, table, &name, round, human);
                    return Ok(NextStep::AskedHuman);
                }
                if let Some(reason) = table
                    .phases
                    .get(&name)
                    .and_then(|phase| cannot_run(&name, phase))
                {
                    return Err(reason);
                }
                let spent = self.run_cost(live)?;
                if let Some(budget) = live.ctx.budget_usd
                    && spent >= budget
                {
                    self.hold_budget_ask(
                        phases,
                        live,
                        spent,
                        Some(budget),
                        BudgetScope::Run,
                        BudgetWait::Phase {
                            name,
                            round,
                            note: None,
                        },
                    );
                    return Ok(NextStep::AskedHuman);
                }
                self.stage_phase(
                    live,
                    quick,
                    table,
                    &name,
                    round,
                    &last,
                    &last_phase_dir,
                    spent,
                    None,
                )?;
                Ok(NextStep::StartNext)
            }
        }
    }

    /// Configures `live.ctx` to launch `name` (round `round`) with the pack's role, definition, prompt, and a fresh
    /// session UUID.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn stage_phase(
        &self,
        live: &mut Live,
        quick: &super::quick_run::QuickRun,
        table: &collide_core::workflow::Workflow,
        name: &str,
        round: u32,
        last_name: &str,
        last_phase_dir: &Path,
        spent: f64,
        owner_note: Option<&str>,
    ) -> Result<(), String> {
        let pack_name = quick
            .workflow
            .split_once('/')
            .map(|(p, _)| p)
            .unwrap_or("collide");
        let pack_loaded = self.read_pack_files_with_extra(
            &quick.board,
            &live.ctx.repo,
            pack_name,
            &quick.extra_packs,
        );
        let phase_def = table.phases.get(name);
        let next_phase_id = phase_id(name, round);
        let next_phase_dir = self
            .config
            .runs_dir
            .join(&live.ctx.run)
            .join(&next_phase_id);
        let round_budget = live
            .ctx
            .review_budget_rounds
            .unwrap_or(DEFAULT_REVIEW_BUDGET_ROUNDS);

        let run_dir = self.config.runs_dir.join(&live.ctx.run);
        let instruction = match (phase_def, &pack_loaded) {
            (Some(Phase::Agent(agent)), Ok((manifest, pack_dir))) => {
                let text = match &agent.prompt {
                    Prompt::Name(prompt) => read_template(manifest, pack_dir, prompt),
                    Prompt::Artifact(art) => {
                        read_artifact(&run_dir, &live.ctx.rounds, &art.artifact).map(Some)
                    }
                };
                text.and_then(|text| {
                    let Some(text) = text else { return Ok(None) };
                    // A run saved without launch values takes the pack's defaults.
                    let mut launch =
                        resolve_launch(&manifest.launch, &BTreeMap::new()).map_err(|errors| {
                            let reasons: Vec<String> =
                                errors.iter().map(ToString::to_string).collect();
                            reasons.join("; ")
                        })?;
                    launch.extend(quick.launch.clone());
                    let body = match &agent.prompt {
                        Prompt::Name(_) => PromptBody::Template(&text),
                        Prompt::Artifact(_) => PromptBody::Artifact(&text),
                    };
                    let values = PromptValues {
                        launch: &launch,
                        round,
                        instance: None,
                        phase_dir: &next_phase_dir.to_string_lossy(),
                    };
                    phase_instruction(body, &values)
                        .map(Some)
                        .map_err(|error| error.to_string())
                })
            }
            (Some(Phase::Agent(_)), Err(message)) => Err(message.clone()),
            _ => Ok(None),
        };
        let (prompt_body, prompt_error) = match instruction {
            Ok(body) => (body, None),
            Err(reason) => (
                None,
                Some(format!("phase `{name}` has no prompt: {reason}")),
            ),
        };

        let profile = quick.profile_def();
        let (role_name, role, definition, outputs, required_sections) = match phase_def {
            Some(Phase::Agent(agent)) => {
                let (role_key, role, definition) = self.resolve_phase_role(
                    &quick.board,
                    &live.ctx.repo,
                    pack_name,
                    pack_loaded.as_ref().ok(),
                    &quick.extra_packs,
                    &agent.role,
                    profile,
                );
                (
                    Some(role_key),
                    role,
                    definition,
                    agent.outputs.clone(),
                    agent.required_sections.clone(),
                )
            }
            _ => (None, None, None, Vec::new(), Vec::new()),
        };

        let first_turn = compose_phase_prompt(
            live.ctx.goal(),
            &quick.workflow,
            name,
            round,
            round_budget,
            last_name,
            &quick.base_commit,
            &live.ctx.branch,
            &next_phase_dir,
            last_phase_dir,
            &self.config.runs_dir.join(&live.ctx.run),
            live.ctx.last_adjudicate_phase_id.as_deref(),
            prompt_body.as_deref(),
            owner_note,
        );
        let session = new_uuid().map_err(|error| format!("making a session id: {error}"))?;
        let ctx = &mut live.ctx;
        if name == "adjudicate" {
            ctx.last_adjudicate_phase_id = Some(next_phase_id);
        }
        ctx.goal = ctx.goal().to_string();
        ctx.task_text = first_turn;
        ctx.prompt_error = prompt_error;
        ctx.phase = name.to_string();
        ctx.rounds.insert(name.to_string(), round);
        ctx.phase_due = true;
        ctx.phase_role_name = role_name;
        let is_agy_role = role.as_ref().is_some_and(|r| is_antigravity(&r.agent));
        let role_model = role.as_ref().and_then(|r| r.model.clone());
        ctx.phase_role = role;
        // Its preference, else (for Antigravity) the role's declared model (with profile override), else a Claude
        // role's declared alias (with profile override and models.yaml mapping), else the launch's own model.
        if let Some(model) = ctx.phase_models.get(name) {
            ctx.model = Some(model.clone());
        } else if is_agy_role
            && let Some(model) = role_model.as_deref()
        {
            let chosen = if let Some(override_name) = profile.and_then(|p| p.models.get(model)) {
                collide_core::resolve::check_model_name(model, override_name, None)
                    .map_err(|error| error.to_string())?;
                override_name.as_str()
            } else {
                model
            };
            ctx.model = Some(collide_core::agent::ModelRef {
                name: resolve_model_id(chosen),
                id: None,
            });
        } else if let Some(alias) = role_model.as_deref() {
            if let Some(resolved) =
                self.resolve_claude_phase_model(alias, profile, ctx.default_model.as_ref())?
            {
                ctx.model = Some(resolved);
            }
        } else if let Some(model) = ctx.default_model.as_ref() {
            ctx.model = Some(model.clone());
        }
        ctx.phase_definition = definition;
        ctx.phase_outputs = outputs;
        ctx.phase_required_sections = required_sections;
        ctx.review_section_retried = false;
        ctx.report_dir_override = None;
        ctx.read_only_head = None;
        ctx.read_only_status = None;
        ctx.read_only_snapshot = None;
        ctx.protected_snapshot = None;
        ctx.ask_token = None;
        ctx.ask_phase = None;
        ctx.human_phase = None;
        ctx.gate_next = None;
        ctx.point_wait = None;
        ctx.skip_leftover_commit = false;
        ctx.budget_wait = None;
        ctx.session_budget_extra_usd = 0.0;
        ctx.session_id = session;
        ctx.fresh_session = true;
        ctx.attempt = 0;
        ctx.cache_written_ms = None;
        ctx.replaced_spent_usd = spent;
        ctx.spent_usd = spent;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn push_ask_human(
        &self,
        phases: &Phases,
        live: &mut Live,
        ask_token: &str,
        cause: &str,
        title: &str,
        show: Vec<String>,
        tokens: Vec<String>,
    ) {
        live.ctx.ask_token = Some(ask_token.to_string());
        live.ctx.ask_phase = Some(live.ctx.phase_id());
        let id = format!("{}-ask-{ask_token}", live.ctx.run);
        let mut item = self.hold_item(live, id.clone(), QueueKind::AskHuman, title.to_string());
        item.show = show;
        item.detail = Some(ask_token.to_string());
        // The review loop's own asks take their own answers (`resume_ask_human`); any other takes a token of its
        // table, or only Stop when it has none.
        if REVIEW_ASKS.contains(&ask_token) {
            item.answers = vec![
                AnswerKind::Proceed,
                AnswerKind::Dismiss,
                AnswerKind::Stop,
                AnswerKind::Text,
            ];
        } else {
            item.answers = if tokens.is_empty() {
                vec![AnswerKind::Stop]
            } else {
                vec![AnswerKind::Text, AnswerKind::Stop]
            };
            item.tokens = tokens;
        }
        let run = live.ctx.run.clone();
        self.append(
            phases,
            &run,
            EventBody::AskHumanAsked {
                run: run.clone(),
                cause: cause.to_string(),
                queue_item: id,
            },
        );
        self.hold(phases, live, item);
    }

    /// Handles `Proceed` / `Text` on a review-loop `QueueKind::AskHuman` item.
    pub(super) fn resume_ask_human(
        self: &Arc<Self>,
        phases: &Phases,
        item: QueueItem,
        text: Option<String>,
    ) -> Result<(), String> {
        let restore = |message: String| {
            self.config.queue.restore(item.clone());
            message
        };
        let run = item
            .run
            .clone()
            .ok_or_else(|| restore("ask_human item has no run".to_string()))?;
        let own = self
            .live_of(&run)
            .ok_or_else(|| restore(format!("run {run} is not live")))?;
        let recorded_answer = text.as_deref().unwrap_or("proceed").to_string();
        let (target_phase, note) = {
            let mut live = locked(&own);
            let quick = live
                .ctx
                .quick
                .clone()
                .ok_or_else(|| restore("ask_human is only supported on prompt runs".to_string()))?;
            let table = quick
                .table
                .clone()
                .ok_or_else(|| restore("run has no stored workflow table".to_string()))?;
            let ask_token = live
                .ctx
                .ask_token
                .clone()
                .or(item.detail.clone())
                .unwrap_or_default();
            let last_name = live.ctx.phase.clone();
            let last_phase_dir = self.config.runs_dir.join(&run).join(live.ctx.phase_id());

            let (next_phase, owner_note, new_review_budget_rounds) = match ask_token.as_str() {
                "ask_budget" => {
                    let extra = parse_extra_rounds(text.as_deref());
                    let current = live
                        .ctx
                        .review_budget_rounds
                        .unwrap_or(DEFAULT_REVIEW_BUDGET_ROUNDS);
                    let updated = current.saturating_add(extra);
                    (
                        "fix",
                        Some(format!(
                            "Owner allowed {extra} more round(s) (new budget: {updated}). {}",
                            text.unwrap_or_default()
                        )),
                        Some(updated),
                    )
                }
                "ask_incomplete_report" => ("review", text, None),
                "ask_reversal" => (
                    "fix",
                    Some(format!(
                        "Owner accepted the reversal. {}",
                        text.unwrap_or_default()
                    )),
                    None,
                ),
                _ => (
                    "fix",
                    Some(format!(
                        "Owner requested fixing the unmet acceptance item(s). {}",
                        text.unwrap_or_default()
                    )),
                    None,
                ),
            };
            let next_round = live
                .ctx
                .rounds
                .get(next_phase)
                .copied()
                .map(|r| r + 1)
                .unwrap_or(1);
            let spent = self.run_cost(&live).map_err(restore)?;
            let prev_review_budget_rounds = live.ctx.review_budget_rounds;
            if let Some(updated) = new_review_budget_rounds {
                live.ctx.review_budget_rounds = Some(updated);
            }
            if let Some(budget) = live.ctx.budget_usd
                && spent >= budget
            {
                self.answered(phases, &item, &recorded_answer);
                self.hold_budget_ask(
                    phases,
                    &mut live,
                    spent,
                    Some(budget),
                    BudgetScope::Run,
                    BudgetWait::Phase {
                        name: next_phase.to_string(),
                        round: next_round,
                        note: owner_note,
                    },
                );
                self.sync(&mut live);
                return Ok(());
            }
            self.stage_phase(
                &mut live,
                &quick,
                &table,
                next_phase,
                next_round,
                &last_name,
                &last_phase_dir,
                spent,
                owner_note.as_deref(),
            )
            .map_err(|message| {
                live.ctx.review_budget_rounds = prev_review_budget_rounds;
                restore(message)
            })?;
            self.record_run_state(phases, &mut live, RunState::Running {});
            self.sync(&mut live);
            (next_phase.to_string(), owner_note)
        };
        let _ = (target_phase, note);
        self.answered(phases, &item, &recorded_answer);
        self.start_due_phase(phases, own);
        Ok(())
    }

    /// Handles `Dismiss` on a review-loop `QueueKind::AskHuman` item.
    pub(super) fn dismiss_ask_human(
        self: &Arc<Self>,
        phases: &Phases,
        item: QueueItem,
    ) -> Result<(), String> {
        let restore = |message: String| {
            self.config.queue.restore(item.clone());
            message
        };
        let run = item
            .run
            .clone()
            .ok_or_else(|| restore("ask_human item has no run".to_string()))?;
        let own = self
            .live_of(&run)
            .ok_or_else(|| restore(format!("run {run} is not live")))?;
        let start_next = {
            let mut live = locked(&own);
            let ask_token = live
                .ctx
                .ask_token
                .clone()
                .or(item.detail.clone())
                .unwrap_or_default();
            if matches!(
                ask_token.as_str(),
                "ask_acceptance" | "ask_missing_criteria"
            ) {
                // Owner chose "done with unmet items as carries" -> finish run for Review/merge.
                let to = self.finish_quick(
                    phases,
                    &mut live,
                    RunState::Ended {
                        outcome: collide_core::non_empty::NonEmpty::new("closed").unwrap(),
                    },
                );
                self.record_run_state(phases, &mut live, to);
                self.sync(&mut live);
                false
            } else {
                let quick = live
                    .ctx
                    .quick
                    .clone()
                    .ok_or_else(|| restore("ask_human is only supported on prompt runs".to_string()))?;
                let table = quick
                    .table
                    .clone()
                    .ok_or_else(|| restore("run has no stored workflow table".to_string()))?;
                let last_name = live.ctx.phase.clone();
                let last_phase_dir = self.config.runs_dir.join(&run).join(live.ctx.phase_id());
                let (next_phase, note) = if ask_token == "ask_budget" {
                    (
                        "acceptance",
                        "Owner dismissed budget pause to proceed to acceptance with blocking findings as carries.",
                    )
                } else {
                    (
                        "review",
                        "Owner rejected the reversal finding; re-run review without reversing the earlier decision.",
                    )
                };
                let next_round = live
                    .ctx
                    .rounds
                    .get(next_phase)
                    .copied()
                    .map(|r| r + 1)
                    .unwrap_or(1);
                let spent = self.run_cost(&live).map_err(restore)?;
                if let Some(budget) = live.ctx.budget_usd
                    && spent >= budget
                {
                    self.answered(phases, &item, "dismiss");
                    self.hold_budget_ask(
                        phases,
                        &mut live,
                        spent,
                        Some(budget),
                        BudgetScope::Run,
                        BudgetWait::Phase {
                            name: next_phase.to_string(),
                            round: next_round,
                            note: Some(note.to_string()),
                        },
                    );
                    self.sync(&mut live);
                    return Ok(());
                }
                self.stage_phase(
                    &mut live,
                    &quick,
                    &table,
                    next_phase,
                    next_round,
                    &last_name,
                    &last_phase_dir,
                    spent,
                    Some(note),
                )
                .map_err(restore)?;
                self.record_run_state(phases, &mut live, RunState::Running {});
                self.sync(&mut live);
                true
            }
        };
        self.answered(phases, &item, "dismiss");
        if start_next {
            self.start_due_phase(phases, own);
        } else {
            let live = locked(&own);
            self.forget_context(&live);
        }
        Ok(())
    }

    /// Total USD cost across every phase, fan-out instance, and resumed session of the run, counted once per
    /// recorded model call. Uses `live.ctx.spent_usd` as a floor so a resumed process's reported total is not lost if
    /// it lacked a per-turn delta. With a budget to keep, the current phase must have a recorded USD cost so a phase
    /// lacking cost data is never silently treated as `$0`. With no budget to keep, a cost nobody knows counts as
    /// nothing.
    pub(super) fn run_cost(&self, live: &Live) -> Result<f64, String> {
        let run = &live.ctx.run;
        let phase = live.ctx.cost_phase_id();
        let store = &self.config.store;
        let read = (|| -> Result<_, crate::store::StoreError> {
            Ok((store.spans(run)?, store.usage_rows(run, None)?))
        })();
        compute_run_cost(&phase, live.ctx.budget_usd, live.ctx.spent_usd, read)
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
                Err(Halt::Unverified {
                    wait,
                    gate,
                    message,
                }) => runs.pause_for_point_unverified(&phases, &mut live, wait, &gate, &message),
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

/// Pure cost-accounting check backing [`FileRuns::run_cost`].
fn compute_run_cost(
    phase: &str,
    budget_usd: Option<f64>,
    spent_usd: f64,
    read: Result<
        (
            Vec<crate::metrics_store::Span>,
            Vec<crate::metrics_store::UsageRow>,
        ),
        crate::store::StoreError,
    >,
) -> Result<f64, String> {
    match read {
        Ok((spans, usage)) => {
            let phase_cost = spend_of(phase, &spans, &usage);
            if budget_usd.is_some() && phase_cost.is_none() {
                return Err("the cost of its last phase is not known, and it has a budget".into());
            }
            Ok(run_spend(&spans, &usage)
                .or(phase_cost)
                .map_or(spent_usd, |cost| cost.max(spent_usd)))
        }
        Err(error) => Err(format!("the cost of its last phase was not read: {error}")),
    }
}

/// Whether the run waits for its phase to start: a stop meanwhile has ended it.
pub(super) fn is_due(live: &Live) -> bool {
    live.ctx.phase_due && live.ctx.run_state == (RunState::Running {})
}

/// Captures `HEAD` and `git status --porcelain -uall` before a `readOnly: true` phase starts.
pub(super) fn capture_read_only_baseline(
    git_env: &[(String, String)],
    worktree: &Path,
) -> (Option<String>, Option<String>) {
    let git = Git::with_env(git_env.to_vec());
    let head = git.text(worktree, &["rev-parse", "HEAD"]).ok();
    let status = git.text(worktree, &["status", "--porcelain", "-uall"]).ok();
    (head, status)
}

/// Computes `phase_dir` relative to `worktree` with `/` separators when it sits inside `worktree`, or `""` when it is
/// outside (the normal case for `runs_dir`).
pub(super) fn phase_dir_rel(worktree: &Path, phase_dir: &Path) -> String {
    let wt = fs::canonicalize(worktree).unwrap_or_else(|_| worktree.to_path_buf());
    let pd = fs::canonicalize(phase_dir).unwrap_or_else(|_| phase_dir.to_path_buf());
    pd.strip_prefix(&wt)
        .ok()
        .map(|rel| {
            rel.components()
                .filter_map(|c| match c {
                    Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

/// Computes a deterministic content fingerprint for a file (two independent FNV-1a 64-bit hashes plus byte length),
/// symlink target, or directory entry. Returns `None` when the path no longer exists.
fn fingerprint_entry(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        let target = fs::read_link(path).ok()?;
        return Some(format!("symlink:{}", target.to_string_lossy()));
    }
    if ft.is_dir() {
        return Some("dir".to_string());
    }
    let mut file = fs::File::open(path).ok()?;
    let mut buf = [0u8; 8192];
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    let mut len: u64 = 0;
    loop {
        use std::io::Read;
        let read = file.read(&mut buf).ok()?;
        if read == 0 {
            break;
        }
        len = len.wrapping_add(read as u64);
        for &byte in &buf[..read] {
            h1 ^= u64::from(byte);
            h1 = h1.wrapping_mul(0x100000001b3);
            h2 = h2.wrapping_mul(0x100000001b3);
            h2 ^= u64::from(byte);
        }
    }
    Some(format!("{len}:{h1:016x}{h2:016x}"))
}

/// Captures `HEAD` and fingerprints of every tracked and untracked-but-not-ignored file in `worktree`.
/// Ignored files are out of scope (0.7, `readOnly`).
pub(super) fn capture_workspace_snapshot(
    git_env: &[(String, String)],
    worktree: &Path,
    git_dir: &Path,
) -> Result<WorkspaceSnapshot, String> {
    capture_snapshot_inner(git_env, worktree, git_dir, None)
}

/// Captures `HEAD` and fingerprints only for tracked and untracked-but-not-ignored files matching `globs`.
pub(super) fn capture_filtered_snapshot(
    git_env: &[(String, String)],
    worktree: &Path,
    git_dir: &Path,
    globs: &[String],
) -> Result<WorkspaceSnapshot, String> {
    capture_snapshot_inner(git_env, worktree, git_dir, Some(globs))
}

fn capture_snapshot_inner(
    git_env: &[(String, String)],
    worktree: &Path,
    git_dir: &Path,
    globs: Option<&[String]>,
) -> Result<WorkspaceSnapshot, String> {
    let git = Git::with_env(git_env.to_vec()).for_worktree(worktree, git_dir);
    let head = git
        .text(worktree, &["rev-parse", "HEAD"])
        .map_err(|e| format!("reading HEAD: {e}"))?;
    let tracked = git
        .run(worktree, &["ls-files", "-z"])
        .map_err(|e| format!("listing tracked files: {e}"))?;
    let untracked = git
        .run(worktree, &["ls-files", "--others", "--exclude-standard", "-z"])
        .map_err(|e| format!("listing untracked files: {e}"))?;
    let mut files = BTreeMap::new();
    for raw in [tracked, untracked]
        .iter()
        .flat_map(|buf| buf.split(|b| *b == 0))
        .filter(|name| !name.is_empty())
    {
        let rel = String::from_utf8_lossy(raw).into_owned();
        if let Some(patterns) = globs
            && !patterns.iter().any(|glob| path_glob_matches(glob, &rel))
        {
            continue;
        }
        if files.contains_key(&rel) {
            continue;
        }
        if let Some(fp) = fingerprint_entry(&worktree.join(&rel)) {
            files.insert(rel, fp);
        }
    }
    Ok(WorkspaceSnapshot { head, files })
}

fn format_read_only_violation(phase: &str, violation: ReadOnlyViolation) -> String {
    match violation {
        ReadOnlyViolation::HeadMoved { before, after } => {
            format!("read-only phase `{phase}` moved HEAD from {before} to {after}")
        }
        ReadOnlyViolation::FilesChanged { paths } => {
            format!(
                "read-only phase `{phase}` modified files outside phase.dir: {}",
                paths.join(", ")
            )
        }
    }
}

/// Verifies a `readOnly: true` phase neither moved `HEAD` nor changed the worktree status.
pub(super) fn check_read_only_unchanged(
    git_env: &[(String, String)],
    worktree: &Path,
    before_head: &str,
    before_status: &str,
) -> Result<(), String> {
    let git = Git::with_env(git_env.to_vec());
    let after_head = git
        .text(worktree, &["rev-parse", "HEAD"])
        .map_err(|e| format!("reading HEAD: {e}"))?;
    if after_head != before_head {
        return Err(format!("HEAD moved from {before_head} to {after_head}"));
    }
    let after_status = git
        .text(worktree, &["status", "--porcelain", "-uall"])
        .map_err(|e| format!("reading git status: {e}"))?;
    if after_status != before_status {
        let before_lines: std::collections::BTreeSet<&str> = before_status.lines().collect();
        let after_lines: std::collections::BTreeSet<&str> = after_status.lines().collect();
        let mut files: Vec<String> = before_lines
            .symmetric_difference(&after_lines)
            .filter_map(|line| line.get(3..).map(str::to_string))
            .collect();
        files.sort();
        files.dedup();
        if files.is_empty() {
            return Err("working tree files were modified".to_string());
        }
        return Err(format!("files changed: {}", files.join(", ")));
    }
    Ok(())
}

/// Extracts declared phase output files from the final `type: "result"` message in `<stdout_dir>/stdout.log`
/// whenever a file is not already present in `<out_dir>`. Supports tagged fenced blocks
/// (```` ```json:decision-state.json ```` or ```` ```markdown:round-record.md ````) and, when a phase declares exactly
/// one output (e.g. `review` -> `findings.md`), falls back to saving the full result text.
pub(super) fn capture_phase_outputs_from_stdout(
    stdout_dir: &Path,
    out_dir: &Path,
    outputs: &[String],
) {
    let stdout_path = stdout_dir.join("stdout.log");
    let Ok(raw) = fs::read_to_string(&stdout_path) else {
        return;
    };
    let mut last_result: Option<String> = None;
    let mut acp_turn = String::new();
    for line in raw.lines() {
        let Ok(val) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if val.get("type").and_then(Value::as_str) == Some("result")
            && let Some(text) = val.get("result").and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            last_result = Some(text.to_string());
        } else if val.get("method").and_then(Value::as_str) == Some("session/update") {
            let update = val.pointer("/params/update").unwrap_or(&Value::Null);
            match update.get("sessionUpdate").and_then(Value::as_str) {
                Some("tool_call") => acp_turn.clear(),
                Some("agent_message_chunk") => {
                    if let Some(text) = update.pointer("/content/text").and_then(Value::as_str) {
                        acp_turn.push_str(text);
                    }
                }
                _ => {}
            }
        }
    }
    let Some(result_text) =
        last_result.or_else(|| (!acp_turn.trim().is_empty()).then_some(acp_turn))
    else {
        return;
    };
    for name in outputs {
        let target = out_dir.join(name);
        if target.is_file() {
            continue;
        }
        if let Some(body) = extract_tagged_fence(&result_text, name) {
            let _ = fs::write(&target, body);
        } else if outputs.len() == 1 {
            let _ = fs::write(&target, format!("{}\n", result_text.trim()));
        }
    }
}

/// Extracts the body of a fenced code block tagged with `:<filename>` or `<filename>` (for example
/// ```` ```json:decision-state.json ```` or ```` ```decision-state.json ````).
pub(super) fn extract_tagged_fence(text: &str, filename: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let needle = filename.trim().to_ascii_lowercase();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some(info) = trimmed.strip_prefix("```") {
            let info_lower = info.trim().to_ascii_lowercase();
            let matches = info_lower == needle
                || info_lower.ends_with(&format!(":{needle}"))
                || info_lower.ends_with(&format!(" {needle}"));
            if matches {
                let mut body = Vec::new();
                i += 1;
                while i < lines.len() && lines[i].trim() != "```" {
                    body.push(lines[i]);
                    i += 1;
                }
                return Some(format!("{}\n", body.join("\n")));
            }
        }
        i += 1;
    }
    None
}

/// Returns any declared required headings missing from `report_path` (case-insensitive Markdown headings, also
/// accepting bold inline labels such as `**Verdict:**`).
pub(super) fn missing_required_sections(report_path: &Path, required: &[String]) -> Vec<String> {
    let Ok(text) = fs::read_to_string(report_path) else {
        return required.to_vec();
    };
    let headings: Vec<String> = text
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim_start();
            let raw = if trimmed.starts_with('#') {
                trimmed.trim_start_matches('#').trim()
            } else if let Some(rest) = trimmed.strip_prefix("**") {
                let (label, _) = rest.split_once("**")?;
                label.trim()
            } else {
                return None;
            };
            let heading = raw.trim_end_matches(':').trim().to_ascii_lowercase();
            (!heading.is_empty()).then_some(heading)
        })
        .collect();
    required
        .iter()
        .filter(|req| {
            let needle = req.trim().to_ascii_lowercase();
            !headings
                .iter()
                .any(|h| h == &needle || h.starts_with(&format!("{needle} ")))
        })
        .cloned()
        .collect()
}

/// Ensures an agent definition Markdown file starts with YAML frontmatter containing `description:`.
pub(super) fn ensure_agent_frontmatter(role_name: &str, text: &str) -> String {
    if text.starts_with("---\n") || text.starts_with("---\r\n") {
        text.to_string()
    } else {
        format!("---\ndescription: Collide {role_name} role.\n---\n{text}")
    }
}

fn parse_extra_rounds(text: Option<&str>) -> u32 {
    text.and_then(|s| {
        s.split_whitespace()
            .find_map(|tok| tok.parse::<u32>().ok().filter(|n| *n > 0))
    })
    .unwrap_or(DEFAULT_EXTRA_ROUNDS)
}

fn ask_human_title(token: &str, current_budget: Option<u32>) -> String {
    match token {
        "ask_reversal" => "A review finding would reverse an earlier decision; choose Proceed (accept reversal/fix), Dismiss (reject reversal), or Stop".to_string(),
        "ask_budget" => format!(
            "Blocking findings remain at the review round budget ({}). Proceed to allow more rounds (or enter a number), Dismiss to carry them to acceptance, or Stop.",
            current_budget.unwrap_or(DEFAULT_REVIEW_BUDGET_ROUNDS)
        ),
        "ask_acceptance" => "One or more acceptance criteria are unmet or unverified; Proceed to fix them, Dismiss to close with carries, or Stop".to_string(),
        "ask_missing_criteria" => "Task has no success criteria to check; Proceed to fix, Dismiss to close, or Stop".to_string(),
        other => format!("Workflow paused for human decision (`{other}`)"),
    }
}

/// The text of the pack's prompt `name`. `None` when the pack declares no prompt of that name: the phase is then
/// given the task alone.
pub(super) fn read_template(
    manifest: &PackManifest,
    pack_dir: &Path,
    name: &str,
) -> Result<Option<String>, String> {
    let Some(rel) = manifest.prompts.get(name) else {
        return Ok(None);
    };
    fs::read_to_string(pack_dir.join(rel))
        .map(Some)
        .map_err(|error| format!("the prompt `{name}` was not read from `{rel}`: {error}"))
}

/// The text of the artifact `<phase>/<file>`, from the latest round of that phase. Only a regular file in the phase's
/// folder is read: a link there could name any file of the machine.
fn read_artifact(
    run_dir: &Path,
    rounds: &BTreeMap<String, u32>,
    artifact: &str,
) -> Result<String, String> {
    let missing = |why: String| format!("the artifact `{artifact}` is missing: {why}");
    let (phase, file) = artifact
        .split_once('/')
        .ok_or_else(|| missing("it does not name a phase and a file".to_string()))?;
    let round = *rounds
        .get(phase)
        .ok_or_else(|| missing(format!("`{phase}` has not run")))?;
    if !Path::new(file)
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(missing("it leaves the phase's folder".to_string()));
    }
    let folder = run_dir.join(phase_id(phase, round));
    let path = folder.join(file);
    let inside = fs::canonicalize(&path)
        .and_then(|real| Ok(real.starts_with(fs::canonicalize(&folder)?)))
        .map_err(|error| missing(error.to_string()))?;
    if !inside || !fs::symlink_metadata(&path).is_ok_and(|found| found.is_file()) {
        return Err(missing("it is not a file of that phase".to_string()));
    }
    fs::read_to_string(&path).map_err(|error| missing(error.to_string()))
}

fn build_decision_payload(
    pack_name: &str,
    phase: &str,
    phase_dir: &Path,
    run_dir: &Path,
    last_adjudicate_phase_id: Option<&str>,
) -> Result<Value, String> {
    if pack_name != "collide" {
        let state_path = phase_dir.join("decision-state.json");
        return if state_path.is_file() {
            Ok(json!({
                "mode": "decide",
                "statePath": state_path,
            }))
        } else {
            Ok(json!({
                "mode": "decide",
                "phase": phase,
                "phaseDir": phase_dir,
                "runDir": run_dir,
            }))
        };
    }
    match phase {
        "acceptance" => {
            let path = phase_dir.join("acceptance.json");
            if !path.is_file() {
                return Err(format!("missing {}", path.display()));
            }
            Ok(json!({
                "mode": "acceptance",
                "acceptancePath": path,
            }))
        }
        "closing_fix" => {
            let adj_id = last_adjudicate_phase_id
                .ok_or("closing_fix has no prior adjudicate decision-state.json")?;
            let state_path = run_dir.join(adj_id).join("decision-state.json");
            let closing_path = phase_dir.join("closing-fix.json");
            if !state_path.is_file() {
                return Err(format!("missing {}", state_path.display()));
            }
            if !closing_path.is_file() {
                return Err(format!("missing {}", closing_path.display()));
            }
            Ok(json!({
                "mode": "decide",
                "statePath": state_path,
                "closingFixPath": closing_path,
            }))
        }
        _ => {
            let state_path = phase_dir.join("decision-state.json");
            if !state_path.is_file() {
                return Err(format!("missing {}", state_path.display()));
            }
            Ok(json!({
                "mode": "decide",
                "statePath": state_path,
            }))
        }
    }
}

pub(super) struct DecisionScriptOutput {
    pub(super) token: String,
    #[allow(dead_code)]
    pub(super) reason: Option<String>,
}

/// Resolves a decision script under `pack_dir`, preferring compiled `.js` over `.ts` when staged.
fn resolve_script_path(pack_dir: &Path, script_rel: &str) -> Result<PathBuf, String> {
    if let Some(stem) = script_rel.strip_suffix(".ts") {
        let js = pack_dir.join(format!("{stem}.js"));
        if js.is_file() {
            return Ok(js);
        }
    }
    let direct = pack_dir.join(script_rel);
    if direct.is_file() {
        return Ok(direct);
    }
    Err(format!(
        "decision script `{script_rel}` not found under {}",
        pack_dir.display()
    ))
}

/// Executes a pack decision script with `COLLIDE_RESULT` and bounded timeout.
pub(super) fn run_decision_script(
    pack_dir: &Path,
    script_rel: &str,
    phase_dir: &Path,
    payload: &Value,
    timeout: Duration,
) -> Result<DecisionScriptOutput, String> {
    let script_path = resolve_script_path(pack_dir, script_rel)?;
    fs::create_dir_all(phase_dir).map_err(|e| format!("creating {}: {e}", phase_dir.display()))?;
    let result_path = phase_dir.join("decision-result.json");
    let _ = fs::remove_file(&result_path);

    let mut child = Command::new("node")
        .arg(&script_path)
        .env("COLLIDE_RESULT", &result_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("starting decision script `{}`: {e}", script_path.display()))?;

    if let Some(mut stdin) = child.stdin.take() {
        let bytes = serde_json::to_vec(payload).map_err(|e| format!("encoding payload: {e}"))?;
        stdin
            .write_all(&bytes)
            .map_err(|e| format!("writing decision script stdin: {e}"))?;
    }

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "decision script `{script_rel}` timed out after {}s",
                    timeout.as_secs()
                ));
            }
            Err(e) => {
                return Err(format!("waiting for decision script `{script_rel}`: {e}"));
            }
        }
    };
    if !status.success() {
        let mut stderr = String::new();
        if let Some(mut err_pipe) = child.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut err_pipe, &mut stderr);
        }
        return Err(format!(
            "decision script `{script_rel}` failed ({status}): {}",
            stderr.trim()
        ));
    }
    let raw = fs::read_to_string(&result_path)
        .map_err(|e| format!("reading decision result {}: {e}", result_path.display()))?;
    let parsed: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("parsing decision result {}: {e}", result_path.display()))?;
    if parsed.get("status").and_then(Value::as_str) != Some("ok") {
        return Err(format!(
            "decision script `{script_rel}` returned non-ok result: {parsed}"
        ));
    }
    let token = parsed
        .pointer("/outputs/token")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| {
            format!("decision script `{script_rel}` returned no `outputs.token`: {parsed}")
        })?
        .to_string();
    let reason = parsed
        .pointer("/outputs/reason")
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok(DecisionScriptOutput { token, reason })
}

#[allow(clippy::too_many_arguments)]
fn compose_phase_prompt(
    goal: &str,
    workflow: &str,
    phase_name: &str,
    round: u32,
    round_budget: u32,
    last_name: &str,
    base_commit: &str,
    branch: &str,
    next_phase_dir: &Path,
    last_phase_dir: &Path,
    run_dir: &Path,
    last_adjudicate_phase_id: Option<&str>,
    template: Option<&str>,
    owner_note: Option<&str>,
) -> String {
    let mut out = String::new();
    if let Some(body) = template {
        out.push_str(body.trim());
        out.push_str("\n\n---\n\n");
    }
    out.push_str(&format!(
        "## Phase Context\n- Workflow: `{workflow}`\n- Phase: `{phase_name}` (round {round})\n- Phase directory (write outputs here): `{}`\n- Prior phase: `{last_name}` (`{}`)\n- Diff range: `{base_commit}..HEAD` on branch `{branch}`\n",
        next_phase_dir.display(),
        last_phase_dir.display(),
    ));
    // Never leak budget/stakes into fresh read-only `review` briefs (Rule 4).
    if phase_name == "adjudicate" {
        out.push_str(&format!("- Round budget: `{round_budget}`\n"));
        let report_a = run_dir.join("r1a/findings.md");
        let report_b = run_dir.join("r1b/findings.md");
        if last_name == "review_b" && report_a.is_file() && report_b.is_file() {
            out.push_str(&format!(
                "- Reviewer A report (Neon): `{}`\n- Reviewer B report (Helium): `{}`\n",
                report_a.display(),
                report_b.display()
            ));
        } else {
            out.push_str(&format!(
                "- Reviewer report: `{}`\n",
                last_phase_dir.join("findings.md").display()
            ));
        }
    }
    if (phase_name == "fix" || phase_name == "closing_fix")
        && let Some(adj_id) = last_adjudicate_phase_id
    {
        out.push_str(&format!(
            "- Fix brief: `{}`\n",
            run_dir.join(adj_id).join("fix-brief.md").display()
        ));
    }
    if let Some(note) = owner_note.filter(|n| !n.trim().is_empty()) {
        out.push_str(&format!("\n## Owner Guidance\n{}\n", note.trim()));
    }
    out.push_str(&format!("\n## Task\n{goal}\n"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_required_sections_matches_markdown_headings_case_insensitively() {
        let dir = std::env::temp_dir().join(format!("collide-sec-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("findings.md");
        fs::write(
            &path,
            "### Verdict\nClean.\n\n### Findings\nNone.\n\n### Checks run\n- cargo test: pass\n",
        )
        .unwrap();
        let req = vec![
            "verdict".into(),
            "findings".into(),
            "acceptance".into(),
            "checks run".into(),
        ];
        assert_eq!(missing_required_sections(&path, &req), vec!["acceptance"]);
        fs::write(
            &path,
            "**Verdict:** Clean.\n\n### Findings:\nNone.\n\n**Acceptance**:\n- c1: met\n\n### Checks run\n- ok\n",
        )
        .unwrap();
        assert!(missing_required_sections(&path, &req).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn capture_phase_outputs_reconstructs_acp_chunks_after_last_tool_call() {
        let dir = std::env::temp_dir().join(format!("collide-acp-cap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let stdout = [
            json!({"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"working..."}}}}),
            json!({"method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"1"}}}),
            json!({"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"```markdown:findings.md\n### Verdict\nClean.\n"}}}}),
            json!({"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"### Findings\nNone.\n```"}}}}),
        ]
        .iter()
        .map(|v| serde_json::to_string(v).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
        fs::write(dir.join("stdout.log"), format!("{stdout}\n")).unwrap();
        capture_phase_outputs_from_stdout(&dir, &dir, &["findings.md".into()]);
        let saved = fs::read_to_string(dir.join("findings.md")).unwrap();
        assert_eq!(saved, "### Verdict\nClean.\n### Findings\nNone.\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_agent_frontmatter_wraps_plain_markdown_and_keeps_existing_frontmatter() {
        let wrapped = ensure_agent_frontmatter("reviewer", "# Reviewer\nRead only.");
        assert!(wrapped.starts_with("---\ndescription: Collide reviewer role.\n---\n# Reviewer"));
        let already = "---\ndescription: Custom.\n---\n# Custom";
        assert_eq!(ensure_agent_frontmatter("reviewer", already), already);
    }

    #[test]
    fn an_artifact_is_read_from_the_latest_round_and_a_missing_one_is_named() {
        let dir = std::env::temp_dir().join(format!("collide-art-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let folder = dir.join(phase_id("brief", 2));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("x.md"), "the brief").unwrap();
        fs::write(dir.join("secret"), "s").unwrap();
        std::os::unix::fs::symlink(dir.join("secret"), folder.join("link.md")).unwrap();
        let rounds = BTreeMap::from([("brief".to_string(), 2)]);
        assert_eq!(
            read_artifact(&dir, &rounds, "brief/x.md").as_deref(),
            Ok("the brief")
        );
        for artifact in [
            "brief/none.md",
            "other/x.md",
            "x.md",
            "brief/../secret",
            "brief/link.md",
        ] {
            let reason = read_artifact(&dir, &rounds, artifact).unwrap_err();
            assert!(reason.contains(artifact), "{reason}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_extra_rounds_reads_first_positive_integer_or_defaults() {
        assert_eq!(parse_extra_rounds(Some("3")), 3);
        assert_eq!(parse_extra_rounds(Some("allow 4 more")), 4);
        assert_eq!(parse_extra_rounds(Some("0")), DEFAULT_EXTRA_ROUNDS);
        assert_eq!(parse_extra_rounds(None), DEFAULT_EXTRA_ROUNDS);
    }

    #[test]
    fn review_prompt_context_never_leaks_round_budget() {
        let prompt = compose_phase_prompt(
            "Task goal",
            "collide/review",
            "review",
            2,
            5,
            "fix",
            "abc123",
            "collide/r1",
            Path::new("/runs/r1/review.2"),
            Path::new("/runs/r1/fix"),
            Path::new("/runs/r1"),
            Some("adjudicate"),
            Some("# Review"),
            None,
        );
        assert!(!prompt.to_ascii_lowercase().contains("budget"));
    }

    #[test]
    fn extract_tagged_fence_reads_named_output_blocks() {
        let sample = "Summary\n\n```json:decision-state.json\n{\"round\":1}\n```\n\n```markdown:round-record.md\n# Round 1\n```\n";
        assert_eq!(
            extract_tagged_fence(sample, "decision-state.json").as_deref(),
            Some("{\"round\":1}\n")
        );
        assert_eq!(
            extract_tagged_fence(sample, "round-record.md").as_deref(),
            Some("# Round 1\n")
        );
        assert_eq!(extract_tagged_fence(sample, "missing.json"), None);
    }

    #[test]
    fn run_decision_script_executes_real_next_ts_and_returns_token() {
        let pack_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../packs/collide");
        let phase_dir =
            std::env::temp_dir().join(format!("collide-dec-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&phase_dir);
        fs::create_dir_all(&phase_dir).unwrap();
        let state = json!({
            "round": 1,
            "budget": 5,
            "clean_rounds_required": 1,
            "consecutive_clean_rounds": 0,
            "closing_fix_done": false,
            "closing_fix_changed_behavior": false,
            "closing_fix_reviewed": false,
            "last_round_findings": [{
                "id": "r1-A-1",
                "claim": "bug",
                "evidence": "src/a.rs:1",
                "severity": "high",
                "blocking": true,
                "producer": "src/b.rs:2",
                "found_by": ["A"],
                "verdict": "accepted",
                "destination": "fix"
            }]
        });
        let out = run_decision_script(
            &pack_dir,
            "src/workflow/next.ts",
            &phase_dir,
            &json!({ "mode": "decide", "state": state }),
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(out.token, "fix");
        let _ = fs::remove_dir_all(&phase_dir);
    }

    #[test]
    fn run_cost_errors_when_current_phase_has_no_usd_cost_under_budget() {
        use crate::metrics_store::UsageRow;
        use collide_core::agent::{Money, Usage, UsageQuality, UsageScope};

        let row = |phase: &str, turn: i64, amount: Option<f64>| UsageRow {
            phase: phase.to_string(),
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
                cost: amount.map(|amount| Money {
                    amount,
                    currency: "USD".to_string(),
                }),
                model_time_ms: None,
                first_answer_ms: None,
                model: None,
            },
        };

        let usage = vec![row("make", 1, Some(0.40)), row("verify", 2, None)];
        // Phase 2 has no USD cost while `budget_usd` is set: must error instead of returning phase 1's $0.40.
        assert!(compute_run_cost("verify", Some(1.0), 0.40, Ok((vec![], usage.clone()))).is_err());
        assert!(compute_run_cost("verify", Some(1.0), 0.0, Ok((vec![], usage.clone()))).is_err());
        // Without a run budget, unknown current-phase cost still falls back to recorded run spend.
        let unbounded = compute_run_cost("verify", None, 0.40, Ok((vec![], usage))).unwrap();
        assert!((unbounded - 0.40).abs() < 1e-9, "{unbounded}");
        // Once phase 2 records a USD cost, total sums across both phases.
        let both = vec![row("make", 1, Some(0.40)), row("verify", 2, Some(0.25))];
        let total = compute_run_cost("verify", Some(1.0), 0.40, Ok((vec![], both))).unwrap();
        assert!((total - 0.65).abs() < 1e-9, "{total}");
    }

    #[test]
    fn cost_phase_id_checks_completed_section_retry_even_after_override_is_cleared() {
        use crate::metrics_store::UsageRow;
        use collide_core::agent::{Money, Usage, UsageQuality, UsageScope};

        let row = |phase: &str, turn: i64, amount: Option<f64>| UsageRow {
            phase: phase.to_string(),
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
                cost: amount.map(|amount| Money {
                    amount,
                    currency: "USD".to_string(),
                }),
                model_time_ms: None,
                first_answer_ms: None,
                model: None,
            },
        };

        // Before `<phase>.f` starts (`BudgetWait::SectionRetry`), check the ended base phase.
        assert_eq!(
            super::super::cost_phase_id(
                "review",
                1,
                Some(&BudgetWait::SectionRetry),
                Some("/runs/r/review"),
                true,
            ),
            "review"
        );
        // After `<phase>.f` finishes and `report_dir_override` is cleared for routing, still check `rev.f`.
        let phase = super::super::cost_phase_id("review", 1, None, None, true);
        assert_eq!(phase, "rev.f");
        assert_eq!(
            super::super::cost_phase_id("review", 2, None, None, true),
            "rev.2f"
        );
        // Base phase has USD cost, completed retry lacks USD cost: under a run budget this must error.
        let usage = vec![row("review", 1, Some(0.40)), row("rev.f", 2, None)];
        assert!(compute_run_cost(&phase, Some(1.0), 0.40, Ok((vec![], usage))).is_err());
    }

    #[test]
    fn compute_run_cost_propagates_store_read_errors_without_run_budget() {
        let err = || crate::store::StoreError::Io {
            context: "reading usage".into(),
            source: std::io::Error::other("disk error"),
        };
        assert!(compute_run_cost("verify", Some(1.0), 0.40, Err(err())).is_err());
        assert!(compute_run_cost("verify", None, 0.40, Err(err())).is_err());
    }

    #[test]
    fn read_only_baseline_and_check_agree_with_untracked_directory() {
        let dir = std::env::temp_dir().join(format!(
            "collide-ro-baseline-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let git_env: Vec<(String, String)> = vec![
            ("GIT_AUTHOR_NAME".into(), "Test".into()),
            ("GIT_AUTHOR_EMAIL".into(), "test@example.com".into()),
            ("GIT_COMMITTER_NAME".into(), "Test".into()),
            ("GIT_COMMITTER_EMAIL".into(), "test@example.com".into()),
        ];
        let git = Git::with_env(git_env.clone());
        git.run(&dir, &["init"]).unwrap();
        fs::write(dir.join("a.txt"), "hello\n").unwrap();
        git.run(&dir, &["add", "a.txt"]).unwrap();
        git.run(&dir, &["commit", "-m", "init"]).unwrap();

        fs::create_dir_all(dir.join("untracked_dir")).unwrap();
        fs::write(dir.join("untracked_dir/f.txt"), "one\n").unwrap();

        let (head, status) = capture_read_only_baseline(&git_env, &dir);
        let head = head.unwrap();
        let status = status.unwrap();
        assert!(
            status.contains("untracked_dir/f.txt"),
            "expected -uall path in baseline status, got: {status:?}"
        );
        assert_eq!(
            check_read_only_unchanged(&git_env, &dir, &head, &status),
            Ok(())
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
