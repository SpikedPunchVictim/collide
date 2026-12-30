//! The start and the end of a board task's run (`run.start`, `run.diff`; ts-0078-ye). Its phases are those of the
//! workflow it was started with, read from the board's packs and kept with the run; what follows each is the
//! engine's to say (the `next_phase` module). The task's moves are still written here, in [`QUICK`], and a test holds
//! them to what `packs/collide/pack.yaml` declares; ts-0372-qr reads them from the workflow.
//!
//! It is a file-task run ([`super`]) with a board and a scratch task. It shares the file run's worktree, phase, pause
//! and answer code, and adds:
//!
//! - **The start.** `run.start` takes one task and a workflow, `collide/quick` when none is named. It is refused, in
//!   Collide's words, for a workflow the board does not have or that starts with a phase the daemon cannot run
//!   yet, for a checkout whose `HEAD` is detached, and for a task
//!   that is not `ready`. The base branch and its commit are read once and recorded in the run's context
//!   (`QuickRun`); the worktree is made from that commit, never from the symbolic `HEAD`, so a checkout that moves
//!   on changes nothing. The worktree is on `collide/<run>`.
//! - **The task moves by category.** `active` at the start and `review` at the end ([`QUICK`]), with the category
//!   name's own status looked up by the source: no status name is written here (plan revision 23). The start is under
//!   `FileRuns::claims`, so two starts cannot both take one ready task; a start that fails after the claim puts the
//!   task back to `ready`.
//! - **The end.** The phase's end hook (`FileRuns::finish_quick`) commits what the agent left uncommitted, in a
//!   commit of Collide's own that says so, so that the diff the person reviews is exactly what accept merges. The
//!   run ends `ended(done)`, `failed` or `stopped`, the task goes to `review`, and one `Review` item is in the Queue
//!   before the run shows as final: with accept, re-prompt and discard for a run that is done, and with re-prompt and
//!   discard alone for one that is not, so no worktree is left with no way to remove it. A failed or stopped run's
//!   leftovers are committed too, so its diff shows them; only a run that is done can fail on that commit (a hook of
//!   the repository that refuses it).
//! - **The context stays.** A prompt run's context is kept in the store after the run ends, because accept,
//!   re-prompt and discard (ts-0079, ts-0080) need its worktree, branch, base and session. Accept (the `accept` module)
//!   removes the worktree and keeps the context, with the workspace `removed`, so `run.get` still knows the run.
//! - **Re-prompt and discard** are in the `reprompt` and `discard` modules: a re-prompt is a new run that takes over
//!   this run's worktree, and a discard deletes the worktree and the branch.
//! - **The diff.** [`FileRuns::diff`] is [`crate::run_diff`] between the recorded commit and the branch's head.

use super::next_phase::read_template;
use super::{Begin, FileRuns, Live, locked, problem};
use crate::adapters::claude::env_strip;
use crate::adapters::claude::user_config::{endpoint_in_environment, read_user_config};
use crate::boards;
use crate::guard_mode;
use crate::run_diff::{self, DiffError};
use crate::run_store::RunLaunch;
use crate::scratch::{self, ScratchSource};
use crate::sources::changed_event;
use crate::workspace::{BuiltinWorkspace, Git};
use collide_core::board::BoardProfiles;
use collide_core::change::{Actor, ActorKind};
use collide_core::engine::{
    check_start_refusals, check_task_accepts, eval_workflow_when, lifecycle_when_vars, lookup_role,
    matching_before_status_bindings, matching_point_bindings, op_target_status, resolve_start,
    root_start_warning, workflow_task_ref,
};
use collide_core::item::Category;
use collide_core::owner::{
    AnswerKind, LaunchProblem, PreviewBadge, PreviewHook, PreviewPhase, PreviewProfile,
    PreviewSetting, PreviewTask, ProfileReason, QueueItem, QueueKind, RunDiffResult,
    RunPreviewParams, RunPreviewResult, RunStartParams, RunTaskRef, SettingLayer, ViewSource,
};
use collide_core::pack::{PackManifest, SchemaObject, StartAt};
use collide_core::points::Point;
use collide_core::ports::TaskProvider;
use collide_core::profile::{
    Profile, ProfileSource, RoleConfig, apply_role_options, check_profile, find_profile,
    pick_profile, user_profile_refusals,
};
use collide_core::prompt::{LinkedItem, linked_section, resolve_launch};
use collide_core::provider::{ApplyParams, ApplyResult, ChangeCause, GetParams, InitializeResult, Task};
use collide_core::settings::ConfigFile;
use collide_core::settings_layers::{LayerInputs, PackSettings, ProfileUse, settings_layers};
use collide_core::state::RunState;
use collide_core::workflow::{ASK_HUMAN, Phase, Prompt, Target, Then, Workflow, WorkflowOp};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The workflow a run has when none is named, and where a run moves its task.
pub struct QuickSequence {
    pub workflow: &'static str,
    /// The category the task moves to when the run starts.
    pub on_start: Category,
    /// The category the task moves to when the run ends done (and, here, however it ends: the review is where the
    /// person decides).
    pub on_end: Category,
    /// The category the task moves to when accept merges the run. In the engine this is the task source's operation
    /// that follows an `integrate` (0.4); the pack declares none yet, so it is written here.
    pub on_merged: Category,
    /// The category the task moves to when the person discards the run's work.
    pub on_discarded: Category,
}

pub const QUICK: QuickSequence = QuickSequence {
    workflow: "collide/quick",
    on_start: Category::Active,
    on_end: Category::Review,
    on_merged: Category::Done,
    on_discarded: Category::Dropped,
};

/// The built-in review workflow name (`packs/collide/pack.yaml`).
pub const REVIEW_WORKFLOW: &str = "collide/review";

fn default_workflow() -> String {
    QUICK.workflow.to_string()
}

/// Profiles, board defaults, view profile/workflow, and settings files gathered for resolving a run's profile.
#[derive(Debug, Clone, Default)]
pub struct ProfileContext {
    pub repo_profiles: BTreeMap<String, Profile>,
    pub user_profiles: BTreeMap<String, Profile>,
    pub pack_profiles: Vec<(String, BTreeMap<String, Profile>)>,
    pub board_profiles: BoardProfiles,
    pub board_workflow: Option<String>,
    pub view_profile: Option<String>,
    pub view_workflow: Option<String>,
    pub view_source: Option<ViewSource>,
    pub user_config: ConfigFile,
    pub user_board_config: ConfigFile,
    pub repo_config: ConfigFile,
    pub pack_settings: Vec<(String, BTreeMap<String, SchemaObject>)>,
    /// Origin of every pack currently loaded for this board.
    pub pack_origins: BTreeMap<String, crate::board_load::PackOrigin>,
    /// Names of loaded packs that come from a `dev:` folder.
    pub dev_packs: BTreeSet<String>,
    /// Names of user packs installed in `~/.config/collide/packs.yaml` (whether or not enabled on this board).
    pub installed_user_packs: BTreeSet<String>,
}

/// A pack switched on for a single run (for example via a profile's `packs.on`), pinned in [`QuickRun`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinnedPack {
    pub name: String,
    pub manifest: collide_core::pack::PackManifest,
    pub dir: PathBuf,
    #[serde(default)]
    pub dev: bool,
}

/// The profile resolved for a run at preview/launch time, pinned into [`QuickRun`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct ResolvedProfile {
    pub(super) name: String,
    pub(super) reason: ProfileReason,
    pub(super) source: ProfileSource,
    pub(super) profile: Profile,
    /// Pack names permitted to be switched off at runtime for this profile's source:
    /// `PackOrigin::User` packs (and installed user packs) for a user profile;
    /// `PackOrigin::Repo` packs for a repo profile; none for a pack profile.
    #[serde(default, alias = "allowed_user_packs")]
    pub(super) allowed_packs: Vec<String>,
}

/// Reads and moves tasks belonging to non-scratch board sources (`plan`, `github`, etc.) on behalf of [`FileRuns`].
pub trait BoardTaskOps: Send + Sync {
    /// The workflow `name` (`<pack>/<workflow>`) as the packs of `board`, whose checkout is `root`, declare it now.
    fn read_workflow(&self, board: &str, root: &str, name: &str) -> Result<Workflow, String>;

    /// Delays Desk turn-end checkout checks on `checkout` until the returned guard is dropped, so a merge and its
    /// [`BoardTaskOps::note_own_merge`] call are observed atomically.
    fn pause_desk_watch(&self, _checkout: &std::path::Path) -> Option<Box<dyn Send>> {
        None
    }

    /// Notifies the daemon that Collide merged commits `before..=after` into `checkout` (e.g., `integrate`),
    /// so the Desk turn-end check does not flag them.
    fn note_own_merge(&self, _checkout: &std::path::Path, _before: &str, _after: &str) {}

    /// Loads the profiles, board defaults, view profile, and settings files for `board`.
    fn profile_context(
        &self,
        _board: &str,
        _root: &str,
        _view: Option<&str>,
    ) -> Result<ProfileContext, String> {
        Ok(ProfileContext::default())
    }

    /// Loads the manifest and on-disk folder of `pack_name` (e.g. `"collide"`) for `board`.
    fn pack_files(
        &self,
        _board: &str,
        _root: &str,
        pack_name: &str,
    ) -> Result<(collide_core::pack::PackManifest, std::path::PathBuf), String> {
        Err(format!(
            "pack files for `{pack_name}` are not available on this task bridge"
        ))
    }

    /// Reads one task by `<source>:<id>` key on `board`.
    fn read_task(&self, board: &str, key: &str) -> Result<Task, LaunchProblem>;

    /// Moves `key` on `board` to the source's declared status for `category`, emitting the change event as `run`.
    fn move_task(
        &self,
        phases: &crate::phases::Phases,
        board: &str,
        key: &str,
        category: Category,
        run: &str,
        line: &str,
    ) -> Result<(), String>;

    /// What the source of `key` declared at `initialize`, for checking `accepts` and workflow ops.
    fn task_declared(&self, _board: &str, _key: &str) -> Result<InitializeResult, String> {
        Err("source declarations are not available on this task bridge".to_string())
    }

    /// The effective `questions.keep` policy for `key`'s source on `board`, after checking source capabilities.
    fn questions_keep(&self, _board: &str, _key: &str) -> collide_core::questions::QuestionsKeep {
        collide_core::questions::QuestionsKeep::Local
    }

    /// Writes one run question (answered, or unanswered at run end) to its task's source according to
    /// `questions.keep`. Returns `Ok(true)` when it was written to the source (`notes` or `items`), `Ok(false)` when
    /// kept local or not applicable.
    fn keep_question(
        &self,
        _phases: &crate::phases::Phases,
        _board: &str,
        _question: &collide_core::owner::RunQuestion,
    ) -> Result<bool, String> {
        Ok(false)
    }

    /// Every pack loaded for `board`, with its manifest and on-disk folder.
    fn loaded_packs(
        &self,
        _board: &str,
        _root: &str,
    ) -> Result<Vec<(String, collide_core::pack::PackManifest, std::path::PathBuf)>, String> {
        Ok(Vec::new())
    }

