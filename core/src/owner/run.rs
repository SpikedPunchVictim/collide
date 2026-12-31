//! The `run.*` methods: start a run, watch it, steer it and stop it (`collide run`, `collide stop`, Launch, Tracks,
//! Output, Review and the take-over of 0.11). The decisions of a run are Queue items (`queue.*`), and the run's own
//! events come on the event channel.

use crate::agent::{AgentEvent, Money, UsageQuality, UsageScope};
use crate::change::ActorKind;
use crate::events::{GuardLayer, GuardScope, GuardVerdict};
use crate::guard_mode::{GuardMode, GuardSource};
use crate::hook::HookStatus;
use crate::presence::Presence;
use crate::profile::RoleConfig;
use crate::state::{PhaseState, RunState};
use crate::workflow::PhaseKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A phase's kind: the five names of [`PhaseKind`]. That enum is written to JSON but not read from it, so this is the
/// wire form, and a test pins the names to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PhaseKindWire {
    Agent,
    Fanout,
    Script,
    Wait,
    Human,
}

impl From<PhaseKind> for PhaseKindWire {
    fn from(kind: PhaseKind) -> Self {
        match kind {
            PhaseKind::Agent => PhaseKindWire::Agent,
            PhaseKind::Fanout => PhaseKindWire::Fanout,
            PhaseKind::Script => PhaseKindWire::Script,
            PhaseKind::Wait => PhaseKindWire::Wait,
            PhaseKind::Human => PhaseKindWire::Human,
        }
    }
}

/// Whether a run's agent is driven by Collide or sat in by a person in a terminal (0.11, New session).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunMode {
    #[default]
    Headless,
    /// A New session or a Plan… session: interactive Claude in a fresh worktree, taken over from the first moment. The
    /// caller makes the scratch task or the draft proposal first, with `task.apply`, and names it in `tasks`.
    Interactive,
}

/// `run.start` params (`collide run`, Launch, the prompt box): one workflow over one or more tasks. Every field the
/// caller leaves out has the default of 0.11's run preview: the board's default workflow, its default line, the
/// view's or the board's profile. `launch` is the pack's `launch` parameters. There is no actor field: the connection
/// is who started it.
///
/// `budget_usd` is the cap of a prompt run's phase, in US dollars: Claude is passed it as `--max-budget-usd`. The
/// window always sends one; a caller that leaves it out starts a run with no cap, as before it existed.
///
/// `guard_mode` is the launch's choice of guard mode, which wins over the board's and the user's. A caller that leaves
/// it out gets the board's, else the user's default, else `contained`.
///
/// `presence` is whether a person is there to answer what would ask: `absent` is "don't wait for me" (0.3, When no
/// person is present). A caller that leaves it out, as every caller from before it existed does, is `present`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunStartParams {
    pub board: String,
    /// Task keys, `source:shortId`.
    pub tasks: Vec<String>,
    /// `pack/workflow`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(default)]
    pub launch: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The view the run is launched from, so its `profile:` (and default `workflow:`) apply (0.7, Profiles).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(default)]
    pub mode: RunMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard_mode: Option<GuardMode>,
    #[serde(default)]
    pub presence: Presence,
    /// The external actions the person approved with this Start (ts-0504-sg): the workflow's `external:` list as
    /// `run.preview` showed it. Empty grants nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approved_external: Vec<ExternalGrantWire>,
}

/// `run.guard` params: the launch facts of the guard mode for one board. `guard_mode` is the launch's own choice, when
/// the person has made one, so the answer is what `run.start` with the same value would record. `presence` is the
/// launch's presence, `present` when the caller names none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunGuardParams {
    pub board: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard_mode: Option<GuardMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence: Option<Presence>,
}

/// What kind of setting in the person's own Claude settings a [`UserFlag`] is about (0.3, The run preview's flags).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UserFlagKind {
    /// A `permissions.allow` rule.
    AllowRule,
    /// A `permissions.defaultMode` other than `default`.
    DefaultMode,
    /// A `PreToolUse` hook.
    Hook,
    /// An `env` name that looks secret, which the run blanks.
    SecretEnv,
}

/// One setting of the person's own Claude settings that changes how a run asks, flagged before the run starts.
/// `name` is the rule, the mode, the hook's name or the `env` name: never a value and never a hook's command.
/// `sentence` says in plain words what it can change in a run of the mode the result is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UserFlag {
    pub kind: UserFlagKind,
    pub name: String,
    pub sentence: String,
}

/// `run.guard` result: the guard mode a launch would get and where it comes from. `reason` is in words and is there
/// when the source needs saying: a task from an author Collide does not trust (0.9). `presence` is the presence a
/// launch with the same value would record (`ts-0251-fc`). `flags` are the settings of the person's own Claude
/// settings that change how the run asks (`ts-0256-jw`): allow rules, a default mode, `PreToolUse` hooks and
/// secret-shaped `env` names, sorted by kind and then name; absent when there are none. Stage 8's `run.preview`
/// embeds this result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunGuardResult {
    pub guard_mode: GuardMode,
    pub source: GuardSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default)]
    pub presence: Presence,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<UserFlag>,
}