    /// Loads specific installed user packs (named in `wanted`) for a user profile's `packs.on`, enforcing `packs.lock`,
    /// `dev:` trust, and manifest checks.
    fn load_user_packs(
        &self,
        _board: &str,
        _root: &str,
        wanted: &[String],
    ) -> Result<Vec<PinnedPack>, String> {
        Err(format!(
            "cannot load user pack(s) {} on this task bridge",
            wanted.join(", ")
        ))
    }

    /// Runs one `on_start` or `on_end` workflow op through the task's source (firing `task.before_status` before any
    /// status-moving op, passing `category` directly to `apply`, and recording touched files when the source writes a
    /// checkout).
    #[allow(clippy::too_many_arguments)]
    fn apply_workflow_op(
        &self,
        phases: &crate::phases::Phases,
        board: &str,
        key: &str,
        _workflow: &str,
        op: &WorkflowOp,
        run: &str,
        line: &str,
        _launch: &BTreeMap<String, serde_json::Value>,
        _enqueue_if_busy: bool,
        _disabled_packs: &[String],
        _extra_packs: &[PinnedPack],
    ) -> Result<(), String> {
        if let Some(category) = op
            .args
            .get("category")
            .and_then(|v| serde_json::from_value::<Category>(v.clone()).ok())
        {
            return self.move_task(phases, board, key, category, run, line);
        }
        Err(format!(
            "workflow op `{}` is not available on this task bridge",
            op.op
        ))
    }
}

/// The Review item's title for a run that is done.
pub(super) const READY_TITLE: &str = "The agent finished and its changes are ready to review";

/// The Review item's title for a run that was stopped.
const STOPPED_TITLE: &str = "The run was stopped; re-prompt the agent or discard its work";

/// The Review item's title for a run that was stopped because its phase reached its budget.
const BUDGET_TITLE: &str = "The run stopped at its budget; re-prompt the agent or discard its work";

/// The Review item's title for a run that failed, with the cause the phase recorded when there is one.
fn failed_title(cause: Option<String>) -> String {
    match cause {
        Some(cause) => format!("The run failed ({cause}); re-prompt the agent or discard its work"),
        None => "The run failed; re-prompt the agent or discard its work".to_string(),
    }
}

/// The subject of the commit Collide makes of what the agent left uncommitted.
pub const LEFTOVER_COMMIT: &str = "Commit what the agent left uncommitted";
const LEFTOVER_BODY: &str = "The agent's phase ended with changes it had not committed. Collide committed them, so the \
                             diff under review is exactly what accepting the run merges.";

/// What a prompt run keeps beside a file run's context: the board and the task, and where the run started from. The
/// branch is the one the checkout was on, and the commit is the one it pointed at, both when the run started.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct QuickRun {
    pub(super) board: String,
    /// `<source>:<id>` (e.g. `scratch:1`, `plan:ts-0319-wy`).
    pub(super) task: String,
    /// Workflow name (`collide/quick` or `collide/review`). Defaults to `collide/quick` for older persisted contexts.
    #[serde(default = "default_workflow")]
    pub(super) workflow: String,
    /// The workflow as it was when the run started, so a change to its pack does not change a run on the way. `None`
    /// for a run from before it was kept.
    #[serde(default)]
    pub(super) table: Option<Workflow>,
    pub(super) base_branch: String,
    pub(super) base_commit: String,
    /// The run this one re-prompts, when it does: it took over that run's worktree and resumed its session.
    #[serde(default)]
    pub(super) follows: Option<String>,
    /// The run a re-prompt of this one started, once it has started.
    #[serde(default)]
    pub(super) followed_by: Option<String>,
    /// Whether the board's Desk started the run (ts-0461-sr).
    #[serde(default)]
    pub(super) from_desk: bool,
    /// The launch values of the workflow's pack, resolved at the start ([`resolve_launch`]).
    #[serde(default)]
    pub(super) launch: BTreeMap<String, serde_json::Value>,
    /// The profile resolved at launch, pinned so later edits cannot affect a live run.
    #[serde(default)]
    pub(super) profile: Option<ResolvedProfile>,
    /// Extra packs switched on for this run by the profile's `packs.on`, pinned at launch.
    #[serde(default)]
    pub(super) extra_packs: Vec<PinnedPack>,
}

impl QuickRun {
    /// The phase the run's workflow starts with. `None` for a run from before its workflow was kept.
    pub(super) fn start_phase(&self) -> Option<&str> {
        self.table.as_ref()?.start_phase()
    }

    /// Packs switched off by this run's profile (`packs.off`). Only packs recorded in `allowed_packs` for the
    /// profile's source may be returned here so disallowed packs can never be disabled at runtime.
    pub(super) fn disabled_packs(&self) -> Vec<String> {
        let Some(resolved) = self.profile.as_ref() else {
            return Vec::new();
        };
        resolved
            .profile
            .packs
            .off
            .iter()
            .filter(|pack| resolved.allowed_packs.iter().any(|allowed| allowed == *pack))
            .cloned()
            .collect()
    }

    /// Whether `pack_name` is enabled for this run, enforcing pack-origin rules for the profile's source.
    pub(super) fn pack_enabled(&self, pack_name: &str) -> bool {
        profile_pack_enabled(self.profile.as_ref(), pack_name)
    }

    /// The resolved profile definition, when one applied.
    pub(super) fn profile_def(&self) -> Option<&Profile> {
        self.profile.as_ref().map(|resolved| &resolved.profile)
    }
}

/// Why [`FileRuns::diff`] gave no diff.
#[derive(Debug, PartialEq, Eq)]
pub enum RunDiffError {
    /// No such prompt run, or the run's branch or the file is gone.
    NotFound(String),
    /// Git failed.
    Failed(String),
}

fn check_profile_pack_origins(
    name: &str,
    source: &ProfileSource,
    profile: &Profile,
    ctx: &ProfileContext,
) -> Result<Vec<String>, String> {
    match source {
        ProfileSource::User => {
            let refusals = user_profile_refusals(profile);
            if !refusals.is_empty() {
                return Err(refusals
                    .into_iter()
                    .map(|refusal| format!("profile `{name}`: {refusal}"))
                    .collect::<Vec<_>>()
                    .join("; "));
            }
            let mut pack_errors = Vec::new();
            for (action, list) in [
                ("switch on", &profile.packs.on),
                ("switch off", &profile.packs.off),
            ] {
                for pack in list {
                    match ctx.pack_origins.get(pack) {
                        Some(crate::board_load::PackOrigin::User) => {}
                        Some(origin) => {
                            let kind = pack_origin_kind(*origin);
                            pack_errors.push(format!(
                                "profile `{name}` is a user profile and may not {action} `{pack}` (a {kind} pack): a user profile may switch only user packs"
                            ));
                        }
                        None if ctx.installed_user_packs.contains(pack) => {}
                        None => {
                            pack_errors.push(format!(
                                "profile `{name}` is a user profile and may not {action} `{pack}`: it is not an installed user pack"
                            ));
                        }
                    }
                }
            }
            if !pack_errors.is_empty() {
                return Err(pack_errors.join("; "));
            }
            let mut allowed: BTreeSet<String> = ctx
                .pack_origins
                .iter()
                .filter(|(_, origin)| **origin == crate::board_load::PackOrigin::User)
                .map(|(pack, _)| pack.clone())
                .collect();
            allowed.extend(ctx.installed_user_packs.iter().cloned());
            Ok(allowed.into_iter().collect())
        }
        ProfileSource::Repo => {
            let mut pack_errors = Vec::new();
            for (action, action_verb, list) in [
                ("switch on", "switches on", &profile.packs.on),
                ("switch off", "switches off", &profile.packs.off),
            ] {
                for pack in list {
                    match ctx.pack_origins.get(pack) {
                        Some(crate::board_load::PackOrigin::Repo) => {}
                        Some(origin) => {
                            let kind = pack_origin_kind(*origin);
                            pack_errors.push(format!(
                                "profile `{name}` is a repo profile and may not {action} `{pack}` (a {kind} pack): a repo profile may switch only repo packs"
                            ));
                        }
                        None => {
                            pack_errors.push(format!(
                                "profile `{name}` {action_verb} `{pack}`, which is not installed or loaded for this board"
                            ));
                        }
                    }
                }
            }
            if !pack_errors.is_empty() {
                return Err(pack_errors.join("; "));
            }
            Ok(ctx
                .pack_origins
                .iter()
                .filter(|(_, origin)| **origin == crate::board_load::PackOrigin::Repo)
                .map(|(pack, _)| pack.clone())
                .collect())
        }
        ProfileSource::Pack(owner) => {
            let mut pack_errors = Vec::new();
            for (action, list) in [
                ("switch on", &profile.packs.on),
                ("switch off", &profile.packs.off),
            ] {
                for pack in list {
                    pack_errors.push(format!(
                        "profile `{name}` is a pack profile of `{owner}` and may not {action} `{pack}`: a pack's profile covers only its own settings and workflows"
                    ));
                }
            }
            if !pack_errors.is_empty() {
                return Err(pack_errors.join("; "));
            }
            Ok(Vec::new())
        }
    }
}

fn pack_origin_kind(origin: crate::board_load::PackOrigin) -> &'static str {
    match origin {
        crate::board_load::PackOrigin::Builtin => "built-in",
        crate::board_load::PackOrigin::Repo => "repo",
        crate::board_load::PackOrigin::Git => "git",
        crate::board_load::PackOrigin::Linked => "linked",
        crate::board_load::PackOrigin::User => "user",
    }
}

fn task_problem(key: &str, message: impl Into<String>) -> LaunchProblem {
    LaunchProblem {
        task: Some(key.to_string()),
        message: message.into(),
    }
}

impl FileRuns {
    /// `run.start` for a prompt: checks everything that needs no side effect and returns every problem together, then
    /// starts the run like a file run, with the task claimed once the run is recorded. `board_root` is the folder of
    /// the board's checkout.
    pub fn start_quick(
        self: &Arc<Self>,
        phases: &crate::phases::Phases,
        params: &RunStartParams,
        board_root: &str,
        from_desk: bool,
    ) -> Result<String, Vec<LaunchProblem>> {
        let mut problems = Vec::new();
        let checked = self.check_quick(params, board_root, &mut problems);
        let Some(mut begin) = checked.filter(|_| problems.is_empty()) else {
            return Err(problems);
        };
        let quick = begin.quick.as_mut().expect("a prompt run has its record");
        quick.from_desk = from_desk;
        let quick = quick.clone();
        let claimed = RefCell::new(None);
        let result = self.begin(phases, begin, &|run| {
            self.claim(phases, run, &quick)?;
            *claimed.borrow_mut() = Some(run.to_string());
            Ok(())
        });
        if result.is_err()
            && let Some(run) = claimed.into_inner()
            && let Err(message) = self.move_task(phases, &quick, Category::Ready, &run)
        {
            self.log(&format!(
                "run {run}: {} was not put back to ready: {message}",
                quick.task
            ));
        }
        result
    }

    /// `run.preview` (Stage 9a): resolves the profile, workflow, phases, implementations, checkout branch, guard mode,
    /// resolved settings with layers, and task readiness without side effects.
    pub fn preview_run(
        &self,
        params: &RunPreviewParams,
        board_root: &str,
    ) -> Result<RunPreviewResult, String> {
        let first_task = if params.tasks.len() == 1 {
            self.task_now(&params.board, &params.tasks[0]).ok()
        } else {
            None
        };
        let (resolved_profile, profile_ctx, extra_packs) =
            self.resolve_run_profile(params, board_root, first_task.as_ref())?;
        let (workflow, workflow_layer) = pick_workflow(
            params.workflow.as_deref(),
            resolved_profile.as_ref(),
            &profile_ctx,
        );
        let table = self.read_workflow(&params.board, board_root, workflow, &extra_packs)?;
        let workflow_pack = workflow.split_once('/').map(|(p, _)| p);
        let packs_map = self.loaded_packs_map(&params.board, board_root, &extra_packs);
        if params.tasks.len() > 1
            && let Some(tag) = workflow_task_ref(&table, workflow_pack, &packs_map)
        {
            return Err(format!(
                "workflow `{workflow}` uses `{tag}`, which is only defined for a single task (got {} tasks)",
                params.tasks.len()
            ));
        }
        let (phases, warnings, phase_starts) =
            preview_phases_with_starts(&table, workflow_pack, &packs_map);
        let mut launch_given = resolved_profile
            .as_ref()
            .map(|p| p.profile.launch.clone())
            .unwrap_or_default();
        launch_given.extend(params.launch.clone());
        let (launch, _) = self
            .pack_prompts(
                &params.board,
                board_root,
                workflow,
                &table,
                &launch_given,
                &extra_packs,
            )
            .map_err(|problems| problems.join("; "))?;
        let mut checkout_problems = Vec::new();
        let line = match self.checkout_base(board_root, &mut checkout_problems) {
            Some((_, branch, _)) => branch,
            None => {
                let msg = checkout_problems
                    .into_iter()
                    .map(|p| p.message)
                    .collect::<Vec<_>>()
                    .join("; ");
                return Err(msg);
            }
        };
        let mut implementations = BTreeMap::new();
        implementations.insert(
            "workspace".to_string(),
            qualify_impl(table.workspace.as_deref(), workflow_pack)
                .unwrap_or_else(|| "builtin".to_string()),
        );
        if let Some(integrate) = qualify_impl(table.integrate.as_deref(), workflow_pack) {
            implementations.insert("integrate".to_string(), integrate);
        }

        let mut tasks = Vec::with_capacity(params.tasks.len());
        let mut task_schemas = Vec::new();
        for key in &params.tasks {
            match self.task_now(&params.board, key) {
                Ok(task) => {
                    let source = scratch::split_id(key).0.unwrap_or(scratch::SOURCE);
                    let declared = self.declared_of(&params.board, key).ok();
                    if let Some(declared) = declared.as_ref() {
                        task_schemas.push((task.kind.clone(), declared.clone()));
                    }
                    let mut reasons = Vec::new();
                    if let Some(existing) = self.live_run_for(&params.board, key) {
                        reasons.push(format!("{key} already has a live run ({existing})"));
                    }
                    reasons.extend(start_refusals_for_task(&phase_starts, source, &task));
                    reasons.extend(check_task_accepts(
                        workflow,
                        &table,
                        source,
                        &task,
                        declared.as_ref(),
                    ));
                    if task.state.category != Category::Ready {
                        reasons.push(format!(
                            "status is `{}`; only a ready task can be started",
                            task.state.status
                        ));
                    }
                    let accepted = reasons.is_empty();
                    let lacks = (!accepted).then(|| reasons.join("; "));
                    tasks.push(PreviewTask {
                        key: key.clone(),
                        status: task.state.status,
                        accepted,
                        lacks,
                    });
                }
                Err(problem) => tasks.push(PreviewTask {
                    key: key.clone(),
                    status: "missing".to_string(),
                    accepted: false,
                    lacks: Some(problem.message),
                }),
            }
        }

        let mut settings = Vec::new();
        if let Ok(guard) = guard_mode::resolve(
            self.config.home.as_deref().map(Path::new),
            Some(&params.board),
            params.guard_mode,
            false,
        ) {
            let layer = match guard.source {
                collide_core::guard_mode::GuardSource::Launch => SettingLayer::Profile,
                collide_core::guard_mode::GuardSource::Board => SettingLayer::Repo,
                collide_core::guard_mode::GuardSource::Default => SettingLayer::User,
                collide_core::guard_mode::GuardSource::UntrustedAuthor => SettingLayer::Default,
            };
            settings.push(PreviewSetting {
                key: "guard_mode".to_string(),
                value: json!(guard.mode),
                layer,
            });
        }
        let reviewer_config = resolved_profile
            .as_ref()
            .and_then(|p| p.profile.roles.get("collide/reviewer"))
            .and_then(|opts| opts.config);
        settings.push(match reviewer_config {
            Some(config) => PreviewSetting {
                key: "review_config_mode".to_string(),
                value: json!(config),
                layer: SettingLayer::Profile,
            },
            None => PreviewSetting {
                key: "review_config_mode".to_string(),
                value: json!("lean"),
                layer: SettingLayer::Default,
            },
        });
        settings.push(PreviewSetting {
            key: "workflow".to_string(),
            value: json!(workflow),
            layer: workflow_layer,
        });
        append_layer_settings(
            &mut settings,
            &profile_ctx,
            resolved_profile.as_ref(),
            &launch,
            &params.launch,
        );

        let profile = resolved_profile.as_ref().map(|resolved| PreviewProfile {
            name: resolved.name.clone(),
            reason: resolved.reason,
        });

        let (user_hooks, model_endpoint_host, has_claude_phase, used_packs) =
            self.preview_hooks_and_endpoint(
                &table,
                &phases,
                workflow_pack,
                &packs_map,
                resolved_profile.as_ref(),
                &implementations,
                &task_schemas,
            );
        let mut dev_packs = profile_ctx.dev_packs.clone();
        for pinned in &extra_packs {
            if pinned.dev {
                dev_packs.insert(pinned.name.clone());
            }
        }
        let mut badges = Vec::new();
        if used_packs.iter().any(|pack| dev_packs.contains(pack)) {
            badges.push(PreviewBadge::DevPack);
        }
        if phases.iter().any(|preview_phase| {
            matches!(
                table.phases.get(&preview_phase.name),
                Some(Phase::Script(script)) if script.agent_work
            )
        }) {
            badges.push(PreviewBadge::AgentWork);
        }
        let claude_versions = has_claude_phase
            .then(|| {
                self.config
                    .claude
                    .status()
                    .agents
                    .into_iter()
                    .find(|agent| agent.agent == "claude")
            })
            .flatten();

        Ok(RunPreviewResult {
            line,
            workflow: workflow.to_string(),
            phases,
            implementations,
            budget_usd: params.budget_usd,
            launch,
            tasks,
            profile,
            settings,
            user_hooks,
            model_endpoint_host,
            badges,
            expected_duration_secs: None,
            external: table.external,
            warnings,
            claude_versions,
        })
    }

    /// Collects flagged user hooks per runnable Claude phase, the redirected model endpoint host (if any),
    /// whether any runnable phase uses `claude`, and the pack names referenced by the workflow.
    #[allow(clippy::too_many_arguments)]
    fn preview_hooks_and_endpoint(
        &self,
        workflow: &Workflow,
        phases: &[PreviewPhase],
        workflow_pack: Option<&str>,
        packs: &BTreeMap<String, PackManifest>,
        resolved_profile: Option<&ResolvedProfile>,
        implementations: &BTreeMap<String, String>,
        task_schemas: &[(Option<String>, InitializeResult)],
    ) -> (Vec<PreviewHook>, Option<String>, bool, BTreeSet<String>) {
        let profile = resolved_profile.map(|p| &p.profile);
        let default_pack = workflow_pack.unwrap_or("collide");
        let enabled_packs: BTreeMap<String, PackManifest> = packs
            .iter()
            .filter(|(name, _)| profile_pack_enabled(resolved_profile, name))
            .map(|(name, manifest)| (name.clone(), manifest.clone()))
            .collect();
        let mut user_hooks = Vec::new();
        let mut seen_hooks = BTreeSet::new();
        let mut model_endpoint_host: Option<String> = None;
        let mut has_claude_phase = false;
        let mut used_packs = BTreeSet::new();
        if let Some(pack) = workflow_pack {
            used_packs.insert(pack.to_string());
        }
        for spec in implementations.values() {
            if let Some((pack, _)) = spec.split_once('/') {
                used_packs.insert(pack.to_string());
            }
        }
        for op in workflow.on_start.iter().chain(&workflow.on_end) {
            let mut categories = Vec::new();
            for (kind, declared) in task_schemas {
                if let Some(target) = op_target_status(op, kind.as_deref(), declared)
                    && !categories.contains(&target.category)
                {
                    categories.push(target.category);
                }
            }
            if task_schemas.is_empty()
                && let Some(category) = op
                    .args
                    .get("category")
                    .and_then(|val| Category::deserialize(val).ok())
            {
                categories.push(category);
            }
            for category in categories {
                for (pack_name, _, _, _) in matching_before_status_bindings(&enabled_packs, category)
                {
                    used_packs.insert(pack_name.to_string());
                }
            }
        }
        let mut loaded_user_config: Option<
            Option<crate::adapters::claude::user_config::UserConfig>,
        > = None;
        for preview_phase in phases {
            for gate in super::holds::gates_of(Some(workflow), &preview_phase.name) {
                let (pack, _) = gate.split_once('/').unwrap_or((default_pack, gate.as_str()));
                if profile_pack_enabled(resolved_profile, pack) {
                    used_packs.insert(pack.to_string());
                }
            }
            for point in [Point::PhaseBeforeStart, Point::PhaseAfterEnd] {
                for (pack_name, _, _, _) in
                    matching_point_bindings(&enabled_packs, point, Some(&preview_phase.name))
                {
                    used_packs.insert(pack_name.to_string());
                }
            }
            let Some(Phase::Agent(agent_phase)) = workflow.phases.get(&preview_phase.name) else {
                continue;
            };
            let Some((qualified_role, base_role)) =
                lookup_role(&agent_phase.role, workflow_pack, packs)
            else {
                if let Some((pack, _)) = agent_phase.role.split_once('/') {
                    used_packs.insert(pack.to_string());
                }
                continue;
            };
            if let Some((pack, _)) = qualified_role.split_once('/') {
                used_packs.insert(pack.to_string());
            }
            let mut role = base_role.clone();
            if let Some(options) = profile.and_then(|p| p.roles.get(&qualified_role)) {
                apply_role_options(&mut role, options);
            }
            if role.agent != "claude" {
                continue;
            }
            has_claude_phase = true;
            if matches!(role.config, Some(RoleConfig::None | RoleConfig::Lean)) {
                continue;
            }
            let loaded = loaded_user_config.get_or_insert_with(|| {
                match read_user_config(self.config.home.as_deref(), role.config) {
                    Ok(config) => Some(config),
                    Err(error) => {
                        self.log(&format!(
                            "run.preview: the user config was not read: {error}"
                        ));
                        None
                    }
                }
            });
            let Some(user) = loaded.as_ref() else {
                continue;
            };
            if model_endpoint_host.is_none()
                && let Some(host) = user.endpoint.as_ref().and_then(|e| e.host.clone())
            {
                model_endpoint_host = Some(host);
            }
            for hook in &user.hooks {
                let Some(flag) = hook.flag else {
                    continue;
                };
                if seen_hooks.insert((preview_phase.name.clone(), hook.name.clone())) {
                    user_hooks.push(PreviewHook {
                        phase: preview_phase.name.clone(),
                        name: hook.name.clone(),
                        flags: vec![flag.can_change().to_string()],
                    });
                }
            }
        }
        let user_endpoint_set = loaded_user_config
            .as_ref()
            .and_then(Option::as_ref)
            .is_some_and(|u| u.endpoint.is_some());
        if has_claude_phase
            && model_endpoint_host.is_none()
            && !user_endpoint_set
            && let Some(base) = (self.config.base_env)(self.config.capture_wait)
        {
            let env = base.for_child(&env_strip(), &BTreeMap::new());
            model_endpoint_host = endpoint_in_environment(&env).and_then(|e| e.host);
        }
        (user_hooks, model_endpoint_host, has_claude_phase, used_packs)
    }