/// `run.start_file` params: a run of one task file, with no board and no workflow (ts-0065-kx). The daemon runs the
/// built-in `collide/builder` role in a new worktree of `repo`, and the text of `task_file` is the first turn. It is
/// a call of its own, so `run.start`'s request (which `run.preview` shares) does not change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunStartFileParams {
    /// The checkout the worktree is made from: an absolute path.
    pub repo: String,
    /// The task file whose text is the phase's first turn: an absolute path.
    pub task_file: String,
    /// The model alias to run, as the user's `models.yaml` maps it. The role's default when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// The phase's budget in US dollars, passed to the tool when it enforces one itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    /// Overrides the role's `config` for this run: `none` loads none of the user's settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<RoleConfig>,
}

/// `run.preview` params: the same call as `run.start`, so the preview is what the start would do.
pub type RunPreviewParams = RunStartParams;

/// A reason a run was not started: one task's, or the launch's own when `task` is absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LaunchProblem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    pub message: String,
}

/// `run.start` result: started, or refused with every problem (a task the workflow does not accept, a live run on
/// the task, an alias with no mapping).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub enum RunStartResult {
    Started { run: String },
    Refused { problems: Vec<LaunchProblem> },
}

/// One phase of the workflow, as the preview lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewPhase {
    pub name: String,
    pub kind: PhaseKindWire,
    /// Where the phase starts: `root`, `workspace`, or a folder under the line root (0.4; revision 22).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

/// One task of the preview: its status at the line's ref, and whether the workflow accepts it. `lacks` names the
/// field or operation a refused task lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewTask {
    pub key: String,
    pub status: String,
    pub accepted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lacks: Option<String>,
}

/// Why a profile applies (0.11, Launch shows a run preview).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProfileReason {
    Picked,
    View,
    Rule,
    BoardDefault,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewProfile {
    pub name: String,
    pub reason: ProfileReason,
}

/// One resolved setting of the preview with its layer (0.7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewSetting {
    pub key: String,
    pub value: Value,
    pub layer: crate::owner::SettingLayer,
}

/// A user hook or plugin a phase will load, with the flags on those that change behaviour (0.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewHook {
    pub phase: String,
    pub name: String,
    #[serde(default)]
    pub flags: Vec<String>,
}

/// A badge of the preview (0.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PreviewBadge {
    /// A pack loaded from a `dev:` folder.
    DevPack,
    /// A phase with `agentWork`.
    AgentWork,
}

/// `run.preview` result: what 0.11 lists before anything starts. `implementations` maps `workspace` and `integrate`
/// to `builtin` or `pack/name`; a workflow with no `integrate` has no such key, so it cannot be accepted. The
/// expected duration is absent until three earlier runs of the workflow have timings, and the UI says "unknown".
/// `model_endpoint_host` is the host of a redirected model endpoint, and never a path, a query or a key (0.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunPreviewResult {
    pub line: String,
    pub workflow: String,
    pub phases: Vec<PreviewPhase>,
    pub implementations: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    #[serde(default)]
    pub launch: BTreeMap<String, Value>,
    pub tasks: Vec<PreviewTask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<PreviewProfile>,
    #[serde(default)]
    pub settings: Vec<PreviewSetting>,
    #[serde(default)]
    pub user_hooks: Vec<PreviewHook>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_endpoint_host: Option<String>,
    #[serde(default)]
    pub badges: Vec<PreviewBadge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_duration_secs: Option<u64>,
    /// What the workflow asks to do outside the machine (ts-0504-sg).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external: Vec<ExternalGrantWire>,
    /// Warnings about the launch (e.g. a phase starting at the person's checkout; 0.4, revision 22).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// The `claude` version in use and the latest published version (0.3, Two version chips),
    /// present when at least one runnable phase uses `claude`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_versions: Option<crate::owner::AgentVersions>,
}

/// One task of a run, with its status when the run started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTaskRef {
    pub key: String,
    pub status: String,
    /// The task's title now, from the board's corpus as it stands. Absent while that is not loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// Whether a take-over's terminal is open (0.11, Talking to an agent): closing the view detaches, and the session
/// goes on in its shim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum TakeOverState {
    Attached {},
    Detached {},
}

/// One instance of a phase: the only one of an `agent` phase, one for each model or instance of a `fanout`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstanceSummary {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The agent session's id, once bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub state: PhaseState,
}

/// One phase of a run, for a track's segment: its instances' states, its real times and its gate verdicts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhaseSummary {
    pub name: String,
    pub kind: PhaseKindWire,
    pub round: u32,
    pub instances: Vec<InstanceSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
    #[serde(default)]
    pub gate_results: BTreeMap<String, HookStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take_over: Option<TakeOverState>,
    /// The commit the phase started at, and the one it ended at (`task.changes` reads a task's changes from them).
    /// A phase of a run from before they were kept, and one that is active, has no `end_head`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_head: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_head: Option<String>,
    /// What the phase's model calls have cost in USD, as far as the agent has said. Absent with no figure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spend_usd: Option<f64>,
}