    fn resolve_run_profile(
        &self,
        params: &RunStartParams,
        board_root: &str,
        task: Option<&Task>,
    ) -> Result<(Option<ResolvedProfile>, ProfileContext, Vec<PinnedPack>), String> {
        let mut ctx = match self.task_ops.get() {
            Some(ops) => ops.profile_context(&params.board, board_root, params.view.as_deref())?,
            None => ProfileContext::default(),
        };
        let picked = pick_profile(
            params.profile.as_deref(),
            ctx.view_profile.as_deref(),
            &ctx.board_profiles.rules,
            ctx.board_profiles.default.as_deref(),
            task,
        )?;
        let Some((name, reason)) = picked else {
            return Ok((None, ctx, Vec::new()));
        };
        let found = find_profile(
            &name,
            &ctx.repo_profiles,
            &ctx.user_profiles,
            &ctx.pack_profiles,
        )
        .map_err(|error| error.to_string())?;
        if let Err(errors) = check_profile(found.profile) {
            return Err(errors
                .into_iter()
                .map(|error| error.to_string())
                .collect::<Vec<_>>()
                .join("; "));
        }
        let allowed_packs = check_profile_pack_origins(&name, &found.source, found.profile, &ctx)?;
        let mut extra_packs = Vec::new();
        if found.source == ProfileSource::User {
            let missing_on: Vec<String> = found
                .profile
                .packs
                .on
                .iter()
                .filter(|pack| !ctx.pack_origins.contains_key(*pack))
                .cloned()
                .collect();
            if !missing_on.is_empty() {
                let ops = self.task_ops.get().ok_or_else(|| {
                    format!(
                        "profile `{name}` switches on user pack(s) {}, but no board source bridge is installed",
                        missing_on.join(", ")
                    )
                })?;
                extra_packs = ops.load_user_packs(&params.board, board_root, &missing_on)?;
                for pinned in &extra_packs {
                    if !ctx.pack_settings.iter().any(|(n, _)| n == &pinned.name) {
                        ctx.pack_settings
                            .push((pinned.name.clone(), pinned.manifest.config.clone()));
                    }
                }
            }
        }
        let packs: Vec<PackSettings<'_>> = ctx
            .pack_settings
            .iter()
            .map(|(pack, config)| PackSettings {
                pack: pack.as_str(),
                config,
            })
            .collect();
        let profile_use = ProfileUse {
            name: name.as_str(),
            source: &found.source,
            profile: found.profile,
        };
        let layered = settings_layers(&LayerInputs {
            packs: &packs,
            user: &ctx.user_config,
            user_board: &ctx.user_board_config,
            repo: &ctx.repo_config,
            profile: Some(profile_use),
        });
        let profile_problems: Vec<String> = layered
            .problems
            .into_iter()
            .filter(|problem| problem.layer == SettingLayer::Profile)
            .map(|problem| problem.message)
            .collect();
        if !profile_problems.is_empty() {
            return Err(profile_problems.join("; "));
        }
        Ok((
            Some(ResolvedProfile {
                name,
                reason,
                source: found.source,
                profile: found.profile.clone(),
                allowed_packs,
            }),
            ctx,
            extra_packs,
        ))
    }

    fn read_workflow(
        &self,
        board: &str,
        root: &str,
        name: &str,
        extra_packs: &[PinnedPack],
    ) -> Result<Workflow, String> {
        if let Some((pack_name, workflow_name)) = name.rsplit_once('/')
            && let Some(pinned) = extra_packs.iter().find(|p| p.name == pack_name)
        {
            return pinned
                .manifest
                .workflows
                .get(workflow_name)
                .cloned()
                .ok_or_else(|| format!("pack `{pack_name}` has no workflow `{workflow_name}`"));
        }
        self.task_ops
            .get()
            .ok_or_else(|| "the daemon has no board to read workflows from yet".to_string())?
            .read_workflow(board, root, name)
    }

    /// What the workflow's pack gives a launch: the launch values, and the start phase's prompt template. `Err` is
    /// each reason the launch is refused. A workflow whose pack cannot be read is refused.
    #[allow(clippy::type_complexity)]
    fn pack_prompts(
        &self,
        board: &str,
        root: &str,
        workflow: &str,
        table: &Workflow,
        given: &BTreeMap<String, serde_json::Value>,
        extra_packs: &[PinnedPack],
    ) -> Result<(BTreeMap<String, serde_json::Value>, Option<String>), Vec<String>> {
        let pack_name = workflow.split_once('/').map_or("collide", |(pack, _)| pack);
        let (manifest, pack_dir) = self
            .read_pack_files_with_extra(board, root, pack_name, extra_packs)
            .map_err(|message| vec![message])?;
        let launch = resolve_launch(&manifest.launch, given)
            .map_err(|errors| errors.iter().map(ToString::to_string).collect::<Vec<_>>())?;
        let start = table.start_phase().and_then(|name| table.phases.get(name));
        let template = match start {
            Some(Phase::Agent(agent)) => match &agent.prompt {
                Prompt::Name(name) => read_template(&manifest, &pack_dir, name),
                Prompt::Artifact(artifact) => Err(format!(
                    "the start phase's prompt is the artifact `{}`, and no phase has run to make it",
                    artifact.artifact
                )),
            },
            _ => Ok(None),
        }
        .map_err(|message| vec![message])?;
        Ok((launch, template))
    }

    /// The tasks `task` links to, as their source gives them. One that cannot be read is listed saying so.
    pub(super) fn linked_items(&self, board: &str, key: &str, task: &Task) -> Vec<LinkedItem> {
        let (source, _) = scratch::split_id(key);
        let Some(ops) = self.task_ops.get() else {
            return Vec::new();
        };
        task.links
            .iter()
            .map(|link| {
                let to = match source {
                    Some(source) if !link.to.contains(':') => format!("{source}:{}", link.to),
                    _ => link.to.clone(),
                };
                let (title, body) = match ops.read_task(board, &to) {
                    Ok(task) => (task.title, task.body.unwrap_or_default()),
                    Err(problem) => (String::new(), format!("(not read: {})", problem.message)),
                };
                LinkedItem {
                    link_type: link.link_type.clone(),
                    key: to,
                    title,
                    body,
                }
            })
            .collect()
    }

    pub(super) fn read_pack_files(
        &self,
        board: &str,
        root: &str,
        pack_name: &str,
    ) -> Result<(collide_core::pack::PackManifest, std::path::PathBuf), String> {
        self.task_ops
            .get()
            .ok_or_else(|| "the daemon has no board to read pack files from yet".to_string())?
            .pack_files(board, root, pack_name)
    }

    pub(super) fn read_pack_files_with_extra(
        &self,
        board: &str,
        root: &str,
        pack_name: &str,
        extra_packs: &[PinnedPack],
    ) -> Result<(collide_core::pack::PackManifest, std::path::PathBuf), String> {
        if let Some(pinned) = extra_packs.iter().find(|p| p.name == pack_name) {
            return Ok((pinned.manifest.clone(), pinned.dir.clone()));
        }
        self.read_pack_files(board, root, pack_name)
    }

    fn check_quick(
        &self,
        params: &RunStartParams,
        board_root: &str,
        problems: &mut Vec<LaunchProblem>,
    ) -> Option<Begin> {
        if params.line.is_some() {
            problems.push(problem("choosing a line is not built yet"));
        }
        let key = match params.tasks.as_slice() {
            [key] => Some(key.clone()),
            [] => {
                problems.push(problem("name the task to run"));
                None
            }
            many => Some(many[0].clone()),
        };
        let first_task_raw = if params.tasks.len() == 1 {
            key.as_deref()
                .and_then(|key| self.task_now(&params.board, key).ok())
        } else {
            None
        };
        let (resolved_profile, profile_ctx, extra_packs) =
            match self.resolve_run_profile(params, board_root, first_task_raw.as_ref()) {
                Ok(resolved) => resolved,
                Err(message) => {
                    problems.push(problem(message));
                    (None, ProfileContext::default(), Vec::new())
                }
            };
        let (workflow, _) = pick_workflow(
            params.workflow.as_deref(),
            resolved_profile.as_ref(),
            &profile_ctx,
        );
        let table = match self.read_workflow(&params.board, board_root, workflow, &extra_packs) {
            Ok(table) => {
                problems.extend(not_startable(workflow, &table).map(problem));
                Some(table)
            }
            Err(message) => {
                problems.push(problem(message));
                None
            }
        };
        let workflow_pack = workflow.split_once('/').map(|(p, _)| p);
        let packs_map = table
            .as_ref()
            .map(|_| self.loaded_packs_map(&params.board, board_root, &extra_packs));
        let phase_starts = match (table.as_ref(), packs_map.as_ref()) {
            (Some(t), Some(packs)) => preview_phases_with_starts(t, workflow_pack, packs).2,
            _ => Vec::new(),
        };
        let single_key = match params.tasks.as_slice() {
            [key] => Some(key.clone()),
            [] => None,
            many => {
                if let (Some(t), Some(packs)) = (&table, &packs_map)
                    && let Some(tag) = workflow_task_ref(t, workflow_pack, packs)
                {
                    problems.push(problem(format!(
                        "workflow `{workflow}` uses `{tag}`, which is only defined for a single task (got {} tasks)",
                        many.len()
                    )));
                }
                problems.push(problem(format!(
                    "{workflow} runs one task at a time; name one task"
                )));
                None
            }
        };
        let task = single_key.as_deref().and_then(|key| {
            let found = self
                .ready_task(&params.board, key)
                .map_err(|found| problems.push(found))
                .ok();
            if let Some(existing) = self.live_run_for(&params.board, key) {
                problems.push(task_problem(
                    key,
                    format!("{key} already has a live run ({existing})"),
                ));
            }
            let found = found?;
            if let Some(t) = &table {
                let source = scratch::split_id(key).0.unwrap_or(scratch::SOURCE);
                for msg in start_refusals_for_task(&phase_starts, source, &found) {
                    problems.push(task_problem(key, msg));
                }
                let declared = self.declared_of(&params.board, key).ok();
                for msg in check_task_accepts(workflow, t, source, &found, declared.as_ref()) {
                    problems.push(task_problem(key, msg));
                }
            }
            Some(found)
        });
        let base = self.checkout_base(board_root, problems);
        let profile_def = resolved_profile.as_ref().map(|p| &p.profile);
        let model = self.check_agent_with_profile(None, params.budget_usd, profile_def, problems);
        let guard = match guard_mode::resolve(
            self.config.home.as_deref().map(Path::new),
            Some(&params.board),
            params.guard_mode,
            false,
        ) {
            Ok(guard) => Some(guard),
            Err(message) => {
                problems.push(problem(message));
                None
            }
        };
        // The approval names what the person was shown. A workflow that changed since then is shown again.
        if !params.approved_external.is_empty()
            && table
                .as_ref()
                .is_some_and(|t| t.external != params.approved_external)
        {
            problems.push(problem(format!(
                "{workflow} does not ask for the external actions that were approved; review the launch again"
            )));
        }
        let mut launch_given = resolved_profile
            .as_ref()
            .map(|p| p.profile.launch.clone())
            .unwrap_or_default();
        launch_given.extend(params.launch.clone());
        let prompts = table.as_ref().and_then(|table| {
            self.pack_prompts(
                &params.board,
                board_root,
                workflow,
                table,
                &launch_given,
                &extra_packs,
            )
            .map_err(|found| problems.extend(found.into_iter().map(problem)))
            .ok()
        });
        let (task, (root, base_branch, base_commit)) = (task?, base?);
        let task_key = single_key?;
        let workflow = workflow.to_string();
        let (launch, mut start_template) = prompts?;
        // A typed prompt run as `collide/quick` is the whole first turn, as the person wrote it.
        if workflow == QUICK.workflow && scratch::split_id(&task_key).0 == Some(scratch::SOURCE) {
            start_template = None;
        }
        let mut task_text = format_task_prompt(&task_key, &task, &workflow);
        if let Some(section) = linked_section(&self.linked_items(&params.board, &task_key, &task)) {
            task_text.push_str("\n\n");
            task_text.push_str(&section);
        }
        Some(Begin {
            repo: root,
            task_file: None,
            alias: None,
            budget_usd: params.budget_usd,
            task_text,
            start_template,
            model,
            quick: Some(QuickRun {
                launch,
                profile: resolved_profile,
                extra_packs,
                board: params.board.clone(),
                task: task_key,
                workflow,
                table,
                base_branch,
                base_commit,
                follows: None,
                followed_by: None,
                from_desk: false,
            }),
            follows: None,
            config: None,
            guard,
            mode: params.mode,
            presence: params.presence,
        })
    }

    /// The checkout's top level, the branch it is on and the commit it is at. A detached `HEAD` and a repository with
    /// no commit are problems.
    fn checkout_base(
        &self,
        board_root: &str,
        problems: &mut Vec<LaunchProblem>,
    ) -> Option<(String, String, String)> {
        let checkout = match boards::checkout_of(Path::new(board_root), &self.config.git_env) {
            Ok(checkout) => checkout,
            Err(message) => {
                problems.push(problem(message));
                return None;
            }
        };
        let root = checkout.root.display().to_string();
        if checkout.branch == "HEAD" {
            problems.push(problem(format!(
                "The checkout at {root} is not on a branch (its HEAD is detached). Check out a branch and start the \
                 run again: the run's changes are merged back into the branch it started from."
            )));
            return None;
        }
        let git = Git::with_env(self.config.git_env.clone());
        match git.text(&checkout.root, &["rev-parse", "--verify", "HEAD^{commit}"]) {
            Ok(commit) => Some((root, checkout.branch, commit)),
            Err(_) => {
                problems.push(problem(format!(
                    "The checkout at {root} has no commits yet, so a run has nothing to start from. Make a first \
                     commit and start the run again."
                )));
                None
            }
        }
    }

    /// The scratch task `key` of `board`, when it is there and `ready`.
    fn ready_task(&self, board: &str, key: &str) -> Result<Task, LaunchProblem> {
        let task = self.task_now(board, key)?;
        if task.state.category != Category::Ready {
            return Err(task_problem(
                key,
                format!(
                    "{key} is {}, and only a ready task can be started",
                    task.state.status
                ),
            ));
        }
        Ok(task)
    }

    /// The task `key` of `board` as it is now, whatever its state. Reads scratch tasks directly and delegates
    /// non-scratch tasks (`plan:`, `github:`, etc.) to the daemon's board-source bridge.
    pub(super) fn task_now(&self, board: &str, key: &str) -> Result<Task, LaunchProblem> {
        let (source, id) = scratch::split_id(key);
        if source == Some(scratch::SOURCE) {
            let found = ScratchSource::new(self.config.store.clone(), board)
                .get(&GetParams {
                    id: id.to_string(),
                    checkout: None,
                })
                .map_err(|error| task_problem(key, format!("reading {key}: {error}")))?;
            return found
                .task
                .ok_or_else(|| task_problem(key, format!("the board has no task {key}")));
        }
        if let Some(ops) = self.task_ops.get() {
            return ops.read_task(board, key);
        }
        Err(task_problem(
            key,
            format!("{key} is not a scratch task, and no board source bridge is installed"),
        ))
    }

    /// Returns the live run currently claiming `(board, key)`, if any.
    pub(super) fn live_run_for(&self, board: &str, key: &str) -> Option<String> {
        locked(&self.claims)
            .get(&(board.to_string(), key.to_string()))
            .cloned()
    }

    /// Releases `(board, key)` from `claims` if it is still held by `run`.
    pub(super) fn release_claim(&self, board: &str, key: &str, run: &str) {
        let mut claims = locked(&self.claims);
        let claim_key = (board.to_string(), key.to_string());
        if claims.get(&claim_key).is_some_and(|held| held == run) {
            claims.remove(&claim_key);
        }
    }

    fn declared_of(&self, board: &str, key: &str) -> Result<InitializeResult, String> {
        if scratch::split_id(key).0 == Some(scratch::SOURCE) {
            return ScratchSource::new(self.config.store.clone(), board)
                .initialize(&collide_core::provider::InitializeParams {
                    config: BTreeMap::new(),
                    root: String::new(),
                    board: None,
                })
                .map_err(|e| e.to_string());
        }
        self.task_ops
            .get()
            .ok_or_else(|| "the daemon has no board source bridge installed".to_string())?
            .task_declared(board, key)
    }

    fn loaded_packs_map(
        &self,
        board: &str,
        root: &str,
        extra_packs: &[PinnedPack],
    ) -> BTreeMap<String, collide_core::pack::PackManifest> {
        let mut map: BTreeMap<String, collide_core::pack::PackManifest> = self
            .task_ops
            .get()
            .and_then(|ops| ops.loaded_packs(board, root).ok())
            .map(|packs| packs.into_iter().map(|(name, m, _)| (name, m)).collect())
            .unwrap_or_default();
        for pinned in extra_packs {
            map.entry(pinned.name.clone())
                .or_insert_with(|| pinned.manifest.clone());
        }
        map
    }

    /// Once the run is recorded: links it to its board and task, claims it atomically under [`FileRuns::claims`], and
    /// runs the workflow's `on_start` ops. Releasing the claims lock before calling the provider or point hooks avoids
    /// blocking unrelated launches while still guaranteeing two concurrent starts on the same task never both succeed.
    pub(super) fn claim(
        &self,
        phases: &crate::phases::Phases,
        run: &str,
        quick: &QuickRun,
    ) -> Result<(), Vec<LaunchProblem>> {
        let claim_key = (quick.board.clone(), quick.task.clone());
        let task = {
            let mut claims = locked(&self.claims);
            if let Some(existing) = claims.get(&claim_key)
                && existing != run
            {
                return Err(vec![task_problem(
                    &quick.task,
                    format!("{} already has a live run ({existing})", quick.task),
                )]);
            }
            let task = if quick.follows.is_some() {
                self.task_now(&quick.board, &quick.task)
            } else {
                self.ready_task(&quick.board, &quick.task)
            }
            .map_err(|found| vec![found])?;
            claims.insert(claim_key.clone(), run.to_string());
            task
        };
        let launch = RunLaunch {
            board: Some(quick.board.clone()),
            tasks: vec![RunTaskRef {
                key: quick.task.clone(),
                status: task.state.status,
                title: None,
            }],
            line: quick.base_branch.clone(),
            workflow: quick.workflow.clone(),
        };
        match self.config.store.set_run_launch(run, &launch) {
            Ok(true) => {}
            Ok(false) => {
                self.release_claim(&quick.board, &quick.task, run);
                return Err(vec![problem("the run was not recorded")]);
            }
            Err(error) => {
                self.release_claim(&quick.board, &quick.task, run);
                return Err(vec![problem(format!("linking the run: {error}"))]);
            }
        }
        let started = match quick.table.as_ref() {
            Some(table) => self.run_lifecycle_ops(phases, quick, &table.on_start, None, run, false),
            None => self.move_task(phases, quick, QUICK.on_start, run),
        };
        started.map_err(|message| {
            self.release_claim(&quick.board, &quick.task, run);
            vec![task_problem(&quick.task, message)]
        })
    }

    /// Runs `on_start` or `on_end` ops of a workflow, evaluating each op's `when:` CEL clause (with `outcome` bound
    /// to the outcome string or `null` when absent) and applying each matching op through the task's source.
    pub(super) fn run_lifecycle_ops(
        &self,
        phases: &crate::phases::Phases,
        quick: &QuickRun,
        ops: &[WorkflowOp],
        outcome: Option<&str>,
        run: &str,
        enqueue_if_busy: bool,
    ) -> Result<(), String> {
        let vars = lifecycle_when_vars(&quick.launch, outcome);
        for op in ops {
            if let Some(when_expr) = &op.when
                && !eval_workflow_when(when_expr, &vars).map_err(|e| e.to_string())?
            {
                continue;
            }
            if let Some(ops_bridge) = self.task_ops.get() {
                let disabled = quick.disabled_packs();
                ops_bridge.apply_workflow_op(
                    phases,
                    &quick.board,
                    &quick.task,
                    &quick.workflow,
                    op,
                    run,
                    &quick.base_branch,
                    &quick.launch,
                    enqueue_if_busy,
                    &disabled,
                    &quick.extra_packs,
                )?;
            } else {
                let (source, id) = scratch::split_id(&quick.task);
                if source != Some(scratch::SOURCE) {
                    return Err(format!(
                        "{} is not a scratch task, and no board source bridge is installed",
                        quick.task
                    ));
                }
                self.apply_scratch_op(phases, &quick.board, id, op, run)?;
            }
        }
        Ok(())
    }