/// The count a hook's `progress` report lines have reached (0.5, Reporting), of a total when it gave one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepProgress {
    pub done: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
}

/// What a run warning is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunWarningKind {
    /// The phase read an instruction file the run changed.
    InstructionFilesChanged,
}

/// A warning on a run: a phase and the instruction files it started after the run changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunWarning {
    pub kind: RunWarningKind,
    pub phase: String,
    pub files: Vec<String>,
}

/// A run for a track and for a list: the domain record's wire form (the record is plain Rust). Times are on the wall
/// clock; the spans and metrics of a run are Stage 9c's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunSummary {
    pub id: String,
    /// The board the run belongs to. Absent for a run that has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    pub tasks: Vec<RunTaskRef>,
    pub line: String,
    /// `pack/workflow`.
    pub workflow: String,
    pub state: RunState,
    pub started_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// The task file a run of a file (`collide run <file>`) was started from, as the daemon was given it. Absent for
    /// every other run, and for a file run an older daemon recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_file: Option<String>,
    /// Whether the board's Desk started the run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_desk: bool,
    /// The run's spend cap in USD, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    /// How far the step the run is on has come, setup included, from its `progress` report lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<StepProgress>,
    /// When an agent of a live run last wrote output. Absent when none has, and for a run that is over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_output_ms: Option<u64>,
    pub phases: Vec<PhaseSummary>,
    /// What the run did that the person should look at, oldest first. Empty for most runs.
    #[serde(default)]
    pub warnings: Vec<RunWarning>,
    /// Agent tool config paths edited in this run's range (0.3); integrate waits for an acknowledgement.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub config_edits: Vec<String>,
}

/// Which runs `run.list` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RunScope {
    Live,
    Finished,
    #[default]
    All,
}

/// `run.list` params: the runs for Tracks, and for an app that reattaches to the daemon's runs after it restarts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    #[serde(default)]
    pub scope: RunScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// `run.list` result, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunListResult {
    pub runs: Vec<RunSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// `run.get` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunGetParams {
    pub run: String,
}

/// `run.get` result: the summary and what the run pinned at launch (0.8, Run). `implementations` maps `workspace` and
/// `integrate` to `builtin` or `pack/name`. `rounds` counts how often each phase was entered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunGetResult {
    pub summary: RunSummary,
    pub snapshot_commit: String,
    #[serde(default)]
    pub launch: BTreeMap<String, Value>,
    #[serde(default)]
    pub implementations: BTreeMap<String, String>,
    #[serde(default)]
    pub rounds: BTreeMap<String, u32>,
    #[serde(default)]
    pub fingerprint: BTreeMap<String, Value>,
    #[serde(default)]
    pub annotations: Vec<String>,
}

/// `run.stop` params (`collide stop`): the stop of 0.5. `grace_secs` is the time between SIGTERM and SIGKILL; the
/// default is the daemon's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunStopParams {
    pub run: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grace_secs: Option<u32>,
}

/// A process still alive after the final rescan (0.5, Stopping). One its hook recorded is stopped by the cleanup
/// hook; one it did not record is listed here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Survivor {
    pub pid: u32,
    pub command: String,
}

/// `run.stop` result: the run's state after the stop, how many processes the first scan signalled, and the
/// survivors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunStopResult {
    pub state: RunState,
    pub signalled: u32,
    #[serde(default)]
    pub survivors: Vec<Survivor>,
}

/// `run.revoke_host` params: end the allow for one host that a person gave for this run (ts-0253-et). The page's Revoke
/// and the Undo of the allow call it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRevokeHostParams {
    pub run: String,
    /// The host as the allow had it.
    pub host: String,
}

/// `run.revoke_host` result. A revoke ends the daemon's hold from the next phase on: Claude keeps an allow until its
/// session ends, so the host stays reachable inside the phase that is running. `refused` is a host the run holds no
/// allow for, and a run that has ended (its allows ended with it); `message` says which, in Collide's words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub enum RunRevokeHostResult {
    Revoked {},
    Refused { message: String },
}

/// `run.pause` params: hold a run once its agent's step has ended (ts-0556-pz). Only a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunPauseParams {
    pub run: String,
}

/// `run.resume` params: carry on a run that `run.pause` held (ts-0556-pz). Only a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunResumeParams {
    pub run: String,
}

/// `run.rewind` params: put a paused run's branch back at one of its phase checkpoints (ts-0399-wn). Only a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRewindParams {
    pub run: String,
    /// A phase's `end_head`, in full.
    pub commit: String,
}

/// What a rewind kept. `safety_ref` names the branch as it was, uncommitted work included, and `restore` is the command
/// that puts it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRewound {
    pub commit: String,
    pub safety_ref: String,
    pub restore: String,
}

/// `run.rewind` result. `refused` says why nothing was rewound, or what failed, in Collide's words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub enum RunRewindResult {
    Rewound { rewound: RunRewound },
    Refused { message: String },
}

/// `run.usage` params (ts-0562-us): every project's usage, or only what was recorded at or after `since_ms`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UsageQueryParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since_ms: Option<u64>,
}

/// One stored figure of a run's phase: a call's cost and tokens, or a phase's agent time and waits. Each is absent
/// when it was not recorded, which is not zero.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UsageStep {
    pub run: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epic: Option<String>,
    pub workflow: String,
    pub phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    /// The model's own writing time, for its speed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_ms: Option<u64>,
    /// The output tokens written in `model_ms`, those of the turn's other calls included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_tokens: Option<u64>,
    /// The time to a turn's first token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_ms: Option<u64>,
    /// The phase's time without its waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_ms: Option<u64>,
    /// Time the run waited for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u64>,
    /// The run's work was merged.
    pub accepted: bool,
    /// Merged, with no phase entered twice.
    pub first_time: bool,
    /// This phase was entered once.
    pub phase_first_time: bool,
    pub at_ms: u64,
}

/// How full one of an agent's usage limits is, as the agent reported it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UsageLimit {
    pub agent: String,
    /// The agent's own name of the limit, such as `five_hour`.
    pub window: String,
    /// The fraction used.
    pub used: f64,
    pub resets_ms: u64,
    /// When the agent reported it.
    pub at_ms: u64,
}

/// `run.usage` result.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UsageQueryResult {
    pub steps: Vec<UsageStep>,
    /// The limits whose reset is still to come.
    pub limits: Vec<UsageLimit>,
}

/// `run.record` params (`collide run`, ts-0069-bn).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRecordParams {
    pub run: String,
}

/// One compaction event recorded in a phase (0.13, ts-0443-yp). Each figure the line lacked is absent, never zero.
/// `tokens_after` is the next response's context, not `post_tokens`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordedCompaction {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_before: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_after: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub mid_task: bool,
    pub wall_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Money>,
}

/// One cold return recorded in a phase (0.13, ts-0443-yp): the run returned after `idle_ms` past the cache lifetime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordedColdReturn {
    pub cause: String,
    pub idle_ms: u64,
    pub wall_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_before: Option<u64>,
}

/// One tool result the agent cut/persisted or dropped as oversized (0.13, ts-0443-yp). Holds shapes only, never content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordedOversizedOutput {
    pub call_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

/// A privacy-reduced command that failed more than once without being refused (0.13, ts-0443-yp).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordedRepeatedFailure {
    pub command: String,
    pub failures: u64,
    /// Sum of durations of the repeated failed attempts (after the first) when all were timed; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeated_ms: Option<u64>,
}

/// One stream-level finding recorded in the store (`failed_open` or `missing_tool`; 0.13, ts-0443-yp).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordedFinding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<i64>,
    pub detector: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    pub cause: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Money>,
    pub cost_basis: String,
}

/// Context metrics and detector inputs recorded for one phase (0.13, ts-0443-yp). Missing figures are absent, never 0.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordedPhaseContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_weight: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_context: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compactions: Vec<RecordedCompaction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cold_returns: Vec<RecordedColdReturn>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub oversized_outputs: Vec<RecordedOversizedOutput>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repeated_failures: Vec<RecordedRepeatedFailure>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<RecordedFinding>,
}

/// What one phase of a run took (ts-0442-er). Each figure is absent when it was not recorded, which is not zero.
/// `active_ms` is the phase's time without its waits and `wait_ms` is those waits, as `pnpm dogfood` counts them.
/// `cpu_ms` and `max_rss_bytes` are from the shim's exit totals, and `workspace_bytes` is the workspace's size when
/// the phase last ended.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordedPhase {
    pub phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_rss_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_bytes: Option<u64>,
    /// The phase did not start: it has no time and no process, so it takes nothing from the run's totals.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub never_ran: bool,
    /// Context metrics and detector inputs for this phase (0.13, ts-0443-yp).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<RecordedPhaseContext>,
}

/// One model call of a run's record, as `collide run` prints it. Each figure is absent when the agent did not report
/// it: 0.13's missing is not zero, so an absent `cost` is "not reported" and never `$0`. `scope` says what the line is: a
/// `turn`, a `compaction`, `other_calls`, or a `step` for a turn that was cut before its `result` (the tokens of the
/// responses it did get, which are `partial`: their output and cost are not known). `wall_ms` is Collide's own
/// measure of the turn it sent, and is absent for a line that is not a turn it sent. `model_ms` is the agent's
/// `duration_api_ms` as a difference of its running total.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordedCall {
    /// The phase the call was made in, as `run.get` names it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub phase: String,
    pub scope: UsageScope,
    pub quality: UsageQuality,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Money>,
}

/// One answer Collide gave in a run, from the run's `guard.decision` events and in their order (0.3, The decision
/// record): the fields of the event but the run. It holds no command text. A call Claude allowed itself is not here:
/// `RunRecordResult::tool_calls` counts those beside the decisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordedDecision {
    pub phase: String,
    pub tool_call_id: String,
    pub layer: GuardLayer,
    pub verdict: GuardVerdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    pub scope: GuardScope,
    pub actor: ActorKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// When the decision was recorded, in milliseconds since the epoch.
    pub at_ms: u64,
}