    fn apply_scratch_op(
        &self,
        phases: &crate::phases::Phases,
        board: &str,
        id: &str,
        op: &WorkflowOp,
        run: &str,
    ) -> Result<(), String> {
        let applied = ScratchSource::new(self.config.store.clone(), board)
            .apply(&ApplyParams {
                actor: None,
                op: op.op.clone(),
                id: Some(id.to_string()),
                args: op.args.clone(),
                version: None,
                checkout: None,
            })
            .map_err(|error| error.to_string())?;
        match applied {
            ApplyResult::Ok { items, .. } => {
                for effect in &items {
                    let written = phases.append_event(
                        Actor {
                            kind: ActorKind::Workflow,
                            run: Some(run.to_string()),
                            phase: None,
                        },
                        changed_event(scratch::SOURCE, effect, ChangeCause::Store, None),
                    );
                    if let Err(error) = written {
                        self.log(&format!(
                            "run {run}: the change of scratch:{id} was written but its event was not: {error}"
                        ));
                    }
                }
                Ok(())
            }
            ApplyResult::Refused { message } => Err(message),
            ApplyResult::Conflict { .. } => Err(format!("scratch:{id} changed under the run")),
        }
    }

    /// Moves the task to the status its source declares for `category`, and records the change as the run's.
    pub(super) fn move_task(
        &self,
        phases: &crate::phases::Phases,
        quick: &QuickRun,
        category: Category,
        run: &str,
    ) -> Result<(), String> {
        let (source, id) = scratch::split_id(&quick.task);
        if source != Some(scratch::SOURCE) {
            if let Some(ops) = self.task_ops.get() {
                let line = &quick.base_branch;
                return ops.move_task(phases, &quick.board, &quick.task, category, run, line);
            }
            return Err(format!(
                "{} is not a scratch task, and no board source bridge is installed",
                quick.task
            ));
        }
        let applied = ScratchSource::new(self.config.store.clone(), &quick.board)
            .apply(&ApplyParams {
                actor: None,
                op: "setStatus".to_string(),
                id: Some(id.to_string()),
                args: BTreeMap::from([("category".to_string(), json!(category))]),
                version: None,
                checkout: None,
            })
            .map_err(|error| error.to_string())?;
        match applied {
            ApplyResult::Ok { items, .. } => {
                for effect in &items {
                    let written = phases.append_event(
                        Actor {
                            kind: ActorKind::Workflow,
                            run: Some(run.to_string()),
                            phase: None,
                        },
                        changed_event(scratch::SOURCE, effect, ChangeCause::Store, None),
                    );
                    if let Err(error) = written {
                        self.log(&format!(
                            "run {run}: the change of {} was written but its event was not: {error}",
                            quick.task
                        ));
                    }
                }
                Ok(())
            }
            ApplyResult::Refused { message } => Err(message),
            ApplyResult::Conflict { .. } => Err(format!("{} changed under the run", quick.task)),
        }
    }

    /// The end of a prompt run, before its final state is recorded: commits what the agent left, moves the task to
    /// review and puts the Review item in the Queue. Returns the state to record, which is `ended(done)` for a phase
    /// that ended and its leftovers were committed. Anything else is a run that is not a prompt run: `to` as it was.
    pub(super) fn finish_quick(
        &self,
        phases: &crate::phases::Phases,
        live: &mut Live,
        to: RunState,
    ) -> RunState {
        let Some(quick) = live.ctx.quick.clone() else {
            return to;
        };
        let run = live.ctx.run.clone();
        let phase = live.ctx.phase_id();
        let skip_commit = live.ctx.role().read_only || live.ctx.skip_leftover_commit;
        let committed = match (skip_commit, live.workspace.location()) {
            (true, _) | (_, None) => Ok(()),
            (false, Some(_)) => self.commit_leftovers(&live.workspace),
        };
        if let Err(message) = &committed {
            self.log(&format!("run {run}: {message}"));
        }
        // Before the Review item, so a client that finds the item finds the span.
        self.record_head(&run, &phase, &live.workspace, super::Head::End);
        self.record_config_edits(live, &quick);
        let (to, title) = match (to, committed) {
            (RunState::Ended { outcome }, Ok(())) => (
                RunState::Ended { outcome },
                READY_TITLE.to_string(),
            ),
            (RunState::Ended { .. }, Err(_)) => (
                RunState::Failed {},
                "Collide could not commit what the agent left; re-prompt the agent or discard its work"
                    .to_string(),
            ),
            (RunState::Stopped {}, _) => (RunState::Stopped {}, self.stopped_title(&run, &phase)),
            (other, _) => (other, failed_title(self.failure_of(&run, &phase))),
        };
        if matches!(to, RunState::Ended { .. })
            && !live.ctx.config_edits.is_empty()
            && live.ctx.config_ack_files != live.ctx.config_edits
        {
            self.push_config_ack(live, &quick, &live.ctx.config_edits);
        }
        let end_outcome = match &to {
            RunState::Ended { outcome } => Some(outcome.as_str()),
            _ => None,
        };
        let ended_ops = match quick.table.as_ref() {
            Some(table) => {
                self.run_lifecycle_ops(phases, &quick, &table.on_end, end_outcome, &run, true)
            }
            None => self.move_task(phases, &quick, QUICK.on_end, &run),
        };
        if let Err(message) = ended_ops {
            self.log(&format!(
                "run {run}: end ops for {} failed: {message}",
                quick.task
            ));
        }
        self.push_review(
            &run,
            &quick.task,
            matches!(to, RunState::Ended { .. }),
            &title,
        );
        to
    }

    /// The Review item's title for a run in `state`, as `finish_quick` words it when the run ends.
    pub(super) fn review_title(&self, run: &str, phase: &str, state: &RunState) -> String {
        match state {
            RunState::Ended { .. } => READY_TITLE.to_string(),
            RunState::Stopped {} => self.stopped_title(run, phase),
            _ => failed_title(self.failure_of(run, phase)),
        }
    }

    /// The title of a stopped run's Review item: its budget, when its phase stopped on that, else a plain stop.
    fn stopped_title(&self, run: &str, phase: &str) -> String {
        match self.failure_of(run, phase).as_deref() {
            Some("budget") => BUDGET_TITLE.to_string(),
            _ => STOPPED_TITLE.to_string(),
        }
    }

    /// The cause the run's phase failed with, as the store has it.
    fn failure_of(&self, run: &str, phase: &str) -> Option<String> {
        match self.config.store.phase_record(run, phase) {
            Ok(record) => record?.failure,
            Err(error) => {
                self.log(&format!(
                    "run {run}: its phase's record was not read: {error}"
                ));
                None
            }
        }
    }

    /// Puts the run's `Review` item in the Queue: accept, re-prompt and discard for a run that is done, and re-prompt
    /// and discard alone for one that is not, so no worktree is left with no way to remove it. The id is the run's, so
    /// pushing it again replaces the item.
    pub(super) fn push_review(&self, run: &str, task: &str, done: bool, title: &str) {
        let answers = if done {
            vec![
                AnswerKind::Accept,
                AnswerKind::Reprompt,
                AnswerKind::Discard,
            ]
        } else {
            vec![AnswerKind::Reprompt, AnswerKind::Discard]
        };
        self.config.queue.push(QueueItem {
            id: format!("{run}-review"),
            kind: QueueKind::Review,
            run: Some(run.to_string()),
            phase: None,
            task: Some(task.to_string()),
            since_ms: self.now_ms(),
            title: title.to_string(),
            permission: None,
            untrusted_input: false,
            host: None,
            cache: None,
            reset_ms: None,
            show: Vec::new(),
            tokens: Vec::new(),
            answers,
            source: None,
            detail: None,
            status: None,
        });
    }

    /// Commits what the worktree holds that is not committed, as one commit of Collide's own (the workspace does it:
    /// [`crate::workspace::BuiltinWorkspace::commit_leftovers`]). Nothing is made when there is nothing to commit.
    pub(super) fn commit_leftovers(&self, workspace: &BuiltinWorkspace) -> Result<(), String> {
        workspace
            .commit_leftovers(LEFTOVER_COMMIT, LEFTOVER_BODY)
            .map(drop)
            .map_err(|error| format!("what the agent left uncommitted was not committed: {error}"))
    }

    /// Whether `run` is a prompt run this daemon drives or drove.
    pub fn is_prompt_run(&self, run: &str) -> bool {
        self.live_of(run)
            .is_some_and(|live| locked(&live).ctx.quick.is_some())
    }

    /// `run.diff`: the recorded base commit against the head of the run's branch, and with `path` that file's patch.
    pub fn diff(&self, run: &str, path: Option<&str>) -> Result<RunDiffResult, RunDiffError> {
        let not_a_prompt_run = || {
            RunDiffError::NotFound(format!(
                "{run:?} is not a prompt run, so it has no review diff"
            ))
        };
        let live = self.live_of(run).ok_or_else(not_a_prompt_run)?;
        let (repo, base, branch) = {
            let live = locked(&live);
            let quick = live.ctx.quick.as_ref().ok_or_else(not_a_prompt_run)?;
            (
                live.ctx.repo.clone(),
                quick.base_commit.clone(),
                live.ctx.branch.clone(),
            )
        };
        let git = Git::with_env(self.config.git_env.clone());
        run_diff::diff(&git, Path::new(&repo), &base, &branch, path).map_err(|error| match error {
            DiffError::Git(message) => RunDiffError::Failed(message),
            other => RunDiffError::NotFound(other.to_string()),
        })
    }
}

/// Picks the workflow and the layer it came from:
/// explicit call param > profile > view > board.yaml > built-in default (`collide/quick`).
fn pick_workflow<'a>(
    explicit: Option<&'a str>,
    profile: Option<&'a ResolvedProfile>,
    ctx: &'a ProfileContext,
) -> (&'a str, SettingLayer) {
    if let Some(wf) = explicit {
        return (wf, SettingLayer::Profile);
    }
    if let Some(wf) = profile.and_then(|p| p.profile.workflow.as_deref()) {
        return (wf, SettingLayer::Profile);
    }
    if let Some(wf) = ctx.view_workflow.as_deref() {
        let layer = match &ctx.view_source {
            Some(ViewSource::Repo {}) | Some(ViewSource::Pack { .. }) => SettingLayer::Repo,
            Some(ViewSource::Builtin {}) => SettingLayer::Default,
            Some(ViewSource::Personal {}) | None => SettingLayer::User,
        };
        return (wf, layer);
    }
    if let Some(wf) = ctx.board_workflow.as_deref() {
        return (wf, SettingLayer::Repo);
    }
    (QUICK.workflow, SettingLayer::Default)
}