/// One host a person allowed for a run with Allow for this run, which the run holds until it ends or a person revokes
/// it (ts-0254-dc). `role` is the role whose phases may reach it and `since_ms` is when the allow was given, in
/// milliseconds since the epoch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HeldHostRecord {
    pub host: String,
    pub role: String,
    pub since_ms: u64,
}

/// One ref of the repository's main checkout that a run changed and should not have, or the word that the refs were not
/// compared (`ts-0258-ue`; Stage 3e, "The snapshot's sandbox settings"). Claude's sandbox cannot narrow a linked
/// worktree's writes to the run's own branch, so Collide reads the branches and tags at launch and again at the end.
/// `name` is the full ref name (`refs/heads/main`, `refs/tags/v1`). `before` is the object id at launch and `after` the
/// id at the end, in full; each is absent where the ref did not exist then. `checked_out` is whether the ref is a
/// branch that a worktree of the repository (the main checkout included) has checked out; it is also true when that
/// could not be read, so a doubt never reads as safe. The run's own branch and the branches Collide makes for runs
/// (`collide/run-*`) are never listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "change", rename_all = "snake_case", deny_unknown_fields)]
pub enum RefFinding {
    /// A ref that was there at launch and points at another object now.
    Moved {
        name: String,
        before: String,
        after: String,
        checked_out: bool,
    },
    /// A ref that was not there at launch.
    Created {
        name: String,
        after: String,
        checked_out: bool,
    },
    /// A ref that was there at launch and is gone.
    Deleted {
        name: String,
        before: String,
        checked_out: bool,
    },
    /// More refs changed than are listed: `count` is how many were left off.
    More { count: u64 },
    /// The refs were not compared: a read was cut at its limit, or failed. `reason` says which, in words.
    NotChecked { reason: String },
}

/// `run.record` result: what `collide run` prints at the end, and what it shows when it reattaches. `state` is the
/// run's state as the daemon last recorded it. `failure` is why a phase failed when its session could say (`no_result`,
/// `budget`, `disk`, `api_500`, ...). `failure_evidence` is the text that backs it when the session had some (the end
/// of an ACP agent's stderr for an `empty_turn`, an error response's code), at most 2 KiB and untrusted. `report` is
/// the final report. `calls` are the model calls in the order they were
/// recorded. `wall_ms` is the run's length (absent while it has none to give), and `workspace` the worktree.
/// `budget_usd` is the cap the run was started with, absent for a run with none. `guard_mode` is the guard mode the
/// run started with and `guard_source` where it came from; both are absent for a run from before they were kept.
/// `presence` is whether a person was there to answer what would ask; a run from before it was kept was `present`.
/// `env_removed` names the environment variables the scrub took out of the agent's environment (0.2), sorted, and
/// never a value; it is absent for a run that had none removed and for a run from before it was kept.
/// `env_blanked` names the secret-shaped entries of the person's own Claude settings `env` that the run wrote blank
/// (`ts-0256-jw`), sorted and never a value, with the same absences.
/// `sessions` says, for each attempt after the first, whether the agent's session was resumed or replaced by a fresh
/// one with a handoff note, and why; absent when there was none.
/// `allowed_hosts` are the hosts the run's agent may reach without asking (the pack's and the board's, sorted), and
/// `allowed_hosts_problems` say which hosts were left off the list and why; each is absent when empty and for a run
/// from before they were kept. `tool_calls` is the number of tool calls the run's agent made, counted from its stream
/// with each call once, those Claude allowed itself included; a run with none has 0, never absent. `decisions` are the
/// answers Collide gave, in order. The two are different numbers: a run with 12 calls and 2 decisions has both.
/// `held_hosts` are the hosts a person allowed for the run that it still holds, by host and then role; each is absent
/// when empty, and a run that has ended holds none. `ref_findings` are the refs of the main checkout other than the
/// run's own branch that the run changed, found when its phase ended, sorted by ref name ([`RefFinding`]); absent when
/// it changed none, and for a run from before they were kept. `handoff_note_path` is the path to the run's
/// deterministic handoff note written when the run finished, absent while running or when none was written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRecordResult {
    pub run: String,
    pub state: RunState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_evidence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard_mode: Option<GuardMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard_source: Option<GuardSource>,
    #[serde(default)]
    pub presence: Presence,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_removed: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_blanked: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_hosts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_hosts_problems: Vec<String>,
    #[serde(default)]
    pub tool_calls: u64,
    #[serde(default)]
    pub decisions: Vec<RecordedDecision>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held_hosts: Vec<HeldHostRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ref_findings: Vec<RefFinding>,
    /// The run's last rewind, absent when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rewound: Option<RunRewound>,
    #[serde(default)]
    pub calls: Vec<RecordedCall>,
    /// What each phase took, in the order the phases started.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<RecordedPhase>,
    /// Sanitized egress decisions ingested from the run's shim `egress.jsonl` log (ts-0346-bt).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub egress_decisions: Vec<RecordedEgressWire>,
    /// External launch-grant authorization checks recorded for this run (ts-0504-sg).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grant_checks: Vec<GrantCheckRecordWire>,
    /// The same warnings as the run's summary.
    #[serde(default)]
    pub warnings: Vec<RunWarning>,
    /// Absolute path to the deterministic handoff note written when the run finished (ts-0462-ap).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff_note_path: Option<String>,
    /// Provenance when this record is an imported past Claude session baseline (0.13, ts-0447-mw).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported: Option<ImportedSessionInfo>,
}

/// Provenance of an imported past Claude session baseline (0.13, ts-0447-mw).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportedSessionInfo {
    pub session_id: String,
    pub folder: String,
    pub file_name: String,
    /// Date of the shipped rate card used to estimate cost (e.g. `2026-11-13`).
    pub rate_card_date: String,
    pub imported_ms: u64,
    pub skipped_lines: u64,
    pub unknown_records: u64,
}

/// One sanitized egress decision in `run.record` (ts-0346-bt): holds no URL path, header, or body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordedEgressWire {
    pub host: String,
    pub allowed: bool,
    pub reason: String,
    pub at_ms: u64,
}

/// `run.diff` params: a run's diff for Review (0.11, Drill-down). With `path`, that file's patch is in the result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunDiffParams {
    pub run: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiffStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

/// One changed file. The counts are absent for a binary file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiffFile {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
    pub status: DiffStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub additions: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deletions: Option<u32>,
}

/// A folder the diff collapses (dependency stores and build output that `.gitignore` does not hide, 0.11): its file
/// count and size are shown instead of its files. Lock files are never collapsed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollapsedFolder {
    pub path: String,
    pub files: u32,
    pub bytes: u64,
}

/// One file's patch as text. It is untrusted (0.9). `truncated` says the text was cut, and `bytes` is the patch's
/// full size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilePatch {
    pub path: String,
    pub text: String,
    pub bytes: u64,
    pub truncated: bool,
}

/// `run.diff` result, from `base` to `head`. `files` is capped, and `more` counts the files left out (the stored
/// list is capped with the rest counted, 0.11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunDiffResult {
    pub base: String,
    pub head: String,
    pub files: Vec<DiffFile>,
    #[serde(default)]
    pub collapsed: Vec<CollapsedFolder>,
    pub more: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<FilePatch>,
}

/// One normalized event of an agent's stream, with its place in the phase's log and the time the shim saw it (from
/// the journal's `wall_ns`, so a replayed log gives the same time). `index` counts from 0 in the phase instance's log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OutputEntry {
    pub index: u64,
    pub wall_ms: u64,
    pub event: AgentEvent,
    /// How many bytes of the event's text were cut off because it is too long to send, absent when none were.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_bytes: Option<u64>,
}

/// `run.calls` params: the tool calls of a run, cut by every filter that is given. `min_duration_ms` compares a call's
/// whole length. `from_ms` and `to_ms` are a window of the wall clock, in milliseconds since the Unix epoch: a call is
/// in it when it overlaps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunCallsParams {
    pub run: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_ms: Option<u64>,
}

/// How a tool call ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RunCallResult {
    Ok,
    /// The agent marked the result as an error.
    Failed,
    /// The call did not run.
    Refused,
}

/// One tool call. `ended_ms`, `duration_ms` and `counted_ms` are absent while no result has been seen, and for good
/// when the agent sends none: not reported, never 0. `duration_ms` is the whole call and `counted_ms` the part of it
/// inside the window. `command` is a command's executable, flag names and subcommand (0.13, Privacy), never the line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunCall {
    pub call_id: String,
    pub phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub started_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<RunCallResult>,
}

/// When a phase ran, for the time axis. `ended_ms` is absent while it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunCallPhase {
    pub phase: String,
    pub started_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
}

/// `run.calls` result: the calls that match, in the order they started. `summed_ms` adds their `counted_ms`. `wall_ms`
/// is the time inside the window with at least one of them running, so the two differ once calls run in parallel. A
/// call with no end is in neither, and `untimed` counts those. `phases` are the run's phases, or the one asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunCallsResult {
    pub calls: Vec<RunCall>,
    pub summed_ms: u64,
    pub wall_ms: u64,
    pub untimed: u64,
    pub phases: Vec<RunCallPhase>,
}

/// `run.output` params: one page of a phase's normalized stream, for the Output pane (0.11, Agent output). `from` is
/// the first `index`, or the start. With `before`, the page is instead the newest entries under that index, which is
/// how older output is loaded. `instance` picks one of a fan-out's instances, and is left out for a phase with
/// one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunOutputParams {
    pub run: String,
    pub phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// `run.output` result. `next` is the `index` to ask for after this page, absent when the page reached the end of
/// the log so far. New entries after that come as `run.output` notifications.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunOutputResult {
    pub entries: Vec<OutputEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<u64>,
}