/// Appends resolved settings from `settings_layers` and the active profile's top-level overrides, naming each
/// setting's layer.
fn append_layer_settings(
    settings: &mut Vec<PreviewSetting>,
    ctx: &ProfileContext,
    resolved_profile: Option<&ResolvedProfile>,
    resolved_launch: &BTreeMap<String, serde_json::Value>,
    caller_launch: &BTreeMap<String, serde_json::Value>,
) {
    let packs: Vec<PackSettings<'_>> = ctx
        .pack_settings
        .iter()
        .map(|(pack, config)| PackSettings {
            pack: pack.as_str(),
            config,
        })
        .collect();
    let profile_use = resolved_profile.map(|p| ProfileUse {
        name: p.name.as_str(),
        source: &p.source,
        profile: &p.profile,
    });
    let layered = settings_layers(&LayerInputs {
        packs: &packs,
        user: &ctx.user_config,
        user_board: &ctx.user_board_config,
        repo: &ctx.repo_config,
        profile: profile_use,
    });
    for entry in layered.entries {
        if entry.secret {
            continue;
        }
        if let Some(value) = entry.value
            && !settings.iter().any(|s| s.key == entry.key)
        {
            settings.push(PreviewSetting {
                key: entry.key,
                value,
                layer: entry.layer,
            });
        }
    }
    let profile = resolved_profile.map(|p| &p.profile);
    for (key, value) in resolved_launch {
        let layer = if caller_launch.contains_key(key)
            || profile.is_some_and(|p| p.launch.contains_key(key))
        {
            SettingLayer::Profile
        } else {
            SettingLayer::Default
        };
        settings.push(PreviewSetting {
            key: format!("launch.{key}"),
            value: value.clone(),
            layer,
        });
    }
    if let Some(profile) = profile {
        if !profile.packs.on.is_empty() {
            settings.push(PreviewSetting {
                key: "packs.on".to_string(),
                value: json!(profile.packs.on),
                layer: SettingLayer::Profile,
            });
        }
        if !profile.packs.off.is_empty() {
            settings.push(PreviewSetting {
                key: "packs.off".to_string(),
                value: json!(profile.packs.off),
                layer: SettingLayer::Profile,
            });
        }
        for (alias, model) in &profile.models {
            settings.push(PreviewSetting {
                key: format!("models.{alias}"),
                value: json!(model),
                layer: SettingLayer::Profile,
            });
        }
        for (role, opts) in &profile.roles {
            if let Some(compact_at) = opts.compact_at {
                settings.push(PreviewSetting {
                    key: format!("roles.{role}.compact_at"),
                    value: json!(compact_at),
                    layer: SettingLayer::Profile,
                });
            }
            if let Some(config) = opts.config {
                settings.push(PreviewSetting {
                    key: format!("roles.{role}.config"),
                    value: json!(config),
                    layer: SettingLayer::Profile,
                });
            }
            if let Some(repo_instructions) = opts.repo_instructions {
                settings.push(PreviewSetting {
                    key: format!("roles.{role}.repo_instructions"),
                    value: json!(repo_instructions),
                    layer: SettingLayer::Profile,
                });
            }
            if let Some(bash_output_max) = opts.bash_output_max {
                settings.push(PreviewSetting {
                    key: format!("roles.{role}.bash_output_max"),
                    value: json!(bash_output_max),
                    layer: SettingLayer::Profile,
                });
            }
            if let Some(mcp_output_max) = opts.mcp_output_max {
                settings.push(PreviewSetting {
                    key: format!("roles.{role}.mcp_output_max"),
                    value: json!(mcp_output_max),
                    layer: SettingLayer::Profile,
                });
            }
            if !opts.allow_user_skills.is_empty() {
                settings.push(PreviewSetting {
                    key: format!("roles.{role}.allow_user_skills"),
                    value: json!(opts.allow_user_skills),
                    layer: SettingLayer::Profile,
                });
            }
            if !opts.allow_user_mcp.is_empty() {
                settings.push(PreviewSetting {
                    key: format!("roles.{role}.allow_user_mcp"),
                    value: json!(opts.allow_user_mcp),
                    layer: SettingLayer::Profile,
                });
            }
        }
    }
}

type PhaseStartInfo<'a> = (String, String, &'a collide_core::pack::Role, StartAt, bool);

/// Qualifies an implementation name against `workflow_pack` when it omits a pack prefix.
fn qualify_impl(spec: Option<&str>, workflow_pack: Option<&str>) -> Option<String> {
    let spec = spec?;
    if spec.contains('/') {
        Some(spec.to_string())
    } else if let Some(pack) = workflow_pack {
        Some(format!("{pack}/{spec}"))
    } else {
        Some(spec.to_string())
    }
}

/// Returns the set of phase names reachable from `workflow.start_phase()` that the engine/daemon
/// will actually run (excluding unreachable phases, unrunnable phases, and phases only reachable
/// past an unrunnable phase). Mirrors `collide_core::engine::advance` and `next_phase.rs`.
fn reachable_runnable_phases(workflow: &Workflow) -> BTreeSet<String> {
    let mut runnable = BTreeSet::new();
    let Some(start) = workflow.start_phase() else {
        return runnable;
    };
    let mut queue = VecDeque::new();
    let mut visited = BTreeSet::new();
    queue.push_back((start, true));
    while let Some((name, is_start)) = queue.pop_front() {
        if !visited.insert(name) {
            continue;
        }
        let Some(phase) = workflow.phases.get(name) else {
            continue;
        };
        let allowed = if is_start {
            cannot_run(name, phase).is_none()
        } else {
            matches!(phase, Phase::Human(_)) || cannot_run(name, phase).is_none()
        };
        if !allowed {
            continue;
        }
        runnable.insert(name.to_string());
        match phase {
            Phase::Human(human) => {
                for target in human.on.values() {
                    if let Target::Name(next) = target
                        && next != ASK_HUMAN
                    {
                        queue.push_back((next.as_str(), false));
                    }
                }
            }
            _ => match phase.then() {
                Some(Then::Target(Target::Name(next))) if next != ASK_HUMAN => {
                    queue.push_back((next.as_str(), false));
                }
                Some(Then::Target(_)) => {}
                Some(Then::Decision(decision)) => {
                    for target in decision.on.values() {
                        if let Target::Name(next) = target
                            && next != ASK_HUMAN
                        {
                            queue.push_back((next.as_str(), false));
                        }
                    }
                }
                None => {
                    if let Some(next) = workflow.phases.next_after(name) {
                        queue.push_back((next, false));
                    }
                }
            },
        }
    }
    runnable
}

/// The phases of `workflow` that the engine will run, along with any root-start warnings and
/// resolved start info for checking per-task refusals (0.4; revision 22).
///
/// `warnings` and `starts` cover every declared phase so `run.preview` and `run.start` enforce
/// identical start-location rules (including custom roles in repo packs). `phases` only contains
/// phases in [`reachable_runnable_phases`], so the preview never lists a phase the engine will not run.
fn preview_phases_with_starts<'a>(
    workflow: &Workflow,
    workflow_pack: Option<&str>,
    packs: &'a BTreeMap<String, PackManifest>,
) -> (Vec<PreviewPhase>, Vec<String>, Vec<PhaseStartInfo<'a>>) {
    let runnable = reachable_runnable_phases(workflow);
    let mut phases = Vec::new();
    let mut warnings = Vec::new();
    let mut starts = Vec::new();
    for (name, phase) in workflow.phases.iter() {
        let mut start_label = None;
        if let collide_core::workflow::Phase::Agent(agent_phase) = phase {
            if let Some((qualified_role, role)) =
                lookup_role(&agent_phase.role, workflow_pack, packs)
            {
                let effective = resolve_start(workflow, role, None);
                if effective == StartAt::Root {
                    warnings.push(root_start_warning(name, workflow));
                }
                start_label = Some(effective.as_str().to_string());
                starts.push((
                    name.to_string(),
                    qualified_role,
                    role,
                    effective,
                    agent_phase.sandbox.is_some(),
                ));
            } else {
                let default_start = if workflow.agent_worktrees {
                    StartAt::Root
                } else {
                    StartAt::Workspace
                };
                if default_start == StartAt::Root {
                    warnings.push(root_start_warning(name, workflow));
                }
                start_label = Some(default_start.as_str().to_string());
            }
        }
        if runnable.contains(name) {
            phases.push(PreviewPhase {
                name: name.to_string(),
                kind: phase.kind().into(),
                start: start_label,
            });
        }
    }
    (phases, warnings, starts)
}

/// Whether `pack_name` is enabled under `resolved`, enforcing pack-origin rules for the profile's source.
fn profile_pack_enabled(resolved: Option<&ResolvedProfile>, pack_name: &str) -> bool {
    let Some(resolved) = resolved else {
        return true;
    };
    if !resolved.allowed_packs.iter().any(|allowed| allowed == pack_name) {
        return true;
    }
    collide_core::profile::pack_enabled(Some(&resolved.profile), pack_name)
}