/// The params of the `run.output` notification: one new entry of a phase's stream, sent to a connection that has
/// subscribed to events (`daemon.subscribe`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunOutputNotice {
    pub run: String,
    pub phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    pub entry: OutputEntry,
}

/// A file or picture sent with a chat message (`run.intervene`, ts-0548-at): either a local path (copied into the
/// run's attachments folder when outside the project) or inline bytes from drag-and-drop/paste (base64-encoded).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChatAttachmentInput {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// Local path to a file on disk. Mutually exclusive with `data_base64`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Base64-encoded bytes of a dropped or pasted file. Mutually exclusive with `path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_base64: Option<String>,
}

/// `run.intervene` params: send a note to a running phase (0.11, Talking to an agent is the exception). The note is
/// the person's words and goes to the agent as a message, optionally with attached files or pictures (`ts-0548-at`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunIntervenParams {
    pub run: String,
    pub phase: String,
    pub note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<ChatAttachmentInput>,
}

/// `run.take_over` params: open the phase's session in a terminal through the owner's PTY, or attach again to one
/// that was detached. `cols` and `rows` are the terminal's size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTakeOverParams {
    pub run: String,
    pub phase: String,
    pub cols: u16,
    pub rows: u16,
}

/// `run.take_over` result. `replay` is the last 1 MiB of the terminal's output as base64, and the daemon sends it
/// atomically with the attach (0.2): `run.terminal_output` notifications for `terminal` follow it with no gap and no
/// repeat. Terminal bytes are not always UTF-8, so every byte string of this protocol is base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTakeOverResult {
    pub terminal: String,
    pub session_id: String,
    pub replay: String,
    /// Notice shown when the terminal opens (for example, that a take-over runs outside Collide's whole-process
    /// profile).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

/// `run.terminal_input` params: keys for the terminal, as base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTerminalInputParams {
    pub terminal: String,
    pub data: String,
}

/// `run.terminal_resize` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTerminalResizeParams {
    pub terminal: String,
    pub cols: u16,
    pub rows: u16,
}

/// `run.detach` params: close the terminal's view. The session goes on in its shim (0.11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunDetachParams {
    pub terminal: String,
}

/// `desk.open` params: the board whose Desk is wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeskOpenParams {
    pub board: String,
}

/// `desk.open` result: the phase the Desk's session runs as. `run.take_over` opens its terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeskOpenResult {
    pub run: String,
    pub phase: String,
    pub session_id: String,
}

/// What the window shows, as it shares it with the board's Desk (ts-0498-hb). Ids and names only, never task text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeskScreen {
    pub page: String,
    pub view: Option<String>,
    /// The tasks on screen, by key.
    pub tasks: Vec<String>,
    pub open_task: Option<String>,
    pub open_run: Option<String>,
}

/// One task of a focus, with why it belongs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeskFocusEntry {
    pub key: String,
    pub reason: String,
}

/// A change to what the Tasks page shows. No entries ends the focus (the whole board).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeskFocus {
    pub label: String,
    pub entries: Vec<DeskFocusEntry>,
}

/// `desk.sync` params: what the window shows now. `screen` is null when the person leaves it out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeskSyncParams {
    pub board: String,
    pub screen: Option<DeskScreen>,
}

/// `desk.sync` result: the focus the Desk asked for since the last sync, given once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeskSyncResult {
    pub focus: Option<DeskFocus>,
}

/// `desk.screen` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeskScreenParams {
    pub board: String,
}

/// `desk.screen` result: null when the window shares nothing, or no window is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeskScreenResult {
    pub screen: Option<DeskScreen>,
}

/// `desk.focus` params: the board, and what to show of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeskFocusParams {
    pub board: String,
    pub focus: DeskFocus,
}

/// `desk.plan` params: the proposal whose planning session is wanted, and what the person asked for in their own words.
/// The words are the first prompt of a new session; a session that runs or resumes does not take them again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanOpenParams {
    pub board: String,
    /// The proposal's id, such as `pr-0001-aa`.
    pub proposal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// The agent picked for the planning session (defaults to Claude Code).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

/// `run.ask_accept` params: the run whose work should be merged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunAskAcceptParams {
    pub run: String,
}

/// `run.ask_accept` result: the confirmation that waits for the person's click. Nothing is merged yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunAskAcceptResult {
    pub item: String,
}

/// `run.end_take_over` params: End take-over. The phase's gates then run as usual (0.11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunEndTakeOverParams {
    pub run: String,
    pub phase: String,
}

/// The params of the `run.terminal_output` notification: bytes the take-over's terminal wrote, as base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunTerminalOutput {
    pub terminal: String,
    pub data: String,
}

/// `run.seen_set` params (revision 29; ts-0407-vs): records the turn a person has seen for a session. Last write wins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunSeenSetParams {
    pub run: String,
    pub seen_turn: u64,
}

/// `run.seen_get` params (revision 29; ts-0407-vs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunSeenGetParams {
    pub run: String,
}

/// Result of `run.seen_get` and `run.seen_set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunSeenResult {
    pub run: String,
    pub seen_turn: u64,
}

/// Params of the `run.seen_changed` notice, sent to every subscribed window when a session's seen turn changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunSeenChanged {
    pub run: String,
    pub seen_turn: u64,
}

/// One task inside a `group.start` request (ts-0467-ym).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupTaskWire {
    pub key: String,
    pub status: String,
    #[serde(default)]
    pub blocked_by: Vec<String>,
}

/// `group.start` params (ts-0467-ym): starts several ready tasks in dependency order under a concurrency cap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupStartParams {
    pub board: String,
    pub tasks: Vec<GroupTaskWire>,
    pub cap: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard_mode: Option<GuardMode>,
    #[serde(default)]
    pub presence: Presence,
}

/// State of one task inside a group run (ts-0467-ym).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum GroupItemStateWire {
    Pending,
    Running { run: String },
    Merged { commit: String },
    Unmerged { reason: String },
}

/// Summary of a persisted group run (ts-0467-ym).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupSummaryWire {
    pub id: String,
    pub board: String,
    pub cap: usize,
    pub order: Vec<String>,
    pub states: BTreeMap<String, GroupItemStateWire>,
}

/// `group.list` params (ts-0467-ym).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupListParams {}

/// `group.list` result (ts-0467-ym).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupListResult {
    pub groups: Vec<GroupSummaryWire>,
}

/// One step in a saved or requested workflow template (ts-0499-dk, ts-0505-rw).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkflowStepWire {
    pub name: String,
    pub model_alias: String,
    pub instruction: String,
    #[serde(default)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// Reusable workflow template persisted without ephemeral launch grants (ts-0505-rw).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkflowTemplateWire {
    pub name: String,
    pub steps: Vec<WorkflowStepWire>,
    #[serde(default)]
    pub params: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_outcome: Option<String>,
}

/// `workflow.save_template` params (ts-0499-dk, ts-0505-rw).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkflowSaveTemplateParams {
    pub name: String,
    pub steps: Vec<WorkflowStepWire>,
    #[serde(default)]
    pub params: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_outcome: Option<String>,
    /// Ephemeral grants submitted from a run; always stripped before saving.
    #[serde(default)]
    pub grants: Vec<String>,
    /// Replace the workflow saved under this name. Without it, a name already saved is refused.
    #[serde(default)]
    pub replace: bool,
    /// Where to write the workflow's pack: `"personal"` (default) or `"repo"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Board whose repository receives `.collide/packs/<slug>/` when `scope` is `"repo"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
}

/// `workflow.list_templates` params (ts-0505-rw).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkflowListTemplatesParams {}

/// `workflow.list_templates` result (ts-0505-rw).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkflowListTemplatesResult {
    pub templates: Vec<WorkflowTemplateWire>,
}

/// `workflow.check_request` params (ts-0499-dk): a workflow written in YAML for one request, with each step's
/// plain-words instruction keyed by prompt name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkflowCheckRequestParams {
    pub yaml: String,
    #[serde(default)]
    pub prompts: BTreeMap<String, String>,
}

/// `workflow.check_request` result (ts-0499-dk): whether the workflow passed `check_request` and every refusal if not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkflowCheckRequestResult {
    pub ok: bool,
    #[serde(default)]
    pub errors: Vec<String>,
}

/// `workflow.set_phase_model` params (ts-0563-sp).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhaseModelSetParams {
    pub phase: String,
    pub model: String,
}

/// `workflow.get_phase_models` params (ts-0563-sp).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhaseModelGetParams {}

/// Persisted phase -> model mapping for future runs (ts-0563-sp).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhaseModelPrefsResult {
    pub models: BTreeMap<String, String>,
}

/// Kind of external side effect covered by a one-launch grant (ts-0504-sg).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExternalEffectWire {
    Push,
    ApiWrite,
    Message,
}

/// One approved external action grant for a single launch (ts-0504-sg).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExternalGrantWire {
    pub host: String,
    pub target: String,
    pub effect: ExternalEffectWire,
    pub sign_in: String,
    #[serde(default)]
    pub branches: Vec<String>,
}

/// Record of one launch-grant authorization check (ts-0504-sg).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrantCheckRecordWire {
    pub host: String,
    pub target: String,
    pub effect: ExternalEffectWire,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub permitted: bool,
    pub reason: String,
}

/// `grant.authorize` params (ts-0504-sg): checks an external effect against the launch's grants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrantAuthorizeParams {
    pub launch_id: String,
    pub host: String,
    pub target: String,
    pub effect: ExternalEffectWire,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default)]
    pub force: bool,
}

/// `grant.authorize` result (ts-0504-sg).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrantAuthorizeResult {
    pub permitted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<String>,
    pub reason: String,
}

/// `grant.close` / `grant.records` params (ts-0504-sg).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrantLaunchParams {
    pub launch_id: String,
}

/// `grant.records` result (ts-0504-sg).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrantRecordsResult {
    pub launch_id: String,
    pub records: Vec<GrantCheckRecordWire>,
}