/// Checks every `start: root` refusal for `task` across `phase_starts`, sharing the same provenance rule
/// between `run.preview` and `run.start` (`check_quick`).
///
/// Missing provenance is aligned with `app/src/tasks/trust.ts` (`untrustWhy`):
/// - A non-draft task with `provenance: None` (such as `plan:` or `scratch:`) is not refused as untrusted.
/// - A draft task (`kind == "draft"`) with `provenance: None` is refused as untrusted.
/// - Any task with explicit `provenance` whose association is not `OWNER`, `MEMBER`, or `COLLABORATOR` is refused.
fn start_refusals_for_task(
    phase_starts: &[PhaseStartInfo<'_>],
    source: &str,
    task: &Task,
) -> Vec<String> {
    let provenance = match task.provenance.as_ref() {
        Some(reported) => collide_core::domain::Provenance::from(reported),
        None if task.kind.as_deref() == Some("draft") => collide_core::domain::Provenance {
            author: None,
            trust: collide_core::domain::TrustLevel::Untrusted,
        },
        None => collide_core::domain::Provenance {
            author: None,
            trust: collide_core::domain::TrustLevel::Trusted,
        },
    };
    let cached = collide_core::domain::CachedTask {
        source: source.to_string(),
        task: task.clone(),
        category: task.state.category,
        provenance,
    };
    let mut refusals = Vec::new();
    for (phase_name, role_name, role, effective_start, is_sandbox) in phase_starts {
        refusals.extend(check_start_refusals(
            phase_name,
            role_name,
            role,
            effective_start,
            false,
            *is_sandbox,
            false,
            std::slice::from_ref(&cached),
        ));
    }
    refusals
}

/// Why the daemon cannot start `workflow` yet, or `None` when it can: it runs one agent, as the built-in builder.
fn not_startable(name: &str, workflow: &Workflow) -> Option<String> {
    if let Some((phase, _)) = workflow
        .phases
        .iter()
        .find(|(phase, _)| !can_name_a_folder(phase))
    {
        return Some(format!(
            "{name} has a phase named `{phase}`, and a phase's name is short, made of letters, digits, `.`, `_` and \
             `-`, and does not end in a dot and a number, which is how its later rounds are named"
        ));
    }
    let start = workflow.start_phase()?;
    cannot_run(start, workflow.phases.get(start)?)
        .map(|reason| format!("{name} cannot start: {reason}"))
}

/// Whether every round of the phase can have a folder of its own ([`super::phase_id`]).
fn can_name_a_folder(phase: &str) -> bool {
    let is_a_round = phase
        .rsplit_once('.')
        .is_some_and(|(_, end)| !end.is_empty() && end.bytes().all(|b| b.is_ascii_digit()));
    let last = super::phase_id(phase, super::next_phase::MAX_ROUNDS);
    !is_a_round && crate::phases::PhaseKey::new("run", &last).is_ok()
}

/// Supported built-in roles executed directly by the daemon's multi-phase workflow runner.
const SUPPORTED_BUILTIN_ROLES: &[&str] = &[
    "builder",
    "reviewer",
    "adjudicator",
    "fixer",
    "acceptance",
    "agy-builder",
    "agy-reviewer-neon",
    "agy-reviewer-helium",
    "agy-adjudicator",
    "agy-fixer",
    "agy-acceptance",
];

/// Why the daemon cannot run the phase `name` yet, or `None` when it can: it runs one built-in agent role
/// (`builder`, `reviewer`, `adjudicator`, `fixer`, or `acceptance`). Note: `review` fan-out runs as a single fresh
/// read-only reviewer session until parallel multi-model fan-out (`ts-0364-sb`) lands.
pub(super) fn cannot_run(name: &str, phase: &Phase) -> Option<String> {
    match phase {
        Phase::Agent(agent) => {
            let local = agent.role.rsplit('/').next().unwrap_or(&agent.role);
            let is_collide_pack = !agent.role.contains('/') || agent.role.starts_with("collide/");
            (is_collide_pack && SUPPORTED_BUILTIN_ROLES.contains(&local))
                .then_some(())
                .map_or_else(
                    || {
                        Some(format!(
                            "`{name}` has the role `{}`, which the daemon cannot run yet",
                            agent.role
                        ))
                    },
                    |()| None,
                )
        }
        _ => Some(format!(
            "`{name}` is not an agent phase, and no other kind can run yet"
        )),
    }
}

/// Formats the agent's first turn for a task. Scratch tasks keep their raw body/title verbatim; board tasks
/// (`plan:`, `github:`, etc.) include the `id:` header that `BUILDER_DEFINITION` expects.
fn format_task_prompt(key: &str, task: &Task, workflow: &str) -> String {
    let (source, id) = scratch::split_id(key);
    let mut text = if source == Some(scratch::SOURCE) {
        task.body.clone().unwrap_or_else(|| task.title.clone())
    } else {
        let mut out = format!("id: {id}\ntitle: {}\n", task.title);
        if let Some(body) = task.body.as_deref().filter(|b| !b.trim().is_empty()) {
            out.push('\n');
            out.push_str(body);
        }
        out
    };
    if workflow == REVIEW_WORKFLOW {
        text.push_str(
            "\n\n---\nWorkflow: collide/review. Before finishing, inspect your full `git diff`, verify every \
             success criterion and edge case, run all relevant tests and checks, and resolve any blocking issues.",
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board_load::PackOrigin;

    fn profile_with_packs(on: &[&str], off: &[&str]) -> Profile {
        serde_json::from_value(serde_json::json!({
            "packs": { "on": on, "off": off }
        }))
        .unwrap()
    }

    #[test]
    fn pack_and_repo_profiles_enforce_pack_origin_rules_on_packs_off_and_runtime_filters() {
        let mut ctx = ProfileContext::default();
        ctx.pack_origins
            .insert("collide".into(), PackOrigin::Builtin);
        ctx.pack_origins
            .insert("gatepack".into(), PackOrigin::Repo);
        ctx.pack_origins
            .insert("usergate".into(), PackOrigin::User);
        ctx.pack_origins
            .insert("gitpack".into(), PackOrigin::Git);

        // Repo profile: may switch off repo packs only.
        let allowed_repo = check_profile_pack_origins(
            "repo-ok",
            &ProfileSource::Repo,
            &profile_with_packs(&[], &["gatepack"]),
            &ctx,
        )
        .unwrap();
        assert_eq!(allowed_repo, vec!["gatepack".to_string()]);

        for (bad_pack, kind) in [
            ("usergate", "user"),
            ("collide", "built-in"),
            ("gitpack", "git"),
        ] {
            let err = check_profile_pack_origins(
                "repo-bad",
                &ProfileSource::Repo,
                &profile_with_packs(&[], &[bad_pack]),
                &ctx,
            )
            .unwrap_err();
            assert!(
                err.contains("may not switch off") && err.contains(bad_pack) && err.contains(kind),
                "unexpected repo refusal for `{bad_pack}`: {err}"
            );
        }

        // Pack profile: may not switch on or off any pack (including user packs or collide).
        let pack_source = ProfileSource::Pack("mine".into());
        for bad_pack in ["usergate", "collide", "gatepack", "mine"] {
            let err = check_profile_pack_origins(
                "pack-bad",
                &pack_source,
                &profile_with_packs(&[], &[bad_pack]),
                &ctx,
            )
            .unwrap_err();
            assert!(
                err.contains("may not switch off") && err.contains(bad_pack),
                "unexpected pack refusal for `{bad_pack}`: {err}"
            );
        }

        // Runtime defense-in-depth: QuickRun::disabled_packs / pack_enabled enforce allowed_packs for all sources.
        let quick_repo = QuickRun {
            board: "b".into(),
            task: "scratch:1".into(),
            workflow: default_workflow(),
            table: None,
            base_branch: "main".into(),
            base_commit: "abc".into(),
            follows: None,
            followed_by: None,
            from_desk: false,
            launch: BTreeMap::new(),
            profile: Some(ResolvedProfile {
                name: "repo".into(),
                reason: ProfileReason::Picked,
                source: ProfileSource::Repo,
                profile: profile_with_packs(&[], &["gatepack", "usergate", "collide"]),
                allowed_packs: allowed_repo,
            }),
            extra_packs: Vec::new(),
        };
        assert_eq!(quick_repo.disabled_packs(), vec!["gatepack".to_string()]);
        assert!(!quick_repo.pack_enabled("gatepack"));
        assert!(quick_repo.pack_enabled("usergate"));
        assert!(quick_repo.pack_enabled("collide"));

        let quick_pack = QuickRun {
            profile: Some(ResolvedProfile {
                name: "pack".into(),
                reason: ProfileReason::Picked,
                source: pack_source,
                profile: profile_with_packs(&[], &["usergate", "collide"]),
                allowed_packs: Vec::new(),
            }),
            ..quick_repo
        };
        assert!(quick_pack.disabled_packs().is_empty());
        assert!(quick_pack.pack_enabled("usergate"));
        assert!(quick_pack.pack_enabled("collide"));
    }

    fn test_task(
        key: &str,
        kind: Option<&str>,
        provenance: Option<collide_core::provider::TaskProvenance>,
    ) -> Task {
        let mut task = collide_core::testing::fake_task(key, "Test task", "ready", Category::Ready);
        task.key = key.to_string();
        task.kind = kind.map(str::to_string);
        task.provenance = provenance;
        task
    }

    fn pack_with_roles_and_workflows(yaml: &str) -> PackManifest {
        collide_core::yaml::load_yaml(yaml.as_bytes(), "test-pack").unwrap()
    }

    #[test]
    fn start_refusals_align_missing_provenance_with_trust_rule() {
        let pack = pack_with_roles_and_workflows(
            r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  writer: { agent: claude, start: root }
  reader: { agent: claude, readOnly: true, start: root }
  wt_writer: { agent: claude }
prompts:
  build: briefs/build.md.j2
workflows:
  root_wf:
    phases:
      build: { role: writer, prompt: build }
  worktree_wf:
    agentWorktrees: true
    phases:
      build: { role: wt_writer, prompt: build }
  readonly_wf:
    phases:
      review: { role: reader, prompt: build }
  sandbox_wf:
    phases:
      build:
        role: writer
        prompt: build
        sandbox: { models: [strong] }
"#,
        );
        let mut packs = BTreeMap::new();
        packs.insert("demo".to_string(), pack.clone());

        let plan_task = test_task("plan:ts-0001-aa", Some("task"), None);
        let scratch_task = test_task("scratch:1", None, None);
        let draft_task = test_task("github:acme/shop#1", Some("draft"), None);
        let untrusted_task = test_task(
            "github:acme/shop#2",
            Some("issue"),
            Some(collide_core::provider::TaskProvenance {
                author: Some("stranger".into()),
                association: Some("CONTRIBUTOR".into()),
            }),
        );
        let no_assoc_task = test_task(
            "github:acme/shop#3",
            Some("issue"),
            Some(collide_core::provider::TaskProvenance {
                author: Some("stranger".into()),
                association: None,
            }),
        );
        let trusted_task = test_task(
            "github:acme/shop#4",
            Some("issue"),
            Some(collide_core::provider::TaskProvenance {
                author: Some("owner".into()),
                association: Some("OWNER".into()),
            }),
        );

        for wf_name in ["root_wf", "worktree_wf"] {
            let wf = &pack.workflows[wf_name];
            let (_, warnings, starts) = preview_phases_with_starts(wf, Some("demo"), &packs);
            assert!(
                !warnings.is_empty(),
                "{wf_name} should warn about root start"
            );
            assert!(
                start_refusals_for_task(&starts, "plan", &plan_task).is_empty(),
                "{wf_name} must accept non-draft plan task with no provenance"
            );
            assert!(
                start_refusals_for_task(&starts, "scratch", &scratch_task).is_empty(),
                "{wf_name} must accept non-draft scratch task with no provenance"
            );
            assert!(
                start_refusals_for_task(&starts, "github", &trusted_task).is_empty(),
                "{wf_name} must accept OWNER task"
            );
            for (source, bad) in [
                ("github", &draft_task),
                ("github", &untrusted_task),
                ("github", &no_assoc_task),
            ] {
                let refusals = start_refusals_for_task(&starts, source, bad);
                assert!(
                    refusals.iter().any(|r| r.contains("untrusted author")),
                    "{wf_name} must refuse {}: {refusals:?}",
                    bad.key
                );
            }
        }

        let readonly_starts =
            preview_phases_with_starts(&pack.workflows["readonly_wf"], Some("demo"), &packs).2;
        let ro_refusals = start_refusals_for_task(&readonly_starts, "scratch", &scratch_task);
        assert!(
            ro_refusals.iter().any(|r| r.contains("readOnly")),
            "expected readOnly refusal: {ro_refusals:?}"
        );

        let sandbox_starts =
            preview_phases_with_starts(&pack.workflows["sandbox_wf"], Some("demo"), &packs).2;
        let sb_refusals = start_refusals_for_task(&sandbox_starts, "scratch", &scratch_task);
        assert!(
            sb_refusals.iter().any(|r| r.contains("sandbox")),
            "expected sandbox refusal: {sb_refusals:?}"
        );
    }
}
