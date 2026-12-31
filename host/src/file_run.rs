//! A run of one task file (`run.start_file`; Stage 3b, ts-0065-kx): the daemon makes a worktree of a repository with the
//! built-in workspace, runs the built-in `collide/builder` role in it under a shim, sends the text of the task file as
//! the first turn, and records the run, the phase and the workspace. It is the first run the daemon drives, and the
//! smallest: one phase, no workflow, no board.
//!
//! ## What happens, in order
//!
//! 1. The request is checked: the paths, the role's `require` ([`check_role`]), and the model alias against the user's
//!    `models.yaml`. Every problem is returned together.
//! 2. **The base environment.** The run waits for the first capture of the login shell's environment (ts-0056 decision
//!    5) and takes the newest one. A phase never starts with the daemon's own environment.
//! 3. The run is recorded `running` (`run.transition`). That event's time is the run's start, which the stop sweep reads
//!    ([`crate::phases::Phases::run_start_us`]; ts-0059 decision 5).
//! 4. **The disk floor.** Before the worktree is made and again before the phase starts, the volume of the workspace and
//!    the volume of the run directory are read ([`DiskGuard`]; ts-0055 decision 4). Under the floor nothing is started:
//!    the run goes to `paused: disk` and a `disk_full` Queue item says so ([`FileRuns::queue_items`]).
//! 5. The worktree is provisioned (`workspace.transition` events), the snapshot files are written, and the launch spec
//!    is made by the adapter.
//! 6. **The environment of the child** is the base environment minus what the adapter strips, plus, in this order: the
//!    role's own `env`, the adapter's context variables, and `COLLIDE_RUN` with `COLLIDE_RUN_START`. Later wins, so a
//!    context variable is never overridden by a role's `env` (ts-0065-kx decision 3).
//! 7. The phase starts as an agent phase ([`crate::phases::Phases::start_agent_phase`]) and the task text is sent as the
//!    first turn. From then the phase's watcher feeds the session and settles it ([`crate::agent_feed`]).
//! 8. When the phase ends ([`FileRuns::on_phase_end`]) the workspace goes `in_use → idle` and the run to `ended`,
//!    `failed` or `stopped`. The worktree is left for the owner: nothing removes it.
//!
//! ## What it does not do
//!
//! It stores no agent events (ts-0067) and has no engine, so a budget that runs out is a Queue item that can only stop
//! the run (there is no `ask_human` phase to resume into). The rest of the phase's life is below.
//!
//! ## A prompt run (ts-0078-ye)
//!
//! A run of `collide/quick` on a scratch task shares all of this: `FileRuns::begin` is the start both kinds go through,
//! and the end hook goes on to the review for a run that has a `QuickRun` in its context. Its own part, the
//! checks, the task's moves, the leftovers' commit and the Review item, is in [`quick_run`].
//!
//! ## Pauses, answers and a restart (ts-0066-zb)
//!
//! - A phase that settles on a usage limit (a `limited` event, a 429) or on its budget (`error_max_budget_usd`) is
//!   `paused` and its shim is finished ([`FileRuns::on_phase_pause`]); the run is `paused` with the same cause and a
//!   Queue item says what it waits for ([`crate::queue`]).
//! - A limit has a timer ([`FileRuns::recover`], `arm_timer`): it reads the **wall** clock for the reset time, every
//!   poll, so a machine that slept past it resumes on waking; the pause's length is the **continuous** clock's. It
//!   resumes the session by its id with the budget it has left, in the phase's folder as a new attempt
//!   ([`crate::phases::Phases::resume_agent_phase`]).
//! - [`FileRuns::answer`] is `queue.answer`: allow or deny for a permission request, Resume, and Stop, and for a
//!   prompt run's review (`quick_run`): accept, re-prompt (`reprompt`) and discard (`discard`).
//! - Each run's context is in the store ([`crate::store::Store::set_run_context`]), so a daemon that starts again goes
//!   on with the runs it finds: it rebuilds a running phase's session from its journal, keeps its pending requests in
//!   the Queue, and resumes a limit that reset while no daemon ran.

mod accept;
mod accept_ask;
pub mod collide_path;
mod discard;
mod holds;
mod next_phase;
mod pausing;
pub mod quick_run;
mod ref_check;
mod reprompt;
mod rewinding;
mod storage;
mod take_over;

use crate::adapters::acp::AcpAdapter;
use crate::adapters::acp::antigravity::{
    ANTIGRAVITY_PROGRAM, antigravity_profile, is_antigravity,
};
use crate::adapters::acp::options::AutoPermission;
use crate::adapters::claude::instructions::write_skills_plugin;
use crate::adapters::claude::launch::SETTINGS_FILE;
use crate::adapters::claude::sandbox_settings::read_lists;
use crate::adapters::claude::session::ClaudeSession;
use crate::adapters::claude::user_config::{
    UserConfig, endpoint_in_environment, read_blanked_env, read_user_config,
    user_config_fingerprint,
};
use crate::adapters::claude::version::{CANARY_FAILURE, ClaudeVersion};
use crate::adapters::claude::{
    ClaudeAdapter, PROGRAM, capabilities, env_strip, snapshot::snapshot_files,
};
use crate::agent_feed::{AgentFeed, SETTINGS_IGNORED_FAILURE, failure_text};
use crate::atomic_write::write_atomically;
use crate::base_env::BaseEnvironment;
use crate::builtin_roles::{BUILDER_DEFINITION, BUILDER_ROLE_NAME, builder_role};
use crate::cache_handoff::{
    HandoffInput, PROMPT_CACHE_TTL_SECS, build_cold_handoff_note, build_run_handoff_note,
    starts_fresh,
};
use crate::claude_versions::{ClaudeVersions, Gate};
use crate::clock::{Clock, Clocks};
use crate::disk::{Before, DiskError, DiskGuard, DiskPause, FloorSource, FreeSpace};
use crate::env_keep;
use crate::guard_mode;
use crate::instruction_warning::{instruction_warning, not_yet_warned};
use crate::leaving::Leaving;
use crate::metrics::Metrics;
use crate::metrics_store::WaitKind;
use crate::models::load_user_models;
use crate::os::fs::DirBuilderExt;
use crate::phases::{HostFacts, PhaseEnd, PhaseKey, PhasePause, PhaseSpec, Phases};
use crate::queue::Queue;
use crate::read_guard::{AttachmentGuard, ReadGuard};
use crate::ref_watch::RefsRead;
use crate::run_hosts;
use crate::run_token;
use crate::sandbox_plan::{self, PlanInputs};
use crate::shim::{ChildStdio, ShimSpec, files as shim_files};
use crate::stop::StopReport;
use crate::store::Store;
use crate::toolchain_cache::{self, CacheError, CloneTree, PersonCaches};
use crate::ui_tools::random_token;
use crate::workspace::Git;
use crate::workspace::{BuiltinWorkspace, WorkspaceError, WorkspaceSpec};
use crate::write_guard::LivePhases;
use collide_core::adapter::{
    AgentAdapter, LaunchRequest, LaunchSpec, PhaseFailure, refuse_unmet_capabilities,
};
use collide_core::agent::{Capabilities, ModelRef, SessionStart};
use collide_core::change::{Actor, ActorKind};
use collide_core::events::{BudgetScope, EventBody};
use collide_core::guard_mode::GuardChoice;
use collide_core::hook::WorkspaceKind;
use collide_core::non_empty::NonEmpty;
use collide_core::owner::{
    AnswerKind, LaunchProblem, QueueAnswer, QueueAnswerResult, QueueItem, QueueKind, RefFinding,
    RunMode, RunQuestion, RunStartFileParams,
};
use collide_core::pack::Role;
use collide_core::presence::Presence;
use collide_core::profile::{RepoInstructions, RoleConfig};
use collide_core::prompt::{PromptBody, PromptValues, phase_instruction};
use collide_core::resolve::{check_model_name, resolve_model_alias};
use collide_core::run_hosts::RunHosts;
use collide_core::state::{PauseCause, PhaseState, RunState, WorkspaceState};
use collide_core::workflow::{AgentPhase, OnCold, Prompt};
use quick_run::QuickRun;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// The refusals for a role that requires what `capabilities` does not promise (0.3, Capabilities): one message for each
/// unmet capability, naming the role, the capability and what the adapter said. Empty when every required capability
/// is `Yes`, and for a role that requires none.
pub fn check_role(role_name: &str, role: &Role, capabilities: &Capabilities) -> Vec<String> {
    match refuse_unmet_capabilities("claude", capabilities, &role.require) {
        Ok(()) => Vec::new(),
        Err(refusals) => refusals
            .iter()
            .map(|refusal| format!("the role `{role_name}` cannot run: {refusal}"))
            .collect(),
    }
}

/// The name of the one phase of a file-task run.
pub const PHASE_NAME: &str = "build";

/// The variable that carries the run's start, in microseconds since the epoch, beside [`crate::stop::RUN_MARKER`]: the
/// stop sweep passes over a process that began before the run did.
pub const RUN_START_MARKER: &str = "COLLIDE_RUN_START";

/// Where the base environment comes from: a wait of up to the given time for the first capture, then the newest one.
pub type BaseEnvSource = Arc<dyn Fn(Duration) -> Option<BaseEnvironment> + Send + Sync>;

/// What [`FileRuns`] is made of.
pub struct FileRunConfig {
    /// Where a run's phase is live, for the writes that wait for it ([`crate::write_guard`]).
    pub live: Arc<LivePhases>,
    pub runs_dir: PathBuf,
    /// The folder the runs' worktrees are made in, one folder for each run.
    pub workspaces_dir: PathBuf,
    /// The home directory `models.yaml` is read from: given, never read from the environment here.
    pub home: Option<String>,
    pub clocks: Arc<dyn Clocks + Send + Sync>,
    pub free_space: Arc<dyn FreeSpace + Send + Sync>,
    /// The floor for a run's board, read when the run is checked ([`crate::disk::FloorSource`]).
    pub floor: FloorSource,
    /// Added to the environment of every git command ([`BuiltinWorkspace::with_git_env`]).
    pub git_env: Vec<(String, String)>,
    pub base_env: BaseEnvSource,
    /// How long a run waits for the first capture of the base environment.
    pub capture_wait: Duration,
    pub log: Arc<dyn Fn(&str) + Send + Sync>,
    /// Where a run's context is kept for a restart.
    pub store: Arc<Store>,
    /// The Queue the runs' pauses put their items in, and the answers take them out of.
    pub queue: Arc<Queue>,
    /// How a limit's timer waits between two looks at the wall clock (`thread::sleep` in a running daemon). A test
    /// passes one that moves its clocks, as a sleeping machine does.
    pub sleep: Arc<dyn Fn(Duration) + Send + Sync>,
    /// How often a limit's timer looks at the wall clock.
    pub limit_poll: Duration,
    /// The least a run stays paused for a limit before the reset time resumes it, on the continuous clock.
    pub limit_min_pause: Duration,
    /// The always-recorded metrics: the run's span, its waits, its workspace's size and its fingerprint.
    pub metrics: Arc<Metrics>,
    /// The version of `claude` and its smoke check: a phase starts only on a binary that passes it.
    pub claude: Arc<ClaudeVersions>,
    /// The `collide` binary the daemon runs from, which every run's agent finds first on its `PATH`
    /// ([`collide_path`]). `None` where the daemon cannot say, and then the agent has no `collide`.
    pub collide_exe: Option<PathBuf>,
    /// The daemon's socket, which the agent's `collide` connects to: the sandbox lets the agent's Bash reach it.
    pub daemon_socket: PathBuf,
    /// The owner's CLI token file, which the sandbox keeps the agent from reading.
    pub token_file: PathBuf,
    /// The snapshot hook's program, `collide-guard` ([`crate::guard_hook::guard_beside`] the daemon's binary unless a
    /// test names one). `None` where the daemon cannot say, and then a phase does not start.
    pub guard_exe: Option<PathBuf>,
    /// How a board's toolchain cache is cloned from the person's caches ([`crate::toolchain_cache`]).
    pub cache_clone: Arc<dyn CloneTree + Send + Sync>,
}

/// The name of the folder in a run's own folder that the agent's `TMPDIR` names.
pub const RUN_TEMP_DIR: &str = "tmp";

/// The most bytes the path of a run's temp folder may have on Linux. Claude's sandbox puts its sockets there, named
/// `claude-http-<16 hex>.sock` (measured with 2.1.358), and a socket's path has at most 107 bytes. With a longer one
/// the sandbox does not start and every command of the agent is refused.
pub const MAX_RUN_TEMP_BYTES: usize = 107 - "/claude-socks-0123456789abcdef.sock".len();

/// Why Claude's sandbox cannot start with `run_temp` as the agent's temp folder, or `Ok`.
fn check_run_temp(run_temp: &Path) -> Result<(), String> {
    let len = run_temp.as_os_str().len();
    if !cfg!(target_os = "linux") || len <= MAX_RUN_TEMP_BYTES {
        return Ok(());
    }
    Err(format!(
        "the run's temp folder {} is {len} bytes long, and Claude's sandbox needs at most {MAX_RUN_TEMP_BYTES}: set {} to \
         a shorter folder and restart the daemon",
        run_temp.display(),
        crate::daemon::ROOT_ENV
    ))
}

/// The text of the turn that goes first to a session that was resumed: the stream ended mid-work, and the tool waits for
/// a user turn before it goes on (S1).
pub const RESUME_TURN: &str = "Continue where you left off.";

/// What waits on a person to raise the budget or stop the run, when held on a budget ask.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum BudgetWait {
    /// Start the next phase once the total budget is raised.
    Phase {
        name: String,
        round: u32,
        #[serde(default)]
        note: Option<String>,
    },
    /// Resume the paused session of the current phase once the budget is raised.
    Resume,
    /// Resume the current phase for its missing-sections retry once the total budget is raised.
    SectionRetry,
}

/// Suspended phase-point hook (`phase.before_start` or `phase.after_end`) waiting on a `QueueKind::Unverified`
/// decision. `index` is the binding to run next (`Retry` re-runs the suspended one; `Proceed` advances by 1), and
/// `state` carries `input.state.point` accumulated from earlier bindings at the same point.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct PointWait {
    pub point: collide_core::points::Point,
    pub index: usize,
    #[serde(default)]
    pub state: BTreeMap<String, Value>,
}

/// What a file-task run keeps in the store, so a restart can go on with it: what it was asked, the session of its agent,
/// where its worktree is, and what the session has cost. It is the daemon's own text, not a wire type.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RunContext {
    run: String,
    repo: String,
    task_file: Option<String>,
    alias: Option<String>,
    budget_usd: Option<f64>,
    task_text: String,
    /// The workflow's phase the run is at, and its round: `1` until the workflow comes back to it.
    #[serde(default = "first_phase")]
    phase: String,
    /// The round of each phase the run has entered.
    #[serde(default)]
    rounds: BTreeMap<String, u32>,
    /// `phase` was chosen when the one before it ended, and has not started: a daemon that finds it so starts it.
    #[serde(default)]
    phase_due: bool,
    /// A person asked to pause, and the run has not been held yet.
    #[serde(default)]
    pause_asked: bool,
    model: Option<ModelRef>,
    /// The model of a phase with no preference, and the preferences as they were at launch (`ts-0563-sp`): a running
    /// run keeps both whatever is chosen later.
    #[serde(default)]
    default_model: Option<ModelRef>,
    #[serde(default)]
    phase_models: BTreeMap<String, ModelRef>,
    /// The session's id, which the first attempt assigns and every later one resumes.
    session_id: String,
    /// The phase's `on_cold:`.
    #[serde(default)]
    on_cold: OnCold,
    /// The wall clock, in ms, when the session last paused or ended: its last prompt-cache write. `None` for a run from
    /// before it was kept, which is resumed.
    #[serde(default)]
    cache_written_ms: Option<u64>,
    /// What the sessions that a fresh one replaced had cost, which the new session's own count does not hold.
    #[serde(default)]
    replaced_spent_usd: f64,
    /// What the run was first asked, kept across re-prompts for the handoff note. Empty when it is `task_text`.
    #[serde(default)]
    goal: String,
    /// What each later attempt did with the session, and why.
    #[serde(default)]
    sessions: Vec<String>,
    /// The last rewind of the run's branch.
    #[serde(default)]
    rewound: Option<collide_core::owner::RunRewound>,
    /// The attempt that is starting assigns `session_id` and does not resume it.
    #[serde(skip)]
    fresh_session: bool,
    /// How many attempts the phase has had after the first: `0` until it is resumed.
    attempt: u32,
    /// What the session had cost when the phase last paused, in US dollars. The tool counts a session's cost across
    /// `--resume`, so this is the whole of it and never a sum of processes.
    spent_usd: f64,
    /// The run's state as the daemon last recorded it, which the next `run.transition` event is from.
    run_state: RunState,
    workspace_state: WorkspaceState,
    workspace_path: String,
    git_dir: Option<String>,
    branch: String,
    /// The `provisioning` event was written, so a launch that is tried again does not write it twice.
    workspace_recorded: bool,
    /// What a prompt run (`collide/quick`) records besides: its board, its task and the branch and commit it started
    /// from. Absent for a run of a task file. It stays in the store after the run ends, because accept, re-prompt and
    /// discard need the worktree, the branch and the session.
    #[serde(default)]
    quick: Option<QuickRun>,
    /// The folder's name under the workspaces folder, and the `workspace` of the workspace's events: the id of the run
    /// that made the worktree. `None` for a run that made its own. A re-prompt takes over the worktree of the run it
    /// follows, and keeps that name, so the worktree is one workspace.
    #[serde(default)]
    workspace_name: Option<String>,
    /// `collide run --config`: the run's own `config`, in place of the role's.
    #[serde(default)]
    config: Option<RoleConfig>,
    /// The commit a run that is not a prompt run (`quick` holds its own) made its worktree from, which the instruction
    /// files' warning compares with (ts-0104-gx).
    #[serde(default)]
    base_commit: Option<String>,
    /// Whether the run is headless or an interactive session in a PTY (0.11, New session).
    #[serde(default)]
    mode: RunMode,
    /// The guard mode the run started with and where it came from. `None` for a run from before they were kept.
    #[serde(default)]
    guard: Option<GuardChoice>,
    /// Whether a person is there to answer what would ask (ts-0251-fc). A run from before it was kept is `present`.
    #[serde(default)]
    presence: Presence,
    /// The names the scrub took out of the agent's environment at the phase's last start (ts-0247-vb), sorted, and
    /// never a value. Empty for a run from before they were kept.
    #[serde(default)]
    env_removed: Vec<String>,
    /// The secret-shaped names of the person's own Claude settings `env` that the phase's snapshot wrote blank at its
    /// last start (ts-0256-jw), sorted, never a value. Empty for a run from before they were kept.
    #[serde(default)]
    env_blanked: Vec<String>,
    /// The hosts the phase's agent may reach without asking, and the hosts left off with why, as of the phase's last
    /// start (ts-0248-nz). Empty for a run from before they were kept.
    #[serde(default)]
    hosts: RunHosts,
    /// The branches and tags of the main checkout as they were when the agent was about to start (ts-0258-ue). Kept in
    /// the stored context, so a daemon that starts again compares against the launch state. Taken out when the run's
    /// phase ends and is compared, so the stored context does not keep a list of every ref. `None` for a run from
    /// before it was kept, and then the end compares nothing.
    #[serde(default)]
    refs_at_launch: Option<RefsRead>,
    /// What the end found: the refs other than the run's own branch that the run changed, sorted by name. Empty for a
    /// run that changed none and for one from before they were kept.
    #[serde(default)]
    ref_findings: Vec<RefFinding>,
    /// Active phase role overrides when running a pack-defined phase (`reviewer`, `adjudicator`, `fixer`, `acceptance`).
    #[serde(default)]
    phase_role_name: Option<String>,
    #[serde(default)]
    phase_role: Option<Role>,
    #[serde(default)]
    phase_definition: Option<String>,
    #[serde(default)]
    phase_outputs: Vec<String>,
    #[serde(default)]
    phase_required_sections: Vec<String>,
    /// Review loop round budget backstop (defaults to 5; raised by "Allow N more rounds").
    #[serde(default)]
    review_budget_rounds: Option<u32>,
    /// Why the phase at hand has no prompt: its start is refused with this.
    #[serde(default)]
    prompt_error: Option<String>,
    /// The `human` phase the run is held at.
    #[serde(default)]
    human_phase: Option<String>,
    /// The next gate of the ended phase to run, while its gates have not all passed.
    #[serde(default)]
    gate_next: Option<usize>,
    /// The phase-point binding waiting on a `QueueKind::Unverified` decision (`phase.before_start` or
    /// `phase.after_end`).
    #[serde(default)]
    point_wait: Option<PointWait>,
    /// Set when the ended phase failed a write-restriction check (`readOnly` or `protectedPaths`) so `finish_quick`
    /// does not commit the rejected edits.
    #[serde(skip)]
    skip_leftover_commit: bool,
    /// Whether the current review round already retried once for missing required sections.
    #[serde(default)]
    review_section_retried: bool,
    /// Last `adjudicate` phase id (so `closing_fix` passes its `decision-state.json` to `next.ts`).
    #[serde(default)]
    last_adjudicate_phase_id: Option<String>,
    /// Read-only workspace baseline captured before launching a `readOnly: true` phase.
    #[serde(default)]
    read_only_head: Option<String>,
    #[serde(default)]
    read_only_status: Option<String>,
    /// Full workspace snapshot captured before launching a `readOnly: true` phase (0.7, 0.9).
    #[serde(default)]
    read_only_snapshot: Option<collide_core::engine::WorkspaceSnapshot>,
    /// Snapshot captured before launching a phase when any loaded pack has `protectedPaths` with `at: phase-end`.
    #[serde(default)]
    protected_snapshot: Option<collide_core::engine::WorkspaceSnapshot>,
    /// Repo-relative agent tool config paths edited in this run's range (0.3).
    #[serde(default)]
    config_edits: Vec<String>,
    /// Exact sorted list of agent tool config paths the person has acknowledged for integrate.
    #[serde(default)]
    config_ack_files: Vec<String>,
    /// Pending `ask_human` decision token when paused by the review loop.
    #[serde(default)]
    ask_token: Option<String>,
    #[serde(default)]
    ask_phase: Option<String>,
    /// Set during the single resume retry of an incomplete reviewer report so `phases.start` gets a fresh phase dir
    /// (`<phase>.finish`) while reading/writing the round's original report directory.
    #[serde(default)]
    report_dir_override: Option<String>,
    /// What waits on a person to raise the budget or stop the run, when held on a budget ask.
    #[serde(default)]
    budget_wait: Option<BudgetWait>,
    /// Extra budget granted to the current paused session's role cap (USD).
    #[serde(default)]
    session_budget_extra_usd: f64,
}

fn first_phase() -> String {
    PHASE_NAME.to_string()
}

/// Short folder stem for long workflow phase names so macOS Unix socket paths (`<runs_dir>/<run>/<phase>/shim/s`)
/// always stay within the 103-byte `SUN_LEN` limit even when `runs_dir` sits under `Application Support/Collide`.
fn short_phase_folder(phase: &str) -> &str {
    match phase {
        "review_a" => "r1a",
        "review_b" => "r1b",
        "adjudicate" => "adj",
        "closing_fix" => "cfix",
        "acceptance" => "acc",
        other => other,
    }
}

/// The name a round of a phase is kept under: its folder, its records and its events. The first round has the phase's
/// own (shortened) folder name, and a later one adds its number, so no round writes over another while keeping socket
/// paths under 103 bytes.
fn phase_id(phase: &str, round: u32) -> String {
    let stem = short_phase_folder(phase);
    match round {
        0 | 1 => stem.to_string(),
        later => {
            let short = if stem == "review" { "rev" } else { stem };
            format!("{short}.{later}")
        }
    }
}

/// The phase a name from [`phase_id`] or [`RunContext::phase_id`] belongs to, by its workflow name: `rev.2`,
/// `build.f` and `adj.2f` are `review`, `build` and `adjudicate`.
pub(crate) fn phase_of(id: &str) -> &str {
    let stem = match id.rsplit_once('.') {
        Some((stem, round))
            if round == "f" || round.trim_end_matches('f').parse::<u32>().is_ok() =>
        {
            stem
        }
        _ => id,
    };
    match stem {
        "r1a" => "review_a",
        "r1b" => "review_b",
        "rev" => "review",
        "adj" => "adjudicate",
        "cfix" => "closing_fix",
        "acc" => "acceptance",
        other => other,
    }
}

/// Whether a name is a round's second try at its report, which is not another round.
pub(crate) fn is_report_retry(id: &str) -> bool {
    phase_of(id) != id && id.ends_with('f')
}

fn report_retry_phase_id(phase: &str, round: u32) -> String {
    let short = if phase == "review" {
        "rev"
    } else {
        short_phase_folder(phase)
    };
    if round <= 1 {
        format!("{short}.f")
    } else {
        format!("{short}.{round}f")
    }
}

pub(super) fn cost_phase_id(
    phase: &str,
    round: u32,
    budget_wait: Option<&BudgetWait>,
    report_dir_override: Option<&str>,
    review_section_retried: bool,
) -> String {
    if matches!(budget_wait, Some(BudgetWait::SectionRetry)) {
        phase_id(phase, round)
    } else if report_dir_override.is_some() || review_section_retried {
        report_retry_phase_id(phase, round)
    } else {
        phase_id(phase, round)
    }
}

impl RunContext {
    fn phase_id(&self) -> String {
        let round = self.rounds.get(&self.phase).copied().unwrap_or(1);
        if self.report_dir_override.is_some() {
            report_retry_phase_id(&self.phase, round)
        } else {
            phase_id(&self.phase, round)
        }
    }

    /// The phase id whose recorded spend should be checked by `run_cost`. When held on `BudgetWait::SectionRetry`,
    /// `report_dir_override` has already switched [`Self::phase_id`] to the not-yet-started `<phase>.f`, so the
    /// recorded spend lives under the ended base phase. After `<phase>.f` completes, `report_dir_override` is cleared
    /// for routing/holds while `review_section_retried` stays true until `stage_phase`, so the completed retry's
    /// recorded spend still lives under `<phase>.f`.
    fn cost_phase_id(&self) -> String {
        let round = self.rounds.get(&self.phase).copied().unwrap_or(1);
        cost_phase_id(
            &self.phase,
            round,
            self.budget_wait.as_ref(),
            self.report_dir_override.as_deref(),
            self.review_section_retried,
        )
    }

    /// The workspace's name: the run's own id unless the run took over another run's worktree.
    fn workspace_name(&self) -> &str {
        self.workspace_name.as_deref().unwrap_or(&self.run)
    }

    /// The context of the run that takes `prior`'s place after a re-prompt: the same repository, model, session, branch
    /// and worktree, a new run and `quick` record, and `task_text` as the first turn. It is the session's next attempt,
    /// so it resumes the session by its id. `budget_usd` is what this run may spend, and none of it is spent yet: the
    /// tool counts its cap for the process it starts, not for the session, so the prior run's spend is not taken off.
    fn continuing(
        prior: &RunContext,
        run: &str,
        task_text: String,
        quick: QuickRun,
        budget_usd: Option<f64>,
        presence: Presence,
    ) -> RunContext {
        RunContext {
            run: run.to_string(),
            repo: prior.repo.clone(),
            task_file: None,
            alias: prior.alias.clone(),
            budget_usd,
            task_text,
            phase: prior.phase.clone(),
            rounds: BTreeMap::from([(prior.phase.clone(), 1)]),
            phase_due: false,
            pause_asked: false,
            model: prior.model.clone(),
            default_model: prior.default_model.clone(),
            phase_models: prior.phase_models.clone(),
            session_id: prior.session_id.clone(),
            on_cold: prior.on_cold,
            cache_written_ms: prior.cache_written_ms,
            replaced_spent_usd: 0.0,
            goal: prior.goal().to_string(),
            prompt_error: None,
            sessions: Vec::new(),
            rewound: None,
            fresh_session: false,
            attempt: prior.attempt + 1,
            spent_usd: 0.0,
            run_state: RunState::Running {},
            workspace_state: prior.workspace_state,
            workspace_path: prior.workspace_path.clone(),
            git_dir: prior.git_dir.clone(),
            branch: prior.branch.clone(),
            workspace_recorded: true,
            quick: Some(quick),
            workspace_name: Some(prior.workspace_name().to_string()),
            config: prior.config,
            base_commit: prior.base_commit.clone(),
            guard: prior.guard,
            mode: RunMode::Headless,
            presence,
            env_removed: Vec::new(),
            env_blanked: Vec::new(),
            hosts: RunHosts::default(),
            // A re-prompt is a launch of its own: its refs are read when its agent is about to start.
            refs_at_launch: None,
            ref_findings: Vec::new(),
            phase_role_name: None,
            phase_role: None,
            phase_definition: None,
            phase_outputs: Vec::new(),
            phase_required_sections: Vec::new(),
            review_budget_rounds: prior.review_budget_rounds,
            human_phase: None,
            gate_next: None,
            point_wait: None,
            skip_leftover_commit: false,
            review_section_retried: false,
            last_adjudicate_phase_id: None,
            read_only_head: None,
            read_only_status: None,
            read_only_snapshot: None,
            protected_snapshot: None,
            config_edits: Vec::new(),
            config_ack_files: Vec::new(),
            ask_token: None,
            ask_phase: None,
            report_dir_override: None,
            budget_wait: None,
            session_budget_extra_usd: 0.0,
        }
    }

    /// The role of the current phase: the workflow pack's role when set, else the built-in builder. Any role options
    /// set by the run's profile are applied on top.
    fn role(&self) -> Role {
        let mut role = self.phase_role.clone().unwrap_or_else(builder_role);
        if self.phase_role.is_none()
            && let Some(options) = self
                .quick
                .as_ref()
                .and_then(|quick| quick.profile_def())
                .and_then(|profile| profile.roles.get(BUILDER_ROLE_NAME))
        {
            collide_core::profile::apply_role_options(&mut role, options);
        }
        if self.config.is_some() {
            role.config = self.config;
        }
        role
    }

    /// The commit the instruction files are compared with: a prompt run's, or the one recorded at the worktree.
    fn base(&self) -> Option<&str> {
        match &self.quick {
            Some(quick) => Some(quick.base_commit.as_str()),
            None => self.base_commit.as_deref(),
        }
    }

    /// The first attempt assigns the session's id and every later one resumes it.
    fn session_start(&self) -> SessionStart {
        if self.attempt == 0 || self.fresh_session {
            SessionStart::Assign {
                uuid: self.session_id.clone(),
            }
        } else {
            SessionStart::Resume {
                id: self.session_id.clone(),
            }
        }
    }

    fn goal(&self) -> &str {
        if self.goal.is_empty() {
            &self.task_text
        } else {
            &self.goal
        }
    }

    #[cfg(test)]
    fn new_for_test(
        phase_role: Role,
        budget_usd: Option<f64>,
        replaced_spent_usd: f64,
        spent_usd: f64,
    ) -> Self {
        Self {
            run: "run-test".to_string(),
            repo: "/repo".to_string(),
            task_file: None,
            alias: None,
            budget_usd,
            task_text: String::new(),
            phase: first_phase(),
            rounds: BTreeMap::new(),
            phase_due: false,
            pause_asked: false,
            model: None,
            default_model: None,
            phase_models: BTreeMap::new(),
            session_id: "sess".to_string(),
            on_cold: OnCold::default(),
            cache_written_ms: None,
            replaced_spent_usd,
            goal: String::new(),
            prompt_error: None,
            sessions: Vec::new(),
            rewound: None,
            fresh_session: false,
            attempt: 1,
            spent_usd,
            run_state: RunState::Paused {
                cause: PauseCause::AskHuman,
            },
            workspace_state: WorkspaceState::Idle,
            workspace_path: "/ws".to_string(),
            git_dir: None,
            branch: "collide/run-test".to_string(),
            workspace_recorded: true,
            quick: None,
            workspace_name: None,
            config: None,
            base_commit: None,
            guard: None,
            mode: RunMode::Headless,
            presence: Presence::default(),
            env_removed: Vec::new(),
            env_blanked: Vec::new(),
            hosts: RunHosts::default(),
            refs_at_launch: None,
            ref_findings: Vec::new(),
            phase_role_name: None,
            phase_role: Some(phase_role),
            phase_definition: None,
            phase_outputs: Vec::new(),
            phase_required_sections: Vec::new(),
            review_budget_rounds: None,
            human_phase: None,
            gate_next: None,
            point_wait: None,
            skip_leftover_commit: false,
            review_section_retried: false,
            last_adjudicate_phase_id: None,
            read_only_head: None,
            read_only_status: None,
            read_only_snapshot: None,
            protected_snapshot: None,
            config_edits: Vec::new(),
            config_ack_files: Vec::new(),
            ask_token: None,
            ask_phase: None,
            report_dir_override: None,
            budget_wait: None,
            session_budget_extra_usd: 0.0,
        }
    }

    fn budget_left(&self) -> Option<f64> {
        self.budget_usd.map(|budget| budget - self.spent_usd)
    }
}

/// Which of a phase's two heads [`FileRuns::record_head`] keeps.
#[derive(Clone, Copy)]
enum Head {
    Start,
    End,
}

/// A run the daemon drives: its worktree and what it keeps of it. One lock for both, held while the run starts, resumes
/// or ends, so the phase's end hook waits for a start that has not finished.
struct Live {
    workspace: BuiltinWorkspace,
    ctx: RunContext,
}

/// Why [`FileRuns::answer`] did not answer an item.
#[derive(Debug, PartialEq, Eq)]
pub enum AnswerError {
    /// The Queue holds no such item.
    NotFound(String),
    /// The item does not take that kind of answer.
    Invalid(String),
}

/// The file-task runs of a daemon: their pauses, their resumes and the Queue items the pauses made.
pub struct FileRuns {
    on_cold: Mutex<OnCold>,
    config: FileRunConfig,
    live: Mutex<HashMap<String, Arc<Mutex<Live>>>>,
    /// A cancel flag for each run that has a timer waiting for its limit's reset.
    timers: Mutex<HashMap<String, Arc<AtomicBool>>>,
    timer_threads: Mutex<Vec<JoinHandle<()>>>,
    closed: AtomicBool,
    counter: AtomicU64,
    /// Each run's presence. Apart from `live` so a phase's watcher reads it without taking a run's lock, which a start
    /// holds while it waits on that watcher.
    presences: Mutex<HashMap<String, Presence>>,
    /// The hosts that serve git for each run, as of its phase's last start. Apart from `live` for the reason
    /// `presences` is: a host request is read on a phase's watcher.
    git_hosts: Mutex<HashMap<String, Vec<String>>>,
    /// The runs that wait for a board's toolchain cache, by board id. A board with an entry has a thread making its
    /// cache, so a run that starts during the clone joins the entry and never starts a second clone. The thread takes
    /// the entry out when the cache is made.
    cache_waits: Mutex<HashMap<String, Vec<String>>>,
    /// The runs that have a gate running now.
    gates_running: Mutex<HashMap<String, PathBuf>>,
    /// The boards whose cache is being cleared ([`FileRuns::hold_cache`]).
    cache_clearing: Mutex<HashSet<String>>,
    /// Maps `(board, task_key)` to the live run currently holding it, so two concurrent starts cannot both claim the
    /// same task even when the workflow has no `on_start` status move.
    claims: Mutex<BTreeMap<(String, String), String>>,
    /// Held while accept merges into a checkout, so two accepts never meet in git's own lock.
    merging: Mutex<()>,
    /// The worktrees accept and discard remove, which the corpus reads.
    leaving: Arc<Leaving>,
    /// Reads and moves non-scratch board tasks (e.g. `plan:`, `github:`), wired by the daemon once sources are up.
    task_ops: std::sync::OnceLock<Arc<dyn quick_run::BoardTaskOps>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn problem(message: impl Into<String>) -> LaunchProblem {
    LaunchProblem {
        task: None,
        message: message.into(),
    }
}

/// A board's cache held for clearing ([`FileRuns::hold_cache`]).
pub struct CacheHold<'a> {
    runs: &'a FileRuns,
    board: String,
}

impl Drop for CacheHold<'_> {
    fn drop(&mut self) {
        locked(&self.runs.cache_clearing).remove(&self.board);
    }
}

/// How a toolchain cache that could not be made halts a start: a floor under the free space pauses it for disk, and
/// anything else refuses it, naming the cache.
fn cache_halt(error: CacheError) -> Halt {
    match error {
        CacheError::Disk(pause) => Halt::Disk(pause),
        CacheError::Failed(message) => {
            Halt::from(problem(format!("the board's toolchain cache: {message}")))
        }
    }
}

/// Where a start stopped: refused with its problems, paused for disk (the run exists and is `paused: disk`), or
/// held at a `phase.before_start` hook that answered `unverified`.
#[derive(Clone)]
enum Halt {
    Refused(Vec<LaunchProblem>),
    Disk(DiskPause),
    Unverified {
        wait: PointWait,
        gate: String,
        message: String,
    },
}

/// What [`FileRuns::prepare_start`] built: the launch request and line, the agent's environment, the `claude` it found
/// and the version the gate read, with the run's folders.
struct Prepared {
    request: LaunchRequest,
    launch: LaunchSpec,
    env: BTreeMap<String, String>,
    program: PathBuf,
    version: Option<ClaudeVersion>,
    run_dir: PathBuf,
    /// The person's own Claude settings as the launch line loads them, `None` when they could not be read.
    user: Option<UserConfig>,
}

/// How a start that did not halt went: the phase started, or the run has to wait for its board's toolchain cache,
/// which is made in the background ([`FileRuns::wait_for_cache`]).
enum Launched {
    Started,
    WaitingForCache,
}

impl From<LaunchProblem> for Halt {
    fn from(problem: LaunchProblem) -> Halt {
        Halt::Refused(vec![problem])
    }
}

/// What a run is made of once its request is checked, whatever the request was.
struct Begin {
    repo: String,
    task_file: Option<String>,
    alias: Option<String>,
    budget_usd: Option<f64>,
    task_text: String,
    /// The start phase's prompt template, which goes before `task_text` in the first turn.
    start_template: Option<String>,
    model: Option<ModelRef>,
    quick: Option<QuickRun>,
    /// The context of the run this one re-prompts: the new run takes over its worktree and resumes its session.
    follows: Option<RunContext>,
    /// `collide run --config`, kept in the run's context.
    config: Option<RoleConfig>,
    /// The guard mode the run starts with, kept in the run's context and recorded on its record. Nothing acts on it
    /// yet: `ts-0249-zx` makes it change what the agent is allowed.
    guard: Option<GuardChoice>,
    /// Whether the run is headless or an interactive session in a PTY (0.11, New session).
    mode: RunMode,
    /// Whether a person is there to answer what would ask, kept in the run's context. A re-prompt's is its own.
    presence: Presence,
}

fn limit_item_id(run: &str) -> String {
    format!("{run}-limit")
}

fn budget_item_id(run: &str) -> String {
    format!("{run}-budget")
}

fn disk_item_id(run: &str) -> String {
    format!("{run}-disk")
}

fn agent_setup_item_id(run: &str) -> String {
    format!("{run}-agent-setup")
}

fn answer_kind(answer: &QueueAnswer) -> AnswerKind {
    match answer {
        QueueAnswer::Permission { .. } => AnswerKind::Permission,
        QueueAnswer::Text { .. } => AnswerKind::Text,
        QueueAnswer::Proceed {} => AnswerKind::Proceed,
        QueueAnswer::Stop {} => AnswerKind::Stop,
        QueueAnswer::Retry {} => AnswerKind::Retry,
        QueueAnswer::RaiseCap { .. } => AnswerKind::RaiseCap,
        QueueAnswer::Accept {} => AnswerKind::Accept,
        QueueAnswer::Discard {} => AnswerKind::Discard,
        QueueAnswer::Reprompt { .. } => AnswerKind::Reprompt,
        QueueAnswer::Acknowledge {} => AnswerKind::Acknowledge,
        QueueAnswer::Resume {} => AnswerKind::Resume,
        QueueAnswer::Dismiss {} => AnswerKind::Dismiss,
        QueueAnswer::Host { .. } => AnswerKind::Host,
    }
}

/// Where a run id (`run-<ms>-<n>`) falls in the order runs were made, so the newest sorts last. An id of another shape
/// sorts before every such id.
fn run_order(run: &str) -> (u64, u64) {
    let mut parts = run.strip_prefix("run-").unwrap_or("").splitn(2, '-');
    let mut next = || parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
    (next(), next())
}

/// Where this daemon's count of runs begins. Two daemons can start a run in the same millisecond, and a stop finds a
/// run's processes by its id: with one id for both, the stop of one would reach the other's agent. It is a short number,
/// because the id is part of a socket's path ([`crate::daemon::MAX_SOCKET_PATH_BYTES`]).
fn first_count() -> u64 {
    let mut bytes = [0u8; 2];
    // Without randomness the ids are still this daemon's own.
    let _ = crate::os::random_bytes(&mut bytes);
    u64::from(u16::from_be_bytes(bytes)) % 1000
}

impl FileRuns {
    /// The runs of an earlier daemon are read back from the store, so the end of a phase that finished while no daemon
    /// ran still ends its run. A context that cannot be read is logged and left out.
    /// The worktrees this service is removing or has removed.
    pub fn leaving(&self) -> Arc<Leaving> {
        self.leaving.clone()
    }

    pub fn new(config: FileRunConfig) -> FileRuns {
        let mut live = HashMap::new();
        let mut presences = HashMap::new();
        let mut git_hosts = HashMap::new();
        let mut claims = BTreeMap::new();
        match config.store.run_contexts() {
            Ok(rows) => {
                for (run, json) in rows {
                    match serde_json::from_str::<RunContext>(&json) {
                        Ok(ctx) => {
                            let workspace = restored_workspace(&config, &ctx);
                            // A run left in use by a daemon that ended is live again in the same checkout.
                            if ctx.workspace_state == WorkspaceState::InUse {
                                config
                                    .live
                                    .started(&run, Path::new(&ctx.workspace_path), false);
                            }
                            if matches!(
                                ctx.run_state,
                                RunState::Running {}
                                    | RunState::Paused { .. }
                                    | RunState::Integrating {}
                            ) && let Some(quick) = &ctx.quick
                            {
                                claims.insert(
                                    (quick.board.clone(), quick.task.clone()),
                                    run.clone(),
                                );
                            }
                            presences.insert(run.clone(), ctx.presence);
                            git_hosts.insert(run.clone(), ctx.hosts.git_hosts.clone());
                            live.insert(run, Arc::new(Mutex::new(Live { workspace, ctx })));
                        }
                        Err(error) => {
                            (config.log)(&format!(
                                "run {run}: its context is not readable: {error}"
                            ));
                        }
                    }
                }
            }
            Err(error) => (config.log)(&format!("the runs' contexts could not be read: {error}")),
        }
        FileRuns {
            on_cold: Mutex::default(),
            config,
            live: Mutex::new(live),
            timers: Mutex::new(HashMap::new()),
            timer_threads: Mutex::new(Vec::new()),
            closed: AtomicBool::new(false),
            counter: AtomicU64::new(first_count()),
            presences: Mutex::new(presences),
            git_hosts: Mutex::new(git_hosts),
            cache_waits: Mutex::new(HashMap::new()),
            gates_running: Mutex::new(HashMap::new()),
            cache_clearing: Mutex::new(HashSet::new()),
            claims: Mutex::new(claims),
            merging: Mutex::new(()),
            leaving: Arc::default(),
            task_ops: std::sync::OnceLock::new(),
        }
    }

    /// Installs the daemon's board-source bridge so `run.preview` and `run.start` can read and move non-scratch tasks.
    /// The `on_cold:` of the phase the next runs start. The built-in builder's is `resume`, and nothing but a test sets
    /// another until the engine launches a board's workflow (Stage 9a).
    pub fn set_on_cold(&self, on_cold: OnCold) {
        *locked(&self.on_cold) = on_cold;
    }

    pub fn set_task_ops(&self, ops: Arc<dyn quick_run::BoardTaskOps>) {
        let _ = self.task_ops.set(ops);
    }

    /// The worktree of `run` and the git folder Collide recorded for it, when both are there. A worktree with no
    /// recorded git folder is `None`: no git is run in it.
    pub fn worktree_of(&self, run: &str) -> Option<(PathBuf, PathBuf)> {
        let path = self.workspace_path(run)?;
        let live = self.live_of(run)?;
        let git_dir = locked(&live).ctx.git_dir.clone()?;
        Some((path, PathBuf::from(git_dir)))
    }

    /// The worktree of `run`, when it has been made: the folder the run's workspace is in. `None` for a name that is no
    /// run's (the name is a path part, so a name that is not a plain one is refused here).
    pub fn workspace_path(&self, run: &str) -> Option<PathBuf> {
        PhaseKey::new(run, PHASE_NAME).ok()?;
        // A run that took over another's worktree has that run's folder.
        let name = self.live_of(run).map_or_else(
            || run.to_string(),
            |live| locked(&live).ctx.workspace_name().to_string(),
        );
        let path = self.config.workspaces_dir.join(name);
        path.is_dir().then_some(path)
    }

    /// Whether a running live run is headless or an interactive session, when known here.
    pub fn run_mode(&self, run: &str) -> Option<RunMode> {
        let live = locked(&self.live).get(run)?.clone();
        let live = locked(&live);
        matches!(live.ctx.run_state, RunState::Running {}).then_some(live.ctx.mode)
    }

    /// The run whose workspace is the worktree at `path`, or `None` when no run's is (the owner records each run's
    /// workspace, so a worktree someone else made has no run). When a re-prompt took over a worktree, several runs
    /// share it and the newest is named: the run that most recently worked in it.
    pub fn run_of_workspace(&self, path: &Path) -> Option<String> {
        let wanted = crate::os::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        // The table's lock is let go before any run's is taken: a start holds its run's lock and then takes the
        // table's, so taking them the other way round could deadlock. `recover` does the same.
        let runs: Vec<(String, Arc<Mutex<Live>>)> = locked(&self.live)
            .iter()
            .map(|(run, live)| (run.clone(), live.clone()))
            .collect();
        runs.into_iter()
            .filter(|(_, live)| {
                let folder = self
                    .config
                    .workspaces_dir
                    .join(locked(live).ctx.workspace_name());
                crate::os::fs::canonicalize(&folder).unwrap_or(folder) == wanted
            })
            .map(|(run, _)| run)
            .max_by_key(|run| run_order(run))
    }

    /// The questions runs asked about any of `tasks` on `board`, newest first (0.8, Question). Permission prompts are
    /// never stored or returned.
    pub fn task_questions(&self, board: &str, tasks: &[String]) -> Vec<RunQuestion> {
        match self.config.store.run_questions_for_tasks(board, tasks) {
            Ok(questions) => questions,
            Err(error) => {
                self.log(&format!("run questions were not read: {error}"));
                Vec::new()
            }
        }
    }

    fn open_question_seq(&self, id: &str) -> Option<i64> {
        match self.config.store.open_question_seq(id) {
            Ok(seq) => seq,
            Err(error) => {
                self.log(&format!("question {id}: open seq was not read: {error}"));
                None
            }
        }
    }

    fn save_question_answer(
        &self,
        id: &str,
        answer: &str,
        answered_by: &str,
    ) -> Option<i64> {
        let seq = self.open_question_seq(id)?;
        let now_ms = self.now_ms();
        match self
            .config
            .store
            .answer_question_seq(seq, answer, answered_by, now_ms)
        {
            Ok(true) => Some(seq),
            Ok(false) => None,
            Err(error) => {
                self.log(&format!(
                    "question {id}: its answer was not stored: {error}"
                ));
                None
            }
        }
    }

    fn clear_question_answer(&self, seq: i64, id: &str) {
        if let Err(error) = self.config.store.clear_question_answer_seq(seq) {
            self.log(&format!(
                "question {id}: its answer was not cleared after refusal: {error}"
            ));
        }
    }

    /// Exports one stored question row (`seq`) to its task's source when `questions.keep` is `notes` or `items`
    /// and the row has not already been kept.
    pub fn export_question_seq(&self, phases: &Phases, seq: i64) {
        let Some(ops) = self.task_ops.get() else {
            return;
        };
        let (board, question, kept_ms) = match self.config.store.question_by_seq(seq) {
            Ok(Some(row)) => row,
            Ok(None) => return,
            Err(error) => {
                self.log(&format!("question seq {seq}: could not be read: {error}"));
                return;
            }
        };
        if kept_ms.is_some() {
            return;
        }
        let board = if board.is_empty() {
            match self.config.store.run(&question.run) {
                Ok(Some(run)) => run.board.unwrap_or_default(),
                _ => String::new(),
            }
        } else {
            board
        };
        if board.is_empty() {
            return;
        }
        match ops.keep_question(phases, &board, &question) {
            Ok(true) => {
                if let Err(error) = self.config.store.mark_question_kept(seq, self.now_ms()) {
                    self.log(&format!(
                        "question {}: kept marker was not stored: {error}",
                        question.id
                    ));
                }
            }
            Ok(false) => {}
            Err(error) => {
                self.log(&format!(
                    "question {}: was not kept on source: {error}",
                    question.id
                ));
            }
        }
    }

    /// Applies `questions.keep` when `run` finishes: deletes rows for `none`, or exports any unanswered / unkept
    /// questions for `notes` and `items`.
    fn finish_run_questions(&self, phases: &Phases, run: &str, quick: Option<&QuickRun>) {
        let (board, task) = match quick {
            Some(quick) => (quick.board.clone(), quick.task.clone()),
            None => match self.config.store.run(run) {
                Ok(Some(row)) => (
                    row.board.unwrap_or_default(),
                    row.tasks
                        .first()
                        .map(|t| t.key.clone())
                        .unwrap_or_default(),
                ),
                _ => return,
            },
        };
        if board.is_empty() || task.is_empty() {
            return;
        }
        let Some(ops) = self.task_ops.get() else {
            return;
        };
        match ops.questions_keep(&board, &task) {
            collide_core::questions::QuestionsKeep::None => {
                if let Err(error) = self.config.store.delete_run_questions(run) {
                    self.log(&format!(
                        "run {run}: questions were not removed for questions.keep=none: {error}"
                    ));
                }
            }
            collide_core::questions::QuestionsKeep::Local => {}
            collide_core::questions::QuestionsKeep::Notes
            | collide_core::questions::QuestionsKeep::Items => {
                let pending = match self.config.store.unkept_questions_for_run(run) {
                    Ok(rows) => rows,
                    Err(error) => {
                        self.log(&format!(
                            "run {run}: unkept questions could not be read: {error}"
                        ));
                        return;
                    }
                };
                for (seq, question) in pending {
                    match ops.keep_question(phases, &board, &question) {
                        Ok(true) => {
                            if let Err(error) =
                                self.config.store.mark_question_kept(seq, self.now_ms())
                            {
                                self.log(&format!(
                                    "question {}: kept marker was not stored: {error}",
                                    question.id
                                ));
                            }
                        }
                        Ok(false) => {}
                        Err(error) => {
                            self.log(&format!(
                                "question {}: was not kept on source at run end: {error}",
                                question.id
                            ));
                        }
                    }
                }
            }
        }
    }

    /// The Queue items, those of `run` when it is given.
    pub fn queue_items(&self, run: Option<&str>) -> Vec<QueueItem> {
        let now_ms = self.now_ms();
        self.config
            .queue
            .list(run)
            .into_iter()
            .map(|mut item| {
                if item.cache.is_none()
                    && item.run.is_some()
                    && crate::cache_handoff::tracks_cache_window(item.kind)
                {
                    item.cache = Some(crate::cache_handoff::cache_window_since(
                        item.since_ms,
                        now_ms,
                        crate::cache_handoff::PROMPT_CACHE_TTL_SECS,
                    ));
                }
                item
            })
            .collect()
    }

    fn log(&self, text: &str) {
        (self.config.log)(text);
    }

    fn now_ms(&self) -> u64 {
        self.config.clocks.read(Clock::Wall).nanos / 1_000_000
    }

    fn live_of(&self, run: &str) -> Option<Arc<Mutex<Live>>> {
        locked(&self.live).get(run).cloned()
    }

    /// Ends the timers: each stops within one poll, and this waits for them. The runs go on in their shims.
    pub fn shutdown(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let handles = std::mem::take(&mut *locked(&self.timer_threads));
        for handle in handles {
            let _ = handle.join();
        }
    }

    /// Starts a run. `Ok` is the run's id, for a run that is running and for one that is paused for disk; `Err` is every
    /// problem that kept it from starting (the run is then recorded `failed` if it got as far as being recorded).
    pub fn start(
        self: &Arc<Self>,
        phases: &Phases,
        params: &RunStartFileParams,
    ) -> Result<String, Vec<LaunchProblem>> {
        let mut problems = Vec::new();
        let checked = self.check(params, &mut problems);
        let Some((task_text, model)) = checked.filter(|_| problems.is_empty()) else {
            return Err(problems);
        };
        // A file run has no board and no launch choice: the user's default is all that can apply.
        let guard = match guard_mode::resolve(
            self.config.home.as_deref().map(Path::new),
            None,
            None,
            false,
        ) {
            Ok(guard) => Some(guard),
            Err(message) => return Err(vec![problem(message)]),
        };
        let begin = Begin {
            repo: params.repo.clone(),
            task_file: Some(params.task_file.clone()),
            alias: params.alias.clone(),
            budget_usd: params.budget_usd,
            task_text,
            start_template: None,
            model,
            quick: None,
            follows: None,
            config: params.config,
            guard,
            mode: RunMode::Headless,
            // A file run has no launch to say "don't wait for me": a person is present, as `collide run` waits.
            presence: Presence::Present,
        };
        self.begin(phases, begin, &|_| Ok(()))
    }

    /// What every kind of run does once its request is checked: waits for the base environment, records the run, calls
    /// `linked` (which a prompt run uses to link its board and task and to claim the task), then makes the worktree
    /// and starts the phase. A `linked` that refuses ends the run `failed`, as a start that is refused later does.
    fn begin(
        self: &Arc<Self>,
        phases: &Phases,
        begin: Begin,
        linked: &dyn Fn(&str) -> Result<(), Vec<LaunchProblem>>,
    ) -> Result<String, Vec<LaunchProblem>> {
        let Some(base) = (self.config.base_env)(self.config.capture_wait) else {
            return Err(vec![problem(
                "the base environment was not captured in time, so no phase can start",
            )]);
        };
        let session_id =
            new_uuid().map_err(|error| vec![problem(format!("making a session id: {error}"))])?;
        let run = format!(
            "run-{}-{}",
            self.now_ms(),
            self.counter.fetch_add(1, Ordering::SeqCst)
        );
        let workspace_path = self.config.workspaces_dir.join(&run);
        let phase = begin
            .quick
            .as_ref()
            .and_then(QuickRun::start_phase)
            .unwrap_or(PHASE_NAME)
            .to_string();
        // A launch that names a model keeps it for every phase.
        let phase_models = if begin.alias.is_none() && begin.follows.is_none() {
            self.launch_phase_models()
        } else {
            BTreeMap::new()
        };
        let phase_model = phase_models.get(&phase).cloned();
        // The task stays the run's goal, which later phases and the handoff note are given.
        let (task_text, goal) = match (&begin.start_template, &begin.quick) {
            (Some(template), Some(quick)) => {
                let phase_dir = self.config.runs_dir.join(&run).join(&phase);
                let instruction = phase_instruction(
                    PromptBody::Template(template),
                    &PromptValues {
                        launch: &quick.launch,
                        round: 1,
                        instance: None,
                        phase_dir: &phase_dir.to_string_lossy(),
                    },
                )
                .map_err(|error| vec![problem(format!("the prompt of `{phase}`: {error}"))])?;
                (
                    format!("{instruction}\n\n---\n\n{}", begin.task_text),
                    begin.task_text,
                )
            }
            _ => (begin.task_text, String::new()),
        };
        let review_budget_rounds = begin
            .quick
            .as_ref()
            .and_then(|quick| quick.launch.get("review_budget")?.as_u64())
            .and_then(|rounds| u32::try_from(rounds).ok());
        let ctx = match (&begin.follows, &begin.quick) {
            (Some(prior), Some(quick)) => RunContext::continuing(
                prior,
                &run,
                task_text,
                quick.clone(),
                begin.budget_usd,
                begin.presence,
            ),
            _ => RunContext {
                run: run.clone(),
                repo: begin.repo,
                task_file: begin.task_file,
                alias: begin.alias,
                budget_usd: begin.budget_usd,
                task_text,
                rounds: BTreeMap::from([(phase.clone(), 1)]),
                phase,
                phase_due: false,
                pause_asked: false,
                model: phase_model.or_else(|| begin.model.clone()),
                default_model: begin.model,
                phase_models,
                session_id,
                on_cold: *locked(&self.on_cold),
                cache_written_ms: None,
                replaced_spent_usd: 0.0,
                goal,
                sessions: Vec::new(),
                rewound: None,
                fresh_session: false,
                attempt: 0,
                spent_usd: 0.0,
                run_state: RunState::Running {},
                workspace_state: WorkspaceState::Provisioning,
                workspace_path: workspace_path.to_string_lossy().into_owned(),
                git_dir: None,
                branch: format!("collide/{run}"),
                workspace_recorded: false,
                quick: begin.quick,
                workspace_name: None,
                config: begin.config,
                base_commit: None,
                prompt_error: None,
                guard: begin.guard,
                mode: begin.mode,
                presence: begin.presence,
                env_removed: Vec::new(),
                env_blanked: Vec::new(),
                hosts: RunHosts::default(),
                refs_at_launch: None,
                ref_findings: Vec::new(),
                phase_role_name: None,
                phase_role: None,
                phase_definition: None,
                phase_outputs: Vec::new(),
                phase_required_sections: Vec::new(),
                review_budget_rounds,
                human_phase: None,
                gate_next: None,
                point_wait: None,
                skip_leftover_commit: false,
                review_section_retried: false,
                last_adjudicate_phase_id: None,
                read_only_head: None,
                read_only_status: None,
                read_only_snapshot: None,
                protected_snapshot: None,
                config_edits: Vec::new(),
                config_ack_files: Vec::new(),
                ask_token: None,
                ask_phase: None,
                report_dir_override: None,
                budget_wait: None,
                session_budget_extra_usd: 0.0,
            },
        };
        // Initialize start-phase role/model/outputs from the workflow table (e.g. `collide/review-agy`'s `agy-builder`).
        let mut ctx = ctx;
        if let Err(error) = self.init_start_phase(&mut ctx) {
            return Err(vec![problem(error)]);
        }
        locked(&self.presences).insert(run.clone(), ctx.presence);
        if let Err(error) = self.record_run(phases, &run, None, RunState::Running {}) {
            return Err(vec![problem(format!("recording the run: {error}"))]);
        }
        if let Some(task_file) = &ctx.task_file
            && let Err(error) = self.config.store.set_run_task_file(&run, task_file)
        {
            self.log(&format!(
                "run {run}: its task file was not recorded: {error}"
            ));
        }
        let workspace = restored_workspace(&self.config, &ctx);
        let live = Arc::new(Mutex::new(Live { workspace, ctx }));
        // In the table before the phase starts, so a phase that ends at once finds its run.
        locked(&self.live).insert(run.clone(), live.clone());
        let mut live = locked(&live);
        let launched = linked(&run)
            .map_err(Halt::Refused)
            .and_then(|()| self.launch(phases, &run, &mut live, &base));
        self.sync(&mut live);
        let halted = self.settle_wait(phases, &mut live, launched);
        match halted {
            Ok(()) => Ok(run),
            Err(Halt::Disk(pause)) => {
                self.pause_for_disk(phases, &mut live, &pause);
                Ok(run)
            }
            Err(Halt::Unverified {
                wait,
                gate,
                message,
            }) => {
                self.pause_for_point_unverified(phases, &mut live, wait, &gate, &message);
                Ok(run)
            }
            Err(Halt::Refused(problems)) => {
                self.fail(phases, &mut live);
                // A refused run has no Queue item to discard it, so the worktree made for it goes now. One taken over
                // from the run a re-prompt follows holds that run's work, and stays.
                if live.ctx.workspace_name() == run
                    && let Err(error) = self.remove_unkept_worktree(phases, &mut live)
                {
                    self.log(&format!("run {run}: {error}"));
                }
                if let Some(quick) = &live.ctx.quick {
                    self.release_claim(&quick.board, &quick.task, &run);
                }
                locked(&self.live).remove(&run);
                for each in &problems {
                    self.log(&format!("run {run}: did not start: {}", each.message));
                }
                Err(problems)
            }
        }
    }

    /// The checks that need no daemon state: the paths, the role and the alias. Returns the task text and the model.
    fn check(
        &self,
        params: &RunStartFileParams,
        problems: &mut Vec<LaunchProblem>,
    ) -> Option<(String, Option<ModelRef>)> {
        if !Path::new(&params.repo).is_absolute() || !Path::new(&params.repo).is_dir() {
            problems.push(problem(format!(
                "the repository {:?} is not a folder (give an absolute path)",
                params.repo
            )));
        }
        let text = match read_task(&params.task_file) {
            Ok(text) => Some(text),
            Err(message) => {
                problems.push(problem(message));
                None
            }
        };
        let model = self.check_agent(params.alias.as_deref(), params.budget_usd, problems);
        Some((text?, model))
    }

    /// The preferred models a new run takes with it. What cannot be read or used is logged and left out.
    fn launch_phase_models(&self) -> BTreeMap<String, ModelRef> {
        let mapping = match load_user_models(self.config.home.as_deref()) {
            Ok(models) => models.mapping_for("claude"),
            // The launch has refused this already, for its own model.
            Err(_) => return BTreeMap::new(),
        };
        match preferred_models(&self.config.runs_dir, &mapping) {
            Ok((models, refused)) => {
                for entry in refused {
                    self.log(&format!(
                        "phase_models.json entry `{entry}` is not a model name; using default"
                    ));
                }
                models
            }
            Err(err) => {
                self.log(&format!("phase_models.json ignored: {err}"));
                BTreeMap::new()
            }
        }
    }

    /// The checks every run's agent shares: the role's `require` ([`check_role`]), the model alias and the budget.
    /// Returns the model, which is `None` for a role with no model and for an alias that did not resolve (the problem
    /// is then in `problems`).
    fn check_agent(
        &self,
        alias: Option<&str>,
        budget_usd: Option<f64>,
        problems: &mut Vec<LaunchProblem>,
    ) -> Option<ModelRef> {
        self.check_agent_with_profile(alias, budget_usd, None, problems)
    }

    fn check_agent_with_profile(
        &self,
        alias: Option<&str>,
        budget_usd: Option<f64>,
        profile: Option<&collide_core::profile::Profile>,
        problems: &mut Vec<LaunchProblem>,
    ) -> Option<ModelRef> {
        let mut role = builder_role();
        if let Some(options) = profile.and_then(|p| p.roles.get(BUILDER_ROLE_NAME)) {
            collide_core::profile::apply_role_options(&mut role, options);
        }
        for message in check_role(BUILDER_ROLE_NAME, &role, &capabilities()) {
            problems.push(problem(message));
        }
        let effective_alias = alias.or(role.model.as_deref());
        let model = match effective_alias {
            None => None,
            Some(chosen) => match load_user_models(self.config.home.as_deref()) {
                Err(error) => {
                    problems.push(problem(error.to_string()));
                    None
                }
                Ok(models) => {
                    let mapping = models.mapping_for("claude");
                    if profile.is_some_and(|p| p.models.contains_key(chosen)) {
                        if let Err(error) = collide_core::profile::resolve_profile_model(
                            chosen, profile, &mapping, None,
                        ) {
                            problems.push(problem(error.to_string()));
                        }
                        None
                    } else {
                        match collide_core::resolve::resolve_model_alias(chosen, &mapping, None) {
                            Ok(model) => Some(model),
                            Err(error) => {
                                problems.push(problem(error.to_string()));
                                None
                            }
                        }
                    }
                }
            },
        };
        if let Some(message) = budget_problem(budget_usd) {
            problems.push(problem(message));
        }
        model
    }

    /// Copies the workspace's state into the context and stores it.
    fn sync(&self, live: &mut Live) {
        live.ctx.workspace_state = live.workspace.state();
        if let Some(location) = live.workspace.location() {
            live.ctx.workspace_path = location.path;
            live.ctx.git_dir = Some(location.git_dir);
        }
        self.save(&live.ctx);
    }

    fn save(&self, ctx: &RunContext) {
        match serde_json::to_string(ctx) {
            Ok(json) => {
                if let Err(error) = self.config.store.set_run_context(&ctx.run, &json) {
                    self.log(&format!(
                        "run {}: its context was not stored: {error}",
                        ctx.run
                    ));
                }
            }
            Err(error) => self.log(&format!(
                "run {}: its context is not JSON: {error}",
                ctx.run
            )),
        }
    }

    /// Makes the worktree if it is not made, starts the workspace's phase, and starts the agent. It is also what a
    /// run that paused for disk does again when it is resumed: each step is skipped when the workspace is past it.
    fn launch(
        &self,
        phases: &Phases,
        run: &str,
        live: &mut Live,
        base: &BaseEnvironment,
    ) -> Result<Launched, Halt> {
        if let Some(reason) = &live.ctx.prompt_error {
            return Err(Halt::from(problem(reason.clone())));
        }
        let board = live.ctx.quick.as_ref().map(|quick| quick.board.as_str());
        let floor = (self.config.floor)(board);
        let guard = DiskGuard::new(self.config.free_space.as_ref(), floor);
        let Live { workspace, ctx } = live;
        let workspace_path = self.config.workspaces_dir.join(ctx.workspace_name());
        let name = ctx.workspace_name().to_string();
        if workspace.state() == WorkspaceState::Provisioning {
            self.disk_check(&guard, &workspace_path, Before::Workspace)?;
            self.disk_check(&guard, &self.config.runs_dir, Before::Workspace)?;
            if !ctx.workspace_recorded {
                self.record_workspace(phases, run, &name, None, WorkspaceState::Provisioning);
                ctx.workspace_recorded = true;
            }
            workspace.provision(&guard).map_err(|error| match error {
                WorkspaceError::Disk(DiskError::Paused(pause)) => Halt::Disk(pause),
                other => {
                    self.record_workspace(
                        phases,
                        run,
                        &name,
                        Some(WorkspaceState::Provisioning),
                        workspace.state(),
                    );
                    Halt::from(problem(format!("making the worktree: {other}")))
                }
            })?;
            self.record_workspace(
                phases,
                run,
                &name,
                Some(WorkspaceState::Provisioning),
                WorkspaceState::Ready,
            );
        }

        if ctx.quick.is_none() && ctx.base_commit.is_none() {
            ctx.base_commit = Some(self.worktree_head(workspace)?);
        }
        // The board's cache is looked for here, before the phase's own floor check, so a pause for it leaves the run
        // where a pause for the workspace does: nothing started, and a resume comes back to this step. A cache that is
        // still to be made is made in the background, and the run waits for it ([`FileRuns::wait_for_cache`]); the
        // wait ends in this function again, past the steps that are done.
        if self.cache_pending(&guard, ctx)? {
            // The start is checked as it will be after the wait, so one that would be refused is refused now and not
            // after minutes of cloning. The files can change meanwhile: the start after the wait checks again.
            let planned = self.planned_cache(ctx)?;
            let first_turn = ctx.task_text.clone();
            let budget = effective_budget_left(
                ctx.budget_usd,
                ctx.role().budget.as_ref().map(|b| b.usd),
            );
            self.prepare_start(
                phases,
                run,
                workspace,
                ctx,
                base,
                &first_turn,
                budget,
                planned.as_deref(),
            )?;
            return Ok(Launched::WaitingForCache);
        }
        self.disk_check(&guard, &self.config.runs_dir, Before::Phase)?;
        let workspace_before = workspace.state();
        workspace.start_phase(&guard).map_err(|error| match error {
            WorkspaceError::Disk(DiskError::Paused(pause)) => Halt::Disk(pause),
            other => Halt::from(problem(format!("starting the phase: {other}"))),
        })?;
        if let Some(location) = workspace.location() {
            self.config
                .live
                .started(run, Path::new(&location.path), false);
        }
        self.record_head(run, &ctx.phase_id(), workspace, Head::Start);
        // A workspace that is `idle` (a worktree a re-prompt takes over) goes in use from there.
        self.record_workspace(
            phases,
            run,
            &name,
            Some(workspace_before),
            WorkspaceState::InUse,
        );
        // Read now and not at the first step: the person's own commits during a cache clone are not the run's.
        self.record_refs_at_launch(workspace, ctx);
        let first_turn = ctx.task_text.clone();
        // `launch` always starts a fresh phase key (including `<short>.f` for a section retry);
        // `run_attempt` still charges prior session spend when `report_dir_override` is set.
        self.start_attempt(phases, run, workspace, ctx, base, &first_turn, false)?;
        Ok(Launched::Started)
    }

    /// Keeps the commit the worktree is at as the phase's start head or its end head ([`Store::set_phase_start_head`]).
    /// A head that cannot be read or kept is logged and the run goes on: its changes then read "no changes recorded".
    fn record_head(&self, run: &str, phase: &str, workspace: &BuiltinWorkspace, which: Head) {
        if matches!(which, Head::End) {
            self.note_git_file(run, workspace);
        }
        let kept = || -> Result<(), String> {
            let head = workspace.head().map_err(|error| error.to_string())?;
            match which {
                Head::Start => self.config.store.set_phase_start_head(run, phase, &head),
                Head::End => self.config.store.set_phase_end_head(run, phase, &head),
            }
            .map(drop)
            .map_err(|error| error.to_string())
        };
        if let Err(message) = kept() {
            self.log(&format!("run {run}: a phase head was not kept: {message}"));
        }
    }

    /// The phase of `run` that started last, by the heads the store keeps in order: the built-in's one phase for a run
    /// that has none.
    fn last_phase(&self, run: &str) -> String {
        let heads = self.config.store.phase_heads(run).unwrap_or_else(|error| {
            self.log(&format!("run {run}: its phases were not read: {error}"));
            Vec::new()
        });
        heads
            .into_iter()
            .last()
            .map_or_else(first_phase, |heads| heads.phase)
    }

    /// The phase `run` is at, or the last one it had when the daemon holds no context of it.
    pub fn phase_of(&self, run: &str) -> String {
        match self.live_of(run) {
            Some(live) => locked(&live).ctx.phase_id(),
            None => self.last_phase(run),
        }
    }

    /// The commit the worktree is at, which is the one it was made from while no phase has run in it.
    fn worktree_head(&self, workspace: &BuiltinWorkspace) -> Result<String, Halt> {
        workspace.head().map_err(|error| {
            problem(format!(
                "reading the commit the worktree was made from: {error}"
            ))
            .into()
        })
    }

    /// Logs a worktree whose `.git` file does not name the git folder Collide recorded. Git is run in the recorded
    /// folder either way ([`BuiltinWorkspace::tree_git`]), so the run goes on.
    fn note_git_file(&self, run: &str, workspace: &BuiltinWorkspace) {
        if let Some(message) = workspace.git_file_mismatch() {
            self.log(&format!("run {run}: {message}"));
        }
    }

    /// Warns of the instruction files the run changed since its base, before a phase starts that will read them. A
    /// file an earlier warning of the run named is not named again. A run that cannot say what changed is refused:
    /// the warning is the person's only sight of text the run wrote for itself.
    fn warn_of_changed_instructions(
        &self,
        run: &str,
        ctx: &RunContext,
        role: &Role,
        workspace_path: &Path,
        git_dir: &Path,
    ) -> Result<(), Halt> {
        let Some(base) = ctx.base() else {
            // A run that an earlier build began has no record of its base: it gets no warning, and says so.
            self.log(&format!(
                "run {run}: it has no record of the commit its worktree was made from, so it has no instruction warning"
            ));
            return Ok(());
        };
        let found = instruction_warning(
            role,
            &self.config.git_env,
            workspace_path,
            git_dir,
            base,
            &ctx.phase_id(),
        )
        .map_err(problem)?;
        let Some(mut warning) = found else {
            return Ok(());
        };
        let store = &self.config.store;
        let earlier = store
            .run_warnings(run)
            .map_err(|error| problem(format!("reading the run's warnings: {error}")))?;
        warning.files = not_yet_warned(&earlier, warning.files);
        if warning.files.is_empty() {
            return Ok(());
        }
        store
            .add_run_warning(run, &warning)
            .map_err(|error| problem(format!("keeping the run's warning: {error}")))?;
        self.log(&format!(
            "run {run}: the phase starts after {} changed: {}",
            if warning.files.len() == 1 {
                "an instruction file"
            } else {
                "instruction files"
            },
            warning.files.join(", ")
        ));
        Ok(())
    }

    /// Makes the run's token and writes it in the run's folder, mode 0600, as the ask's is written in the ask folder
    /// (ts-0247-vb). A phase that is resumed makes a new one over the old. The file is removed when the phase ends
    /// ([`FileRuns::remove_run_token`]), so the token is on disk for as long as the child runs and not after.
    fn write_run_token(&self, run_dir: &Path) -> Result<(), Halt> {
        let token =
            random_token().map_err(|error| problem(format!("making the run's token: {error}")))?;
        write_atomically(
            run_dir,
            RUN_TOKEN_FILE,
            token.as_bytes(),
            RUN_TOKEN_MODE,
            |file| file,
        )
        .map_err(|error| problem(format!("writing the run's token: {error}")))?;
        Ok(())
    }

    /// Removes the run's token file. One that is not there is not an error; one that cannot be removed is logged.
    fn remove_run_token(&self, run: &str) {
        let path = self.config.runs_dir.join(run).join(RUN_TOKEN_FILE);
        if let Err(error) = fs::remove_file(&path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            self.log(&format!(
                "run {run}: the token's file was not removed: {error}"
            ));
        }
    }

    /// Puts the run's folder with `collide` first on the agent's `PATH` (ts-0140-gk).
    fn put_collide_first(
        &self,
        run_dir: &Path,
        env: &mut BTreeMap<String, String>,
    ) -> Result<(), Halt> {
        let Some(exe) = &self.config.collide_exe else {
            return Ok(());
        };
        let dir = collide_path::link_dir(run_dir, exe).map_err(problem)?;
        let path = collide_path::path_with_first(&dir, env.get("PATH").map(String::as_str))
            .map_err(problem)?;
        env.insert("PATH".to_string(), path);
        Ok(())
    }

    /// Collide's data folder, the parent of the runs' folder, where the boards' toolchain caches are.
    fn data_dir(&self) -> Result<&Path, LaunchProblem> {
        self.config.runs_dir.parent().ok_or_else(|| {
            problem("the runs folder has no parent, so Collide's data folder is not known")
        })
    }

    /// Whether the run's board has a toolchain cache still to be made ([`toolchain_cache::pending`]). `false` for a run
    /// with no board. A floor under the free space pauses the run before anything is cloned.
    fn cache_pending(&self, guard: &DiskGuard, ctx: &RunContext) -> Result<bool, Halt> {
        let Some(quick) = ctx.quick.as_ref() else {
            return Ok(false);
        };
        if locked(&self.cache_clearing).contains(&quick.board) {
            return Err(problem(
                "the board's toolchain cache is being cleared. Start the run when that is done",
            )
            .into());
        }
        toolchain_cache::pending(self.data_dir()?, &quick.board, guard).map_err(cache_halt)
    }

    /// Holds back the starts that would use `board`'s cache, until the hold is dropped. `None` when it is already
    /// held. A run's row is live before its start looks for a hold, so a caller that takes the hold and then finds
    /// no live run has the cache to itself.
    pub fn hold_cache(&self, board: &str) -> Option<CacheHold<'_>> {
        locked(&self.cache_clearing)
            .insert(board.to_string())
            .then(|| CacheHold {
                runs: self,
                board: board.to_string(),
            })
    }

    /// Where the run's board keeps its toolchain cache, made or not. `None` for a run with no board.
    fn planned_cache(&self, ctx: &RunContext) -> Result<Option<PathBuf>, Halt> {
        let Some(quick) = ctx.quick.as_ref() else {
            return Ok(None);
        };
        toolchain_cache::cache_path(self.data_dir()?, &quick.board)
            .map(Some)
            .map_err(|message| problem(message).into())
    }

    /// The cache folder of the run's board, which a start has waited for ([`FileRuns::wait_for_cache`]); it is made
    /// here, as a clone, only when it is somehow not there. `None` for a run with no board.
    fn board_cache(
        &self,
        guard: &DiskGuard,
        ctx: &RunContext,
        base: &BaseEnvironment,
    ) -> Result<Option<PathBuf>, Halt> {
        let Some(quick) = ctx.quick.as_ref() else {
            return Ok(None);
        };
        self.make_board_cache(guard, &quick.board, base).map(Some)
    }

    /// Whether a thread is making the cache of `board` now, whether or not a run still waits for it.
    pub fn cache_is_being_made(&self, board: &str) -> bool {
        locked(&self.cache_waits).contains_key(board)
    }

    /// Makes the cache of `board` when it is not there, as a clone of the person's caches
    /// ([`toolchain_cache::ensure`]), and returns its folder. It takes as long as the clone does: a run's start never
    /// calls it on the request path ([`FileRuns::make_cache`] does, in a thread).
    fn make_board_cache(
        &self,
        guard: &DiskGuard,
        board: &str,
        base: &BaseEnvironment,
    ) -> Result<PathBuf, Halt> {
        let home = self
            .config
            .home
            .as_deref()
            .filter(|home| !home.is_empty())
            .ok_or_else(|| {
                problem(
                    "the person's home is not known, so the board's toolchain cache has no source",
                )
            })?;
        let person = PersonCaches {
            home: Path::new(home),
            env: &base.vars,
        };
        let cache = toolchain_cache::ensure(
            self.data_dir()?,
            board,
            &person,
            self.config.cache_clone.as_ref(),
            guard,
        )
        .map_err(cache_halt)?;
        for (folder, start) in &cache.made {
            self.log(&format!(
                "board {board}: toolchain cache {folder} starts {}",
                match start {
                    toolchain_cache::Start::Cloned => "as a clone".to_string(),
                    toolchain_cache::Start::Empty(why) => format!("empty ({why})"),
                }
            ));
        }
        Ok(cache.dir)
    }

    /// What a launch did, settled: a start that waits for the cache is now `paused: cache` and has joined the clone
    /// ([`FileRuns::wait_for_cache`]); the others are as [`FileRuns::launch`] gave them.
    fn settle_wait(
        self: &Arc<Self>,
        phases: &Phases,
        live: &mut Live,
        launched: Result<Launched, Halt>,
    ) -> Result<(), Halt> {
        match launched {
            Ok(Launched::Started) => Ok(()),
            Ok(Launched::WaitingForCache) => self
                .wait_for_cache(phases, live)
                .map_err(|message| Halt::from(problem(message))),
            Err(halt) => Err(halt),
        }
    }

    /// Puts the run to wait for its board's toolchain cache, which takes minutes the first time (`ts-0243-zv`,
    /// measured: 2.5 minutes). The run is `paused` with cause `cache`, which the Loop page says in its own words, and
    /// joins the board's wait; the first run to wait for a board starts the thread that makes the cache, so the board
    /// has one clone however many runs start during it. The caller's request is answered at once: the thread starts
    /// the run's phase when the cache is made ([`FileRuns::go_on_after_cache`]), and the run is kept in the store as
    /// paused, so a restart starts the wait again ([`FileRuns::recover`]).
    fn wait_for_cache(self: &Arc<Self>, phases: &Phases, live: &mut Live) -> Result<(), String> {
        let run = live.ctx.run.clone();
        let Some(board) = live.ctx.quick.as_ref().map(|quick| quick.board.clone()) else {
            return Err("a run with no board has no toolchain cache to wait for".to_string());
        };
        let waiting = RunState::Paused {
            cause: PauseCause::Cache,
        };
        if live.ctx.run_state != waiting {
            self.record_run_state(phases, live, waiting);
        }
        self.sync(live);
        let starts = {
            let mut waits = locked(&self.cache_waits);
            // An entry with no runs left (the last was stopped) is a clone still going: the next run joins it.
            let starts = !waits.contains_key(&board);
            waits.entry(board.clone()).or_default().push(run.clone());
            starts
        };
        self.log(&format!(
            "run {run}: waiting for the toolchain cache of board {board}{}",
            if starts { ", which it starts" } else { "" }
        ));
        if !starts {
            return Ok(());
        }
        let runs = self.clone();
        let phases = phases.clone();
        let named = board.clone();
        let spawned = thread::Builder::new()
            .name(format!("collide-cache-{board}"))
            .spawn(move || runs.make_cache(&phases, &named));
        match spawned {
            // Not joined at shutdown: a clone is one call that cannot be cut short, and a daemon that stops in the
            // middle of it leaves only a temporary folder ([`toolchain_cache::ensure`]).
            Ok(_) => Ok(()),
            Err(error) => {
                locked(&self.cache_waits).remove(&board);
                Err(format!(
                    "the thread that makes the board's toolchain cache could not start: {error}"
                ))
            }
        }
    }

    /// The thread of a board's cache: makes it, then goes on with every run that waited for it. A daemon that stopped
    /// meanwhile goes on with none: the runs stay `paused: cache` in the store and the next daemon waits for them.
    fn make_cache(self: &Arc<Self>, phases: &Phases, board: &str) {
        let made =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.ensure_cache(board)))
                .unwrap_or_else(|_| {
                    Err(Halt::from(problem(
                        "the thread that makes the board's toolchain cache stopped unexpectedly",
                    )))
                });
        let runs = locked(&self.cache_waits).remove(board).unwrap_or_default();
        if self.closed.load(Ordering::SeqCst) {
            self.log(&format!(
                "board {board}: the daemon is stopping, so {} waiting run(s) are left for the next one",
                runs.len()
            ));
            return;
        }
        for run in runs {
            self.go_on_after_cache(phases, &run, &made);
        }
    }

    /// Makes the cache of `board`, and returns the base environment its runs start with.
    fn ensure_cache(&self, board: &str) -> Result<BaseEnvironment, Halt> {
        let base = (self.config.base_env)(self.config.capture_wait).ok_or_else(|| {
            problem("the base environment was not captured in time, so no phase can start")
        })?;
        let guard = DiskGuard::new(
            self.config.free_space.as_ref(),
            (self.config.floor)(Some(board)),
        );
        self.make_board_cache(&guard, board, &base)?;
        Ok(base)
    }

    /// Goes on with a run that waited for its board's cache, which `made` says how it went: the run is `running`
    /// again, and its start goes on from the step the wait stopped, as a resume from a disk pause does. A run that was
    /// stopped meanwhile is left as it is. A cache that could not be made fails the run, naming it; a floor that came
    /// under the free space meanwhile pauses it for disk.
    fn go_on_after_cache(
        self: &Arc<Self>,
        phases: &Phases,
        run: &str,
        made: &Result<BaseEnvironment, Halt>,
    ) {
        let Some(live) = self.live_of(run) else {
            return;
        };
        let mut live = locked(&live);
        let waiting = RunState::Paused {
            cause: PauseCause::Cache,
        };
        if live.ctx.run_state != waiting {
            return;
        }
        self.record_run_state(phases, &mut live, RunState::Running {});
        let launched = match made {
            Ok(base) => self.launch(phases, run, &mut live, base),
            Err(halt) => Err(halt.clone()),
        };
        self.sync(&mut live);
        let halted = match launched {
            Ok(Launched::Started) => Ok(()),
            // The cache was made, so a start that still finds it to be made is not waited for again.
            Ok(Launched::WaitingForCache) => Err(Halt::from(problem(
                "the board's toolchain cache is still not there after it was made",
            ))),
            Err(halt) => Err(halt),
        };
        match halted {
            Ok(()) => {}
            Err(Halt::Disk(pause)) => self.pause_for_disk(phases, &mut live, &pause),
            Err(Halt::Unverified {
                wait,
                gate,
                message,
            }) => self.pause_for_point_unverified(phases, &mut live, wait, &gate, &message),
            Err(Halt::Refused(problems)) => {
                for each in &problems {
                    self.log(&format!("run {run}: did not start: {}", each.message));
                }
                let reason = problems
                    .iter()
                    .map(|each| each.message.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.fail_after_answer(phases, &mut live, &reason);
            }
        }
    }

    /// A start that failed after its request was answered, as a run's does when it waited for its cache: no caller is
    /// left to refuse. A prompt run goes to its review as failed, so the person finds it, re-prompts it or discards its
    /// work, and the task is not left `active`. Any other run is `failed`. `reason` is kept on the run's record as
    /// the failure `cache` with the words as its evidence, so `run.record`, the review and `collide run` say it.
    fn fail_after_answer(&self, phases: &Phases, live: &mut Live, reason: &str) {
        self.record_cache_failure(&live.ctx.run, &live.ctx.phase_id(), reason);
        if live.ctx.quick.is_none() {
            self.fail(phases, live);
            return;
        }
        let run = live.ctx.run.clone();
        self.remove_run_token(&run);
        if live.workspace.state() == WorkspaceState::InUse {
            self.end_workspace_phase(phases, live);
        }
        self.config.queue.clear_run(&run, None);
        let to = self.finish_quick(phases, live, RunState::Failed {});
        self.record_run_state(phases, live, to);
        self.sync(live);
    }

    /// Keeps why a run's start failed after the wait for its cache, in the record `run.record` reads: the failure is
    /// `start` (the cause need not be the cache) and the evidence is the reason in words.
    fn record_cache_failure(&self, run: &str, phase: &str, reason: &str) {
        let store = &self.config.store;
        let mut record = match store.phase_record(run, phase) {
            Ok(found) => found.unwrap_or_default(),
            Err(error) => {
                self.log(&format!("run {run}: its record was not read: {error}"));
                return;
            }
        };
        record.failure = Some("start".to_string());
        record.failure_evidence = collide_core::adapter::evidence_tail(reason);
        if let Err(error) = store.set_phase_record(run, phase, &record) {
            self.log(&format!(
                "run {run}: its cache failure was not recorded: {error}"
            ));
        }
    }

    /// The sandbox plan of a phase: the guard mode the run started with (the built-in `contained` for a run from before
    /// the mode was kept), the run's real paths, its hosts and the board's extra write paths, and the hook's program.
    /// The run's temp folder is made here. A path that cannot be resolved, and a plan the daemon cannot make,
    /// refuse the phase naming why.
    fn sandbox_plan(
        &self,
        run_dir: &Path,
        location: &collide_core::hook::HookWorkspace,
        ctx: &RunContext,
        board: Option<&str>,
        toolchain_cache: Option<&Path>,
    ) -> Result<collide_core::sandbox_plan::SandboxPlan, Halt> {
        let home = self
            .config
            .home
            .as_deref()
            .filter(|home| !home.is_empty())
            .ok_or_else(|| {
                problem(
                    "the person's home is not known, so the sandbox's read-deny list has no root",
                )
            })?;
        let guard_hook = self.config.guard_exe.as_deref().ok_or_else(|| {
            problem(
                "the daemon cannot find `collide-guard` beside itself, so the phase cannot start",
            )
        })?;
        let data_dir = self.config.runs_dir.parent().ok_or_else(|| {
            problem("the runs folder has no parent, so Collide's data folder is not known")
        })?;
        let write_paths = sandbox_plan::read_write_paths(Some(Path::new(home)), board)
            .map_err(|message| problem(format!("the board's extra write paths: {message}")))?;
        let run_temp = run_dir.join(RUN_TEMP_DIR);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&run_temp)
            .map_err(|error| problem(format!("making {}: {error}", run_temp.display())))?;
        let plan = sandbox_plan::build(&PlanInputs {
            mode: ctx.guard.map(|choice| choice.mode).unwrap_or_default(),
            worktree: Path::new(&location.path),
            worktree_git_dir: Path::new(&location.git_dir),
            run_temp: &run_temp,
            toolchain_cache,
            write_paths: &write_paths,
            hosts: &ctx.hosts.hosts,
            guard_hook,
            daemon_socket: &self.config.daemon_socket,
            home: Path::new(home),
            data_dir,
            workspaces_dir: &self.config.workspaces_dir,
            run_dir,
            token_file: &self.config.token_file,
        })
        .map_err(|message| problem(format!("the sandbox plan: {message}")))?;
        check_run_temp(&plan.run_temp).map_err(problem)?;
        Ok(plan)
    }

    /// Builds what a start launches with (writing the run's snapshot, which the launch line reads), and runs every
    /// check that can refuse the start: the run's hosts, the sandbox plan's paths, the scrub's keep list, the launch
    /// line, `claude` on the base environment's `PATH` and the version gate (cached by the binary's path and time, so
    /// asking twice runs it once). `cache` is the board's toolchain cache folder as the plan names it: it need not be
    /// made yet, so a start that waits for the clone is checked with the same code the start after the wait runs
    /// ([`FileRuns::launch`]).
    #[allow(clippy::too_many_arguments)]
    fn prepare_start(
        &self,
        phases: &Phases,
        run: &str,
        workspace: &BuiltinWorkspace,
        ctx: &mut RunContext,
        base: &BaseEnvironment,
        first_turn: &str,
        budget_left: Option<f64>,
        cache: Option<&Path>,
    ) -> Result<Prepared, Halt> {
        let location = workspace
            .location()
            .ok_or_else(|| problem("the worktree has no location"))?;
        let run_dir = self.config.runs_dir.join(run);
        let snapshot_dir = run_dir.join("snapshot");
        let board = ctx.quick.as_ref().map(|quick| quick.board.as_str());
        // The pack of the phase's role is the built-in `collide` pack, which lists no hosts. A host that serves git is
        // left off the list: the hosts of the run's repository's remotes, read here for a prompt run and a task-file
        // run alike, since both work in a worktree of `ctx.repo`. A run whose remotes cannot be read is refused, for a
        // list that missed a git host would let it in.
        let git_hosts = run_hosts::remote_hosts(&self.config.git_env, Path::new(&ctx.repo))
            .map_err(|message| problem(format!("the run's hosts: {message}")))?;
        ctx.hosts = run_hosts::resolve(
            self.config.home.as_deref().map(Path::new),
            board,
            &[],
            &git_hosts,
        )
        .map_err(|message| problem(format!("the run's hosts: {message}")))?;
        locked(&self.git_hosts).insert(run.to_string(), ctx.hosts.git_hosts.clone());
        // The person's own Claude settings, read once for the start: the secret-shaped `env` names are written blank in
        // the snapshot (both modes), and the fingerprint records the rest. The blank list comes from the `env` object
        // alone, so a wrong shape in the permissions or the hooks cannot stop it; the fingerprint's read is whole. A
        // read that fails is logged and leaves its part out.
        let user = self.read_user_config(run, ctx.role().config);
        let mut plan = self.sandbox_plan(&run_dir, &location, ctx, board, cache)?;
        plan.blank_env = self.read_blanked_env(run, ctx.role().config);
        ctx.env_blanked = plan.blank_env.clone();
        let active_role_name = ctx
            .phase_role_name
            .as_deref()
            .unwrap_or(BUILDER_ROLE_NAME)
            .to_string();
        let active_definition = ctx
            .phase_definition
            .as_deref()
            .unwrap_or(BUILDER_DEFINITION);
        if ctx.role().read_only {
            if ctx.attempt == 0 {
                let worktree_path = Path::new(&location.path);
                let git_dir_path = Path::new(&location.git_dir);
                match next_phase::capture_workspace_snapshot(
                    &self.config.git_env,
                    worktree_path,
                    git_dir_path,
                ) {
                    Ok(snapshot) => {
                        ctx.read_only_head = Some(snapshot.head.clone());
                        ctx.read_only_status = None;
                        ctx.read_only_snapshot = Some(snapshot);
                    }
                    Err(error) => {
                        self.log(&format!(
                            "run {run}: failed to capture read-only snapshot: {error}"
                        ));
                        let (head, status) = next_phase::capture_read_only_baseline(
                            &self.config.git_env,
                            worktree_path,
                        );
                        ctx.read_only_head = head;
                        ctx.read_only_status = status;
                        ctx.read_only_snapshot = None;
                    }
                }
            }
        } else {
            ctx.read_only_head = None;
            ctx.read_only_status = None;
            ctx.read_only_snapshot = None;
        }
        let protected_globs = ctx
            .quick
            .as_ref()
            .map(|quick| self.protected_at_phase_end_globs(quick, &ctx.repo))
            .unwrap_or_default();
        if protected_globs.is_empty() {
            ctx.protected_snapshot = None;
        } else if ctx.attempt == 0 {
            if let Some(snapshot) = ctx.read_only_snapshot.clone() {
                ctx.protected_snapshot = Some(snapshot);
            } else {
                match next_phase::capture_filtered_snapshot(
                    &self.config.git_env,
                    Path::new(&location.path),
                    Path::new(&location.git_dir),
                    &protected_globs,
                ) {
                    Ok(snapshot) => ctx.protected_snapshot = Some(snapshot),
                    Err(error) => {
                        self.log(&format!(
                            "run {run}: failed to capture protected-paths snapshot: {error}"
                        ));
                        ctx.protected_snapshot = None;
                    }
                }
            }
        }
        let is_agy = is_antigravity(&ctx.role().agent);
        let phase_dir = run_dir.join(ctx.phase_id());
        let agy_policy = AutoPermission::Antigravity {
            read_only: ctx.role().read_only,
            away: ctx.presence == Presence::Absent,
            allowed_write_dir: Some(phase_dir),
        };
        let prompt_for_request = if is_agy && !active_definition.trim().is_empty() {
            format!("{}\n\n---\n\n{}", active_definition.trim(), first_turn)
        } else {
            first_turn.to_string()
        };
        let request = LaunchRequest {
            role_name: active_role_name.clone(),
            role: ctx.role(),
            phase_name: ctx.phase_id(),
            phase: AgentPhase {
                role: active_role_name,
                prompt: Prompt::Name("task".to_string()),
                label: None,
                gates: Vec::new(),
                outputs: ctx.phase_outputs.clone(),
                required_sections: ctx.phase_required_sections.clone(),
                record: false,
                sandbox: None,
                on_cold: ctx.on_cold,
                fanout: None,
                env: Default::default(),
                then: None,
            },
            model: ctx.model.clone(),
            session: if is_agy {
                SessionStart::AgentAssigned {}
            } else {
                ctx.session_start()
            },
            cwd: PathBuf::from(&location.path),
            snapshot_dir: snapshot_dir.clone(),
            prompt: prompt_for_request,
            budget_left_usd: budget_left,
            sandbox: plan,
        };
        let mut launch = if is_agy {
            AcpAdapter::new(antigravity_profile())
                .with_auto_permission(agy_policy)
                .launch(&request)
        } else {
            // The snapshot is written before the launch line, which names its skills plugin only when the folder is there.
            write_snapshot(&request, &snapshot_dir, active_definition)?;
            if ctx.mode == RunMode::Interactive {
                crate::adapters::claude::launch::interactive_launch_spec(&request)
            } else {
                ClaudeAdapter.launch(&request)
            }
        }
        .map_err(|error| problem(format!("the launch line: {error}")))?;
        if is_agy && !launch.argv.is_empty() {
            launch.argv.remove(0);
        }

        // The base environment, minus the adapter's strip and every secret-shaped name the keep lists do not name, then
        // the role's env, the adapter's context variables and the run's markers, each layer over the one before. The
        // run's record names what the scrub removed.
        let start_us = phases.run_start_us(run).unwrap_or_default();
        let extra = layered_env(&request.role.env, &launch.env, run, start_us);
        let keep = env_keep::read(self.config.home.as_deref().map(Path::new), board)
            .map_err(|message| problem(format!("the keep list of the scrub: {message}")))?;
        let scrubbed = base.for_scrubbed_child(&launch.env_strip, &keep, &extra);
        let mut env = scrubbed.env;
        ctx.env_removed = scrubbed.removed;
        // The agent's temp folder is the run's own, which the sandbox lets it write in.
        let names: &[&str] = if cfg!(windows) {
            // Programs of Windows read the last two, and those of a Unix shell there the first.
            &["TMPDIR", "TEMP", "TMP"]
        } else {
            &["TMPDIR"]
        };
        for name in names {
            env.retain(|known, _| !(cfg!(windows) && known.eq_ignore_ascii_case(name)));
            env.insert(
                name.to_string(),
                request.sandbox.run_temp.to_string_lossy().into_owned(),
            );
        }
        // The toolchains write the board's own cache, never the person's.
        if let Some(toolchain) = &request.sandbox.toolchain {
            env.extend(
                toolchain_cache::environment(&toolchain.cache)
                    .into_iter()
                    .map(|(name, path)| (name.to_string(), path)),
            );
            // The caches the person turned on for this board (ts-0623-ec), in the same folder.
            if let (Some(data_dir), Some(board)) = (self.data_dir().ok(), board) {
                let enabled = match crate::ecosystems::read(data_dir, board) {
                    Ok(enabled) => enabled.unwrap_or_default(),
                    Err(error) => {
                        self.log(&format!(
                            "run {run}: the build cache choice could not be read: {error}"
                        ));
                        Vec::new()
                    }
                };
                let path = env.get("PATH").cloned();
                env.extend(
                    collide_core::ecosystems::environment(&enabled, &toolchain.cache, |tool| {
                        find_on_path(tool, path.as_deref())
                            .map(|found| found.to_string_lossy().into_owned())
                    })
                    .into_iter()
                    .map(|(name, value)| (name.to_string(), value)),
                );
            }
        }
        self.put_collide_first(&run_dir, &mut env)?;

        let binary_name = if is_agy { ANTIGRAVITY_PROGRAM } else { PROGRAM };
        let program = find_on_path(binary_name, env.get("PATH").map(String::as_str)).ok_or_else(|| {
            problem(format!(
                "`{binary_name}` is not on the PATH of the base environment, so the phase cannot start"
            ))
        })?;
        // The version is read before each Claude phase (cached by the binary's path and time); one outside the tested
        // range gets a smoke check, here and not in the phase, so a failed one refuses the phase before it starts.
        let version = if is_agy {
            None
        } else {
            match self.config.claude.gate(&program, &run_dir, &env) {
                Gate::Ready { version, .. } => Some(version),
                Gate::Refused { message, .. } | Gate::Unreadable { message } => {
                    self.push_agent_setup(run, None, &message);
                    return Err(problem(message).into());
                }
            }
        };
        Ok(Prepared {
            request,
            launch,
            env,
            program,
            version,
            run_dir,
            user,
        })
    }

    /// What a later attempt does with the session: `None` to resume it, or the first turn of a new one, which the context
    /// then names. A new one is for `on_cold: fresh` with the prompt cache expired. Either way the run keeps why.
    fn choose_session(
        &self,
        run: &str,
        ctx: &mut RunContext,
        first_turn: &str,
    ) -> Result<Option<String>, Halt> {
        let now_ms = self.now_ms();
        let idle = ctx.cache_written_ms.map_or_else(
            || "when the cache was last written is not known".to_string(),
            |written| {
                format!(
                    "the cache was last written {} min before, and lasts {} min",
                    now_ms.saturating_sub(written) / 60_000,
                    PROMPT_CACHE_TTL_SECS / 60
                )
            },
        );
        if !starts_fresh(ctx.on_cold, ctx.cache_written_ms, now_ms) {
            let policy = match ctx.on_cold {
                OnCold::Resume => "resume",
                OnCold::Fresh => "fresh",
            };
            ctx.sessions.push(format!(
                "attempt {}: resumed session {} (on_cold: {policy}; {idle})",
                ctx.attempt + 1,
                ctx.session_id
            ));
            return Ok(None);
        }
        let note = self.handoff_note(run, ctx, first_turn);
        let session =
            new_uuid().map_err(|error| problem(format!("making a session id: {error}")))?;
        ctx.sessions.push(format!(
            "attempt {}: started fresh session {session} from a handoff note, in place of {} (on_cold: fresh; {idle})",
            ctx.attempt + 1,
            ctx.session_id
        ));
        ctx.session_id = session;
        ctx.replaced_spent_usd = ctx.spent_usd;
        ctx.fresh_session = true;
        Ok(Some(note))
    }

    /// Builds the structured input for a run's deterministic handoff note from its record and worktree.
    fn handoff_input(&self, run: &str, ctx: &RunContext, owner_answer: &str) -> HandoffInput {
        let git = Git::with_env(self.config.git_env.clone());
        let worktree = Path::new(&ctx.workspace_path);
        let base = ctx.base().unwrap_or("HEAD");
        let diff_summary = if worktree.exists() {
            [vec!["diff", "--stat", base], vec!["status", "--short"]]
                .iter()
                .map(|args| {
                    git.text(worktree, args).unwrap_or_else(|error| {
                        self.log(&format!(
                            "run {run}: the handoff note's git read failed: {error}"
                        ));
                        format!("`git {}` could not be read.", args.join(" "))
                    })
                })
                .filter(|text| !text.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            String::new()
        };
        // A re-prompt's new run has no phase yet: what happened is in the record of the run it follows.
        let has_phase = matches!(
            self.config.store.phase_record(run, &ctx.phase_id()),
            Ok(Some(_))
        );
        let followed = ctx
            .quick
            .as_ref()
            .and_then(|quick| quick.follows.as_deref());
        let last = match followed {
            Some(prior) if !has_phase => prior,
            _ => run,
        };
        let mut prior_outcomes = Vec::new();
        if let Ok(Some(record)) = self.config.store.phase_record(last, &self.last_phase(last)) {
            if let Some(failure) = record.failure {
                prior_outcomes.push(format!("The last session failed: {failure}"));
            }
            if let Some(report) = record.report {
                prior_outcomes.push(format!("The last reply:\n{report}"));
            }
        }
        let goal = ctx.goal();
        HandoffInput {
            task_key: ctx
                .quick
                .as_ref()
                .map(|quick| quick.task.clone())
                .or_else(|| ctx.task_file.clone())
                .unwrap_or_else(|| run.to_string()),
            task_title: goal.lines().next().unwrap_or_default().to_string(),
            task_goal: goal.to_string(),
            branch: ctx.branch.clone(),
            diff_summary,
            prior_outcomes,
            open_question: None,
            owner_answer: owner_answer.to_string(),
        }
    }

    /// The note that stands in for the transcript, from the run's record and its worktree. No model call.
    fn handoff_note(&self, run: &str, ctx: &RunContext, first_turn: &str) -> String {
        build_cold_handoff_note(&self.handoff_input(run, ctx, first_turn))
    }

    /// Writes `<runs_dir>/<run>/handoff.md` when a run reaches a final state so Discuss can pass its path to the Desk
    /// without putting task text into the Desk's input (ts-0462-ap).
    fn write_handoff_note(&self, run: &str, ctx: &RunContext, state: &RunState) {
        if !collide_core::resolve::is_safe_token(run) {
            return;
        }
        let outcome = match state {
            RunState::Ended { outcome } => outcome.as_str(),
            RunState::Stopped {} => "stopped",
            RunState::Failed {} => "failed",
            _ => return,
        };
        let dir = self.config.runs_dir.join(run);
        if let Err(error) = fs::create_dir_all(&dir) {
            self.log(&format!(
                "run {run}: could not create folder for handoff note: {error}"
            ));
            return;
        }
        let note = build_run_handoff_note(&self.handoff_input(run, ctx, ""), run, outcome);
        if let Err(error) = write_atomically(&dir, "handoff.md", note.as_bytes(), 0o600, |f| f) {
            self.log(&format!(
                "run {run}: could not write handoff note {}: {error}",
                dir.join("handoff.md").display()
            ));
        }
    }

    /// The path to `<runs_dir>/<run>/handoff.md`, when it exists on disk.
    pub fn handoff_note_path(&self, run: &str) -> Option<String> {
        if !collide_core::resolve::is_safe_token(run) {
            return None;
        }
        let path = self.config.runs_dir.join(run).join("handoff.md");
        path.is_file()
            .then(|| path.to_string_lossy().into_owned())
    }

    /// Starts an attempt. A later one (`ctx.attempt` above `0`) resumes the session or, for `on_cold: fresh` with the
    /// cache expired, replaces it ([`FileRuns::choose_session`]). An attempt that does not start leaves the context's
    /// session as it was, so a later one never resumes a session that was never made.
    #[allow(clippy::too_many_arguments)]
    fn start_attempt(
        &self,
        phases: &Phases,
        run: &str,
        workspace: &BuiltinWorkspace,
        ctx: &mut RunContext,
        base: &BaseEnvironment,
        first_turn: &str,
        resume: bool,
    ) -> Result<(), Halt> {
        let before = (
            ctx.session_id.clone(),
            ctx.replaced_spent_usd,
            ctx.sessions.len(),
        );
        let note = if ctx.attempt > 0 {
            self.choose_session(run, ctx, first_turn)?
        } else {
            None
        };
        let first_turn = note.as_deref().unwrap_or(first_turn);
        let started = self.run_attempt(phases, run, workspace, ctx, base, first_turn, resume);
        ctx.fresh_session = false;
        if started.is_err() {
            ctx.session_id = before.0;
            ctx.replaced_spent_usd = before.1;
            ctx.sessions.truncate(before.2);
        }
        started
    }

    /// Starts the phase's agent: the first attempt (`resume` false) or a later one, which resumes the session.
    /// `first_turn` is what the session is told first.
    #[allow(clippy::too_many_arguments)]
    fn run_attempt(
        &self,
        phases: &Phases,
        run: &str,
        workspace: &BuiltinWorkspace,
        ctx: &mut RunContext,
        base: &BaseEnvironment,
        first_turn: &str,
        resume: bool,
    ) -> Result<(), Halt> {
        let location = workspace
            .location()
            .ok_or_else(|| problem("the worktree has no location"))?;
        // A re-prompt is a new run with a new cap: only a later attempt of the same run has spent some of it.
        // A section retry runs under a fresh phase key (`resume == false`) but still resumes the prior session.
        let charge_prior_session = resume || ctx.report_dir_override.is_some();
        let run_left = if charge_prior_session {
            ctx.budget_left()
        } else {
            // What the run's earlier phases cost is spent, whichever phase is starting.
            ctx.budget_usd.map(|budget| budget - ctx.replaced_spent_usd)
        };
        let session_spent = (ctx.spent_usd - ctx.replaced_spent_usd).max(0.0);
        let role_left = ctx.role().budget.as_ref().map(|budget| {
            if charge_prior_session {
                budget.usd + ctx.session_budget_extra_usd - session_spent
            } else {
                budget.usd
            }
        });
        let budget_left = effective_budget_left(run_left, role_left);
        let floor = (self.config.floor)(ctx.quick.as_ref().map(|quick| quick.board.as_str()));
        let guard = DiskGuard::new(self.config.free_space.as_ref(), floor);
        let cache = self.board_cache(&guard, ctx, base)?;
        let Prepared {
            request,
            launch,
            env,
            program,
            version,
            run_dir,
            user,
        } = self.prepare_start(
            phases,
            run,
            workspace,
            ctx,
            base,
            first_turn,
            budget_left,
            cache.as_deref(),
        )?;
        if ctx.attempt == 0
            && let Some(quick) = ctx.quick.as_ref()
        {
            let round = ctx.rounds.get(&ctx.phase).copied().unwrap_or(1);
            let phase_id = ctx.phase_id();
            let (start_index, initial_state) = match ctx.point_wait.take() {
                Some(wait) if wait.point == collide_core::points::Point::PhaseBeforeStart => {
                    (wait.index, wait.state)
                }
                other => {
                    ctx.point_wait = other;
                    (0, BTreeMap::new())
                }
            };
            match self.run_phase_point(
                phases,
                run,
                quick,
                &ctx.repo,
                &location,
                collide_core::points::Point::PhaseBeforeStart,
                &ctx.phase,
                &phase_id,
                round,
                start_index,
                initial_state,
            ) {
                holds::PointOutcome::Passed => {}
                holds::PointOutcome::Unverified {
                    gate,
                    message,
                    index,
                    state,
                } => {
                    return Err(Halt::Unverified {
                        wait: PointWait {
                            point: collide_core::points::Point::PhaseBeforeStart,
                            index,
                            state,
                        },
                        gate,
                        message,
                    });
                }
                holds::PointOutcome::Failed(message) => {
                    self.record_phase_failure(run, &phase_id, &message);
                    return Err(problem(message).into());
                }
            }
        }
        self.warn_of_changed_instructions(
            run,
            ctx,
            &request.role,
            &request.cwd,
            Path::new(&location.git_dir),
        )?;
        self.write_run_token(&run_dir)?;
        let key = PhaseKey::new(run, &ctx.phase_id())
            .map_err(|error| problem(format!("the phase's name: {error}")))?;
        if let Some(version) = version {
            self.record_agent_version(run, version);
        }
        self.record_fingerprint(run, user, &env);
        if ctx.mode == RunMode::Interactive {
            // New session (0.11; ts-0409-wr): interactive Claude in a PTY. Collide sends no turn and no keys, so
            // Claude's trust prompt stays with the person.
            let spec = PhaseSpec {
                program,
                args: launch.argv,
                env,
                cwd: launch.cwd,
                stdio: ChildStdio::Pty { rows: 24, cols: 80 },
            };
            phases
                .start_phase(&key, &spec)
                .map_err(|error| problem(format!("starting the phase: {error}")))?;
            return Ok(());
        }
        let is_agy = is_antigravity(&request.role.agent);
        let phase_dir = run_dir.join(ctx.phase_id());
        let feed = if is_agy {
            AcpAdapter::new(antigravity_profile())
                .with_auto_permission(AutoPermission::Antigravity {
                    read_only: request.role.read_only,
                    away: ctx.presence == Presence::Absent,
                    allowed_write_dir: Some(phase_dir.clone()),
                })
                .feed(&request, &phase_dir)
        } else {
            let adapter = ClaudeAdapter;
            AgentFeed::new(adapter.session(&request), &phase_dir).close_after_turn()
        };
        let spec = PhaseSpec {
            program,
            args: launch.argv,
            env,
            cwd: launch.cwd,
            stdio: ChildStdio::Pipes,
        };
        let started = if resume && !is_agy {
            phases.resume_agent_phase(&key, &spec, feed)
        } else {
            phases.start_agent_phase(&key, &spec, feed)
        };
        started.map_err(|error| problem(format!("starting the phase: {error}")))?;
        if is_agy {
            // ACP writes `initialize` -> `session/new` -> `session/set_model` -> `session/prompt` via start_on_launch.
            return Ok(());
        }
        if let Err(error) = phases.send_turn(&key, first_turn) {
            // A person who stopped the run as it started closed the agent's input: that is a stop, not a failure, and
            // the phase's end records it ([`FileRuns::on_phase_end`]).
            if phases.stop_requested(&key) {
                return Ok(());
            }
            // A phase that was never told its task would wait for it for good.
            let _ = phases.stop_run(run, Some(Duration::from_secs(2)));
            return Err(problem(format!("sending the task to the phase: {error}")).into());
        }
        Ok(())
    }

    /// The `agent_version` part of the run's fingerprint (0.13): the version the phase runs on, whether it is in the tested
    /// range, and whether a smoke check passed for it.
    fn record_agent_version(&self, run: &str, version: ClaudeVersion) {
        let status = self.config.claude.status().agents.remove(0);
        let part = serde_json::json!({
            "agent": status.agent,
            "version": version.to_string(),
            "in_tested_range": status.in_tested_range,
            "smoke_passed": status.smoke.map(|smoke| smoke.passed),
        });
        self.config
            .metrics
            .fingerprint_part(run, "agent_version", &part.to_string());
    }

    /// A Queue item that says the agent tool was not ready (a version that failed its smoke check, or settings it
    /// ignored). It waits to be dismissed.
    fn push_agent_setup(&self, run: &str, phase: Option<&str>, title: &str) {
        self.log(&format!("run {run}: {title}"));
        self.config.queue.push(QueueItem {
            id: agent_setup_item_id(run),
            kind: QueueKind::AgentSetup,
            run: Some(run.to_string()),
            phase: phase.map(String::from),
            task: None,
            since_ms: self.now_ms(),
            title: title.to_string(),
            permission: None,
            untrusted_input: false,
            host: None,
            cache: None,
            reset_ms: None,
            show: Vec::new(),
            tokens: Vec::new(),
            answers: vec![AnswerKind::Dismiss],
            source: None,
            detail: None,
            status: None,
        });
    }

    /// Reads the version of the `claude` the base environment finds, for `daemon.agent_versions` and the daemon's start.
    /// It starts nothing else, and waits for the first capture for up to `wait`: before it there is nothing to read.
    pub fn read_claude_version(&self, wait: Duration) {
        let Some(base) = (self.config.base_env)(wait) else {
            return;
        };
        // Not scrubbed (ts-0247-vb): `claude --version` is Collide's own call, no agent runs, and it signs nothing in.
        let env = base.for_child(&env_strip(), &BTreeMap::new());
        match find_on_path(PROGRAM, env.get("PATH").map(String::as_str)) {
            Some(program) => {
                if let Err(error) = self.config.claude.read(&program, &env) {
                    self.log(&error.to_string());
                }
            }
            None => self.config.claude.note_no_binary(format!(
                "`{PROGRAM}` is not on the PATH of the base environment"
            )),
        }
    }

    /// Reads the person's own Claude settings as the phase's launch line will load them. A settings file that cannot be
    /// read is logged and gives `None`: a missing part is not an empty config.
    fn read_user_config(&self, run: &str, config: Option<RoleConfig>) -> Option<UserConfig> {
        match read_user_config(self.config.home.as_deref(), config) {
            Ok(user) => Some(user),
            Err(error) => {
                self.log(&format!(
                    "run {run}: the user config was not read, so none of it is fingerprinted: {error}"
                ));
                None
            }
        }
    }

    /// The `env` names to write blank, from the `env` object of the person's settings alone. Settings whose `env`
    /// cannot be read are logged and blank nothing: Claude cannot apply an `env` of that shape either.
    fn read_blanked_env(&self, run: &str, config: Option<RoleConfig>) -> Vec<String> {
        match read_blanked_env(self.config.home.as_deref(), config) {
            Ok(names) => names,
            Err(error) => {
                self.log(&format!(
                    "run {run}: the settings `env` was not read, so none of it is blanked: {error}"
                ));
                Vec::new()
            }
        }
    }

    /// Writes the user-config part of the run's fingerprint (0.13): the user's hooks, allow rules, default mode and
    /// flagged `env` by name and the endpoint's host, as [`FileRuns::read_user_config`] read them. A settings file that
    /// could not be read leaves the part out.
    fn record_fingerprint(
        &self,
        run: &str,
        user: Option<UserConfig>,
        env: &BTreeMap<String, String>,
    ) {
        let Some(mut user) = user else {
            return;
        };
        if user.endpoint.is_none() {
            user.endpoint = endpoint_in_environment(env);
        }
        self.config.metrics.fingerprint_part(
            run,
            "user_config",
            &user_config_fingerprint(&user).to_string(),
        );
    }

    /// Checks the floor for `path`. A volume under it is a pause; one that cannot be read is a refusal.
    fn disk_check(&self, guard: &DiskGuard, path: &Path, before: Before) -> Result<(), Halt> {
        match guard.check(path, before) {
            Ok(()) => Ok(()),
            Err(DiskError::Paused(pause)) => Err(Halt::Disk(pause)),
            Err(error) => Err(problem(error.to_string()).into()),
        }
    }

    fn pause_for_disk(&self, phases: &Phases, live: &mut Live, pause: &DiskPause) {
        let run = live.ctx.run.clone();
        let item = pause.queue_item();
        self.log(&format!("run {run}: {}", item.title));
        self.record_run_state(phases, live, pause.run_state());
        self.config.metrics.wait_started(
            &run,
            &live.ctx.phase_id(),
            WaitKind::Disk,
            Some(&disk_item_id(&run)),
        );
        self.config.queue.push(QueueItem {
            id: disk_item_id(&run),
            kind: QueueKind::DiskFull,
            run: Some(run),
            phase: None,
            task: None,
            since_ms: self.now_ms(),
            title: format!("{} ({})", item.title, item.detail),
            permission: None,
            untrusted_input: false,
            host: None,
            cache: None,
            reset_ms: None,
            show: Vec::new(),
            tokens: Vec::new(),
            answers: item.answers,
            source: None,
            detail: None,
            status: None,
        });
    }

    /// A start that failed after the run was recorded: the workspace is released and the run is `failed`.
    fn fail(&self, phases: &Phases, live: &mut Live) {
        self.remove_run_token(&live.ctx.run);
        if live.workspace.state() == WorkspaceState::InUse {
            self.end_workspace_phase(phases, live);
        }
        self.record_head(
            &live.ctx.run,
            &live.ctx.phase_id(),
            &live.workspace,
            Head::End,
        );
        self.record_run_state(phases, live, RunState::Failed {});
        self.config.store.delete_run_context(&live.ctx.run).ok();
    }

    fn end_workspace_phase(&self, phases: &Phases, live: &mut Live) {
        let run = live.ctx.run.as_str();
        match live.workspace.end_phase() {
            Ok(bytes) => {
                self.log(&format!("run {run}: its worktree uses {bytes} bytes"));
                self.config
                    .metrics
                    .workspace_bytes(run, &live.ctx.phase_id(), bytes);
            }
            Err(error) => self.log(&format!(
                "run {run}: its worktree was not measured: {error}"
            )),
        }
        self.record_workspace(
            phases,
            run,
            live.ctx.workspace_name(),
            Some(WorkspaceState::InUse),
            WorkspaceState::Idle,
        );
        // Last, so a write that waited for the phase finds its worktree idle.
        self.config.live.ended(run);
    }

    /// The daemon's end hook ([`crate::phases::PhaseEndHook`]) for a file-task run's phase: the workspace goes idle and
    /// the run ends as its phase did, and what the run was waiting for is dropped (its timer, its Queue items). A phase
    /// of another kind of run is none of this.
    pub fn on_phase_end(self: &Arc<Self>, phases: &Phases, end: &PhaseEnd) {
        let run = &end.key.run;
        let Some(live) = self.live_of(run) else {
            return;
        };
        let mut live = locked(&live);
        // The end of a phase the run is past, which a restart may report again.
        if end.key.phase != live.ctx.phase_id() {
            return;
        }
        // A start that failed has ended the run and said why; the stop of the phase it left is not the run's end.
        if matches!(
            live.ctx.run_state,
            RunState::Ended { .. } | RunState::Failed {} | RunState::Stopped {}
        ) {
            return;
        }
        // A held run is past its phase's end, so a restart that reports it again changes nothing.
        if holds::is_held(&live) {
            return;
        }
        // A run stopped while paused wrote nothing since its pause.
        if !matches!(live.ctx.run_state, RunState::Paused { .. }) {
            live.ctx.cache_written_ms = Some(self.now_ms());
            self.save(&live.ctx);
        }
        // If a take-over recorded a newer session id (for example after `/clear`), carry it forward so any later
        // headless resume uses the new session id.
        if let Some(new_id) = crate::adapters::claude::launch::latest_recorded_session_id(
            &self.config.runs_dir.join(run).join(&end.key.phase),
        ) && new_id != live.ctx.session_id
        {
            let old_id = std::mem::replace(&mut live.ctx.session_id, new_id.clone());
            live.ctx
                .sessions
                .push(format!("take-over changed session from {old_id} to {new_id}"));
            self.save(&live.ctx);
        }
        if live.workspace.state() == WorkspaceState::InUse {
            self.end_workspace_phase(phases, &mut live);
        }
        // Before the run shows as final and before its review item, so a client that sees either finds the finding.
        self.check_other_refs(phases, &mut live);
        self.cancel_timer(run);
        self.config.queue.clear_run(run, None);
        self.remove_run_token(run);
        // A phase that ended its turn without the canary ran without Collide's settings: the Queue says so, before the
        // run shows as failed, so a client that sees the failure finds the item.
        let record = self.config.store.phase_record(run, &end.key.phase);
        if matches!(&record, Ok(Some(record)) if record.failure.as_deref() == Some(SETTINGS_IGNORED_FAILURE))
        {
            self.push_agent_setup(run, Some(&end.key.phase), CANARY_FAILURE);
        }
        let mut outcome_override = None;
        if live.ctx.mode != RunMode::Interactive {
            match self.go_to_next_phase(phases, &mut live, &end.state) {
                next_phase::AfterPhase::Continued => return,
                next_phase::AfterPhase::End(state) => outcome_override = state,
            }
        }
        let to = outcome_override.unwrap_or_else(|| match end.state {
            PhaseState::Ended {} => RunState::Ended {
                outcome: NonEmpty::new(if live.ctx.quick.is_some() {
                    "done"
                } else {
                    "the phase ended"
                })
                .expect("the text is not empty"),
            },
            PhaseState::Stopped {} => RunState::Stopped {},
            _ => RunState::Failed {},
        });
        // A prompt run goes on to its review before it shows as final, so a client that sees it final finds the item.
        // A prompt run keeps its end head once its leftovers are committed, in `finish_quick`, so the span holds them.
        if live.ctx.quick.is_none() {
            self.record_head(run, &live.ctx.phase_id(), &live.workspace, Head::End);
        }
        let to = self.finish_quick(phases, &mut live, to);
        self.record_run_state(phases, &mut live, to);
        self.sync(&mut live);
        self.forget_context(&live);
    }

    /// The agent tool config files edited in `run`'s range (0.3), or empty when none were.
    pub fn config_edits(&self, run: &str) -> Vec<String> {
        self.live_of(run)
            .map(|live| locked(&live).ctx.config_edits.clone())
            .unwrap_or_default()
    }

    /// The guard mode the run was started with and its source, for a run the daemon holds a context of that has them.
    pub fn guard_of(&self, run: &str) -> Option<GuardChoice> {
        let live = self.live_of(run)?;
        locked(&live).ctx.guard
    }

    /// Whether a person is there to answer what would ask of the run. `present` for a run the daemon holds no record
    /// of: a request nobody can tell is refused is asked, as it always was.
    pub fn presence_of(&self, run: &str) -> Presence {
        locked(&self.presences)
            .get(run)
            .copied()
            .unwrap_or_default()
    }

    /// The role of a phase and the hosts that serve git for its run, for a host request (ts-0253-et). Every phase of a
    /// file run runs the built-in builder role. A run the daemon holds no record of has no git host but the fixed ones.
    pub fn host_facts(&self, key: &PhaseKey) -> HostFacts {
        let role = self
            .live_of(&key.run)
            .and_then(|live| locked(&live).ctx.phase_role_name.clone())
            .unwrap_or_else(|| BUILDER_ROLE_NAME.to_string());
        HostFacts {
            role,
            git_hosts: locked(&self.git_hosts)
                .get(&key.run)
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// The read-deny list of a phase, as the snapshot of its run holds it, for a request of a file tool (ts-0265-kd).
    /// The snapshot's `settings.json` is what the run was given and is there after a restart; it is written again at
    /// each start, so each request reads it. The working folder is the phase's own, from its `spec.json`. `None` when
    /// the run has no snapshot or no list in it, and when either file cannot be read (logged), so the request asks as
    /// it always did.
    pub fn read_guard(&self, key: &PhaseKey) -> Option<ReadGuard> {
        let run_dir = self.config.runs_dir.join(&key.run);
        let settings = run_dir.join("snapshot").join(SETTINGS_FILE);
        let text = match fs::read_to_string(&settings) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
            Err(error) => return self.read_guard_failed(key, &settings, &error),
        };
        let parsed: Result<Value, _> = serde_json::from_str(&text);
        let lists = match parsed {
            Ok(value) => read_lists(&value)?,
            Err(error) => return self.read_guard_failed(key, &settings, &error),
        };
        let spec = run_dir.join(&key.phase).join(shim_files::SPEC);
        let cwd = fs::read_to_string(&spec)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                serde_json::from_str::<Value>(&text).map_err(|error| error.to_string())
            })
            .and_then(|value| ShimSpec::from_json(&value).map_err(|error| error.to_string()));
        match cwd {
            Ok(spec) => {
                let att_dir = crate::attachments::attachments_dir(&run_dir);
                let attachments = crate::sandbox_plan::real_path(&att_dir).ok().map(|dir| {
                    AttachmentGuard {
                        dir,
                        allowed: crate::attachments::read_allowed(&run_dir),
                    }
                });
                Some(ReadGuard {
                    cwd: spec.cwd,
                    home: self.config.home.as_deref().map(PathBuf::from),
                    deny: lists.deny,
                    keep: lists.keep,
                    sessions: lists.sessions,
                    attachments,
                })
            }
            Err(error) => self.read_guard_failed(key, &spec, &error),
        }
    }

    fn read_guard_failed(
        &self,
        key: &PhaseKey,
        path: &Path,
        error: &dyn std::fmt::Display,
    ) -> Option<ReadGuard> {
        self.log(&format!(
            "phase {key}: {} was not read, so its read-deny list does not hold a request: {error}",
            path.display()
        ));
        None
    }

    /// The names of the person's Claude settings `env` that the phase's snapshot wrote blank at its last start, for a
    /// What each later attempt of `run` did with its agent's session, and why.
    pub fn sessions_of(&self, run: &str) -> Vec<String> {
        self.live_of(run)
            .map(|live| locked(&live).ctx.sessions.clone())
            .unwrap_or_default()
    }

    /// run the daemon holds a context of. Empty when it blanked none.
    pub fn env_blanked_of(&self, run: &str) -> Vec<String> {
        self.live_of(run)
            .map(|live| locked(&live).ctx.env_blanked.clone())
            .unwrap_or_default()
    }

    /// The names the scrub took out of the run's agent environment at the phase's last start, for a run the daemon
    /// holds a context of. Empty when it removed none.
    pub fn env_removed_of(&self, run: &str) -> Vec<String> {
        self.live_of(run)
            .map(|live| locked(&live).ctx.env_removed.clone())
            .unwrap_or_default()
    }

    /// The hosts the run's agent may reach without asking and the hosts left off with why, as of the phase's last
    /// start, for a run the daemon holds a context of. Both empty when it has none.
    pub fn hosts_of(&self, run: &str) -> RunHosts {
        self.live_of(run)
            .map(|live| locked(&live).ctx.hosts.clone())
            .unwrap_or_default()
    }

    /// The cap the run was started with, for a run the daemon holds a context of.
    pub fn budget_of(&self, run: &str) -> Option<f64> {
        let live = self.live_of(run)?;
        locked(&live).ctx.budget_usd
    }

    /// Whether the board's Desk started `run`.
    pub fn is_from_desk(&self, run: &str) -> bool {
        self.live_of(run).is_some_and(|live| {
            let live = locked(&live);
            live.ctx.quick.as_ref().is_some_and(|quick| quick.from_desk)
        })
    }

    /// An ended run needs nothing from a restart, except a prompt run, which review, accept and discard still need.
    fn forget_context(&self, live: &Live) {
        if live.ctx.quick.is_some() {
            return;
        }
        let run = &live.ctx.run;
        if let Err(error) = self.config.store.delete_run_context(run) {
            self.log(&format!("run {run}: its context was not deleted: {error}"));
        }
    }

    /// The daemon's pause hook ([`crate::phases::PhasePauseHook`]): the run is `paused` with the phase's cause and a
    /// Queue item says what it waits for. A usage limit starts a timer for the reset time; a budget that ran out waits
    /// for the person, who can only stop it in 3b.
    pub fn on_phase_pause(self: &Arc<Self>, phases: &Phases, paused: &PhasePause) {
        let run = &paused.key.run;
        let Some(live) = self.live_of(run) else {
            return;
        };
        self.remove_run_token(run);
        let mut live = locked(&live);
        if let Some(spent) = paused.pause.spent_usd {
            live.ctx.spent_usd = live.ctx.replaced_spent_usd + spent;
        }
        live.ctx.cache_written_ms = Some(self.now_ms());
        let mut cause = paused.pause.cause;
        // A limit that came while the pause was on its way: a run its person paused is not resumed by a timer.
        if std::mem::take(&mut live.ctx.pause_asked) && cause == PauseCause::UsageLimit {
            cause = PauseCause::Person;
        }
        self.record_run_state(phases, &mut live, RunState::Paused { cause });
        self.sync(&mut live);
        let since_ms = self.now_ms();
        match cause {
            PauseCause::UsageLimit => {
                let reset_ms = paused.pause.reset_at_ms;
                self.config.metrics.wait_started(
                    run,
                    &paused.key.phase,
                    WaitKind::UsageLimit,
                    Some(&limit_item_id(run)),
                );
                self.config.queue.push(QueueItem {
                    id: limit_item_id(run),
                    kind: QueueKind::UsageLimit,
                    run: Some(run.clone()),
                    phase: Some(paused.key.phase.clone()),
                    task: None,
                    since_ms,
                    title: "The agent reached its usage limit".to_string(),
                    permission: None,
                    untrusted_input: false,
                    host: None,
                    cache: None,
                    reset_ms,
                    show: Vec::new(),
                    tokens: Vec::new(),
                    answers: vec![AnswerKind::Resume, AnswerKind::Stop],
                    source: None,
                    detail: None,
                    status: None,
                });
                self.log(&format!(
                    "run {run}: paused for a usage limit{}",
                    reset_ms.map_or(String::new(), |ms| format!(", which resets at {ms} ms"))
                ));
                self.arm_timer(phases, run, reset_ms, self.config.limit_min_pause);
            }
            PauseCause::AskHuman => {
                let is_workflow = live
                    .ctx
                    .quick
                    .as_ref()
                    .is_some_and(|quick| quick.workflow != quick_run::QUICK.workflow);
                if is_workflow {
                    let spent = live.ctx.spent_usd;
                    let session_spent = (spent - live.ctx.replaced_spent_usd).max(0.0);
                    let run_left = live.ctx.budget_usd.map(|budget| budget - spent);
                    let role_cap = live
                        .ctx
                        .role()
                        .budget
                        .as_ref()
                        .map(|b| b.usd + live.ctx.session_budget_extra_usd);
                    let role_left = role_cap.map(|cap| cap - session_spent);
                    let run_over = run_left.is_some_and(|left| left <= 0.0);
                    let (scope, budget) = if run_over {
                        (BudgetScope::Run, live.ctx.budget_usd)
                    } else {
                        match (run_left, role_left, role_cap) {
                            (Some(rl), Some(pl), Some(_)) if rl <= pl => {
                                (BudgetScope::Run, live.ctx.budget_usd)
                            }
                            (_, _, Some(cap)) => (BudgetScope::Phase, Some(cap)),
                            (_, _, None) => (BudgetScope::Run, live.ctx.budget_usd),
                        }
                    };
                    self.hold_budget_ask(phases, &mut live, spent, budget, scope, BudgetWait::Resume);
                    self.log(&format!("run {run}: paused at ask_human, budget reached"));
                } else {
                    let item = budget_item_id(run);
                    self.config.metrics.wait_started(
                        run,
                        &paused.key.phase,
                        WaitKind::Budget,
                        Some(&item),
                    );
                    self.append(
                        phases,
                        run,
                        EventBody::BudgetExceeded {
                            run: run.clone(),
                            scope: BudgetScope::Phase,
                        },
                    );
                    self.append(
                        phases,
                        run,
                        EventBody::AskHumanAsked {
                            run: run.clone(),
                            cause: "budget".to_string(),
                            queue_item: item.clone(),
                        },
                    );
                    self.config.queue.push(QueueItem {
                        id: item,
                        kind: QueueKind::BudgetExceeded,
                        run: Some(run.clone()),
                        phase: Some(paused.key.phase.clone()),
                        task: None,
                        since_ms,
                        title: "The phase used its whole budget".to_string(),
                        permission: None,
                        untrusted_input: false,
                        host: None,
                        cache: None,
                        reset_ms: None,
                        show: Vec::new(),
                        tokens: Vec::new(),
                        answers: vec![AnswerKind::Stop],
                        source: None,
                        detail: None,
                        status: None,
                    });
                    self.log(&format!("run {run}: paused, its phase used its budget"));
                }
            }
            // A phase never pauses for the cache: only a run waits for it, before it has a phase.
            PauseCause::Person => self.held_by_person(run, &paused.key.phase),
            PauseCause::Disk | PauseCause::Cache => {}
        }
        // A single-phase `collide/quick` run has no step to go on to, so Stop is the only answer its budget item
        // takes: the run stops here and goes to its review, where its work is re-prompted or discarded. The item stays
        // for the person to answer if the stop fails.
        let budget_ran_out = cause == PauseCause::AskHuman
            && live
                .ctx
                .quick
                .as_ref()
                .is_some_and(|quick| quick.workflow == quick_run::QUICK.workflow);
        let phase = live.ctx.phase_id();
        drop(live);
        if budget_ran_out {
            self.record_budget_failure(run, &phase);
            if let Err(error) = phases.stop_run(run, None) {
                self.log(&format!("run {run}: not stopped after its budget: {error}"));
            }
        }
    }

    /// Keeps `message` as the phase's failure in the store so the run's record and Review item name the cause.
    pub(super) fn record_phase_failure(&self, run: &str, phase: &str, message: &str) {
        let store = &self.config.store;
        let mut record = match store.phase_record(run, phase) {
            Ok(found) => found.unwrap_or_default(),
            Err(error) => {
                self.log(&format!(
                    "run {run}: its phase's record was not read: {error}"
                ));
                return;
            }
        };
        record.failure = Some(message.to_string());
        if let Err(error) = store.set_phase_record(run, phase, &record) {
            self.log(&format!(
                "run {run}: its phase failure was not recorded: {error}"
            ));
        }
    }

    /// Keeps `budget` as the phase's failure, as a phase that failed on its budget has it, so the run's record says why
    /// it stopped. A pause is not a failure and records none, and a run that stops after its budget is not a pause.
    fn record_budget_failure(&self, run: &str, phase: &str) {
        self.record_phase_failure(run, phase, &failure_text(&PhaseFailure::Budget));
    }

    fn append(&self, phases: &Phases, run: &str, body: EventBody) {
        let written = phases.append_event(
            Actor {
                kind: ActorKind::Workflow,
                run: Some(run.to_string()),
                phase: None,
            },
            body,
        );
        if let Err(error) = written {
            self.log(&format!("run {run}: an event was not stored: {error}"));
        }
    }

    /// After a start: the runs that were paused for a usage limit when the last daemon ended get their timers, which
    /// resume them at the reset time or at once when it passed while no daemon ran. A pause that this start already
    /// found (a phase that paused while no daemon ran) has its timer.
    pub fn recover(self: &Arc<Self>, phases: &Phases) {
        let runs: Vec<Arc<Mutex<Live>>> = locked(&self.live).values().cloned().collect();
        for live in runs {
            let (run, state) = {
                let live = locked(&live);
                (live.ctx.run.clone(), live.ctx.run_state.clone())
            };
            if state
                == (RunState::Paused {
                    cause: PauseCause::UsageLimit,
                })
                && !locked(&self.timers).contains_key(&run)
            {
                let reset_ms = self
                    .config
                    .queue
                    .get(&limit_item_id(&run))
                    .and_then(|item| item.reset_ms);
                self.log(&format!("run {run}: still paused for a usage limit"));
                self.arm_timer(phases, &run, reset_ms, Duration::ZERO);
            }
        }
        self.recover_pauses(phases);
        self.recover_due_phases(phases);
        self.recover_gates(phases);
        self.recover_cache_waits(phases);
        self.recover_accepts(phases);
        self.recover_discards(phases);
        self.remove_stale_run_tokens();
    }

    /// Removes the token file of every run that is not running, after a start has adopted the phases it found: the end
    /// of a run that finished while no daemon ran removed its own file, so what is left is a file a crash left, which
    /// would sign in as a run that is over ([`crate::run_token::run_of_token`]). A run the daemon holds no context of
    /// is not running.
    fn remove_stale_run_tokens(&self) {
        let Ok(entries) = fs::read_dir(&self.config.runs_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Some(run) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let Some(token) = run_token::token_path(&self.config.runs_dir, &run) else {
                continue;
            };
            if fs::symlink_metadata(&token).is_err() {
                continue;
            }
            let running = self
                .live_of(&run)
                .is_some_and(|live| locked(&live).ctx.run_state == RunState::Running {});
            if !running {
                self.remove_run_token(&run);
            }
        }
    }

    /// The runs that were waiting for their board's toolchain cache when the last daemon ended wait for it again: the
    /// clone starts again (or the cache is found made), then each run goes on. The other way to go, a pause with
    /// Resume, would ask the person for what they did not do; the wait costs nothing to repeat, since a clone that was
    /// stopped left no cache folder ([`toolchain_cache::ensure`]).
    fn recover_cache_waits(self: &Arc<Self>, phases: &Phases) {
        let runs: Vec<Arc<Mutex<Live>>> = locked(&self.live).values().cloned().collect();
        let waiting = RunState::Paused {
            cause: PauseCause::Cache,
        };
        for live in runs {
            let mut live = locked(&live);
            if live.ctx.run_state != waiting {
                continue;
            }
            let run = live.ctx.run.clone();
            if let Err(message) = self.wait_for_cache(phases, &mut live) {
                self.log(&format!("run {run}: not waiting for its cache: {message}"));
                self.fail_after_answer(phases, &mut live, &message);
            }
        }
    }

    /// Starts a thread that resumes the run when its limit has reset. A limit with no reset time has no timer: only the
    /// person's Resume answer resumes it.
    ///
    /// The thread looks at the wall clock every [`FileRunConfig::limit_poll`], so a machine that slept past the reset
    /// resumes on its first look after waking, and a clock set forward does too. It does not count down. The pause is
    /// at least [`FileRunConfig::limit_min_pause`] long on the continuous clock, which keeps a reset time that is
    /// already past from resuming into the same limit over and over. The length of the pause is read on the
    /// continuous clock too, which keeps counting while the machine sleeps. A pause that an earlier daemon began has no
    /// floor: it has already lasted.
    fn arm_timer(
        self: &Arc<Self>,
        phases: &Phases,
        run: &str,
        reset_ms: Option<u64>,
        floor: Duration,
    ) {
        let Some(reset_ms) = reset_ms else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        locked(&self.timers).insert(run.to_string(), cancel.clone());
        let runs = self.clone();
        let phases = phases.clone();
        let named = run.to_string();
        let spawned = thread::Builder::new()
            .name(format!("collide-limit-{run}"))
            .spawn(move || runs.wait_for_reset(&phases, &named, reset_ms, floor, &cancel));
        match spawned {
            Ok(handle) => locked(&self.timer_threads).push(handle),
            Err(error) => self.log(&format!(
                "run {run}: the thread that waits for the reset could not start: {error}"
            )),
        }
    }

    fn wait_for_reset(
        &self,
        phases: &Phases,
        run: &str,
        reset_ms: u64,
        floor: Duration,
        cancel: &AtomicBool,
    ) {
        let paused_at = self.config.clocks.read(Clock::Continuous).nanos;
        let floor = u64::try_from(floor.as_nanos()).unwrap_or(u64::MAX);
        loop {
            if self.closed.load(Ordering::SeqCst) || cancel.load(Ordering::SeqCst) {
                return;
            }
            let paused_for = self
                .config
                .clocks
                .read(Clock::Continuous)
                .nanos
                .saturating_sub(paused_at);
            if self.now_ms() >= reset_ms && paused_for >= floor {
                self.timers_forget(run);
                if let Some(item) = self.config.queue.take(&limit_item_id(run)) {
                    self.log(&format!(
                        "run {run}: its limit reset after a pause of {} s; resuming",
                        paused_for / 1_000_000_000
                    ));
                    if let Err(message) = self.resume_limit(phases, item) {
                        self.log(&format!("run {run}: not resumed: {message}"));
                    }
                }
                return;
            }
            (self.config.sleep)(self.config.limit_poll);
        }
    }

    fn timers_forget(&self, run: &str) {
        locked(&self.timers).remove(run);
    }

    fn cancel_timer(&self, run: &str) {
        if let Some(cancel) = locked(&self.timers).remove(run) {
            cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Resumes a run that paused for a usage limit: the run goes `running`, and the phase's session is resumed by its
    /// id with the budget it has left. `item` is the limit's Queue item, taken out by the caller, so one resume acts.
    /// A resume that could not start puts the run back to `paused` and the item back in the Queue.
    fn resume_limit(&self, phases: &Phases, item: QueueItem) -> Result<(), String> {
        let run = item.run.clone().unwrap_or_default();
        self.cancel_timer(&run);
        let restore = |message: String| {
            self.config.queue.restore(item.clone());
            message
        };
        let Some(live) = self.live_of(&run) else {
            return Err(restore(format!("the daemon has no run {run:?}")));
        };
        let Some(base) = (self.config.base_env)(self.config.capture_wait) else {
            return Err(restore(
                "the base environment was not captured in time, so no phase can resume".to_string(),
            ));
        };
        self.resume_session(phases, &mut locked(&live), &base)
            .map_err(restore)
    }

    /// Goes on in the session of a run whose phase paused. One that could not start leaves the run paused as it was.
    fn resume_session(
        &self,
        phases: &Phases,
        live: &mut Live,
        base: &BaseEnvironment,
    ) -> Result<(), String> {
        let run = live.ctx.run.clone();
        let paused = live.ctx.run_state.clone();
        self.record_run_state(phases, live, RunState::Running {});
        live.ctx.attempt += 1;
        let first_turn = RESUME_TURN;
        let Live { workspace, ctx } = live;
        let started = self.start_attempt(phases, &run, workspace, ctx, base, first_turn, true);
        if let Err(halt) = started {
            let message = match halt {
                Halt::Refused(problems) => problems
                    .into_iter()
                    .map(|each| each.message)
                    .collect::<Vec<_>>()
                    .join("; "),
                Halt::Disk(pause) => pause.queue_item().title,
                Halt::Unverified { message, .. } => message,
            };
            live.ctx.attempt -= 1;
            self.record_run_state(phases, live, paused);
            self.sync(live);
            return Err(message);
        }
        self.sync(live);
        self.log(&format!(
            "run {run}: resumed (attempt {})",
            live.ctx.attempt + 1
        ));
        Ok(())
    }

    /// Resumes a run that paused for disk: the start goes on from the step the floor stopped. A floor that is still
    /// there pauses it again with a new item.
    fn resume_disk(self: &Arc<Self>, phases: &Phases, item: QueueItem) -> Result<(), String> {
        let run = item.run.clone().unwrap_or_default();
        let restore = |message: String| {
            self.config.queue.restore(item.clone());
            message
        };
        let Some(live) = self.live_of(&run) else {
            return Err(restore(format!("the daemon has no run {run:?}")));
        };
        let Some(base) = (self.config.base_env)(self.config.capture_wait) else {
            return Err(restore(
                "the base environment was not captured in time, so no phase can start".to_string(),
            ));
        };
        let mut live = locked(&live);
        self.record_run_state(phases, &mut live, RunState::Running {});
        let launched = self.launch(phases, &run, &mut live, &base);
        self.sync(&mut live);
        let halted = self.settle_wait(phases, &mut live, launched);
        match halted {
            Ok(()) => Ok(()),
            Err(Halt::Disk(pause)) => {
                self.pause_for_disk(phases, &mut live, &pause);
                Ok(())
            }
            Err(Halt::Unverified {
                wait,
                gate,
                message,
            }) => {
                self.pause_for_point_unverified(phases, &mut live, wait, &gate, &message);
                Ok(())
            }
            Err(Halt::Refused(problems)) => {
                // Keep the run context and restore the Queue item so a re-prompted run keeps `followed_by` and a
                // prompt run keeps a way to Stop/Discard its worktree (ts-0560-cc r3-A-1, r3-A-2).
                if live.workspace.state() == WorkspaceState::InUse {
                    self.end_workspace_phase(phases, &mut live);
                }
                self.record_run_state(
                    phases,
                    &mut live,
                    RunState::Paused {
                        cause: collide_core::state::PauseCause::Disk,
                    },
                );
                Err(restore(
                    problems
                        .into_iter()
                        .map(|each| each.message)
                        .collect::<Vec<_>>()
                        .join("; "),
                ))
            }
        }
    }

    /// Stops a run that is between two phases, paused for disk, or waits for its board's toolchain cache: no phase has
    /// anything to signal (a running gate is stopped first, `stop_gate`), so the run is recorded `stopped` and its Queue items are dropped. A run that waited for the
    /// cache stops waiting; the clone goes on and is kept for the next run. `None` for any other run, which
    /// [`Phases::stop_run`] stops. The worktree is left as it was (`provisioning` means none was made; `ready` can be
    /// removed).
    pub fn stop_unstarted(
        &self,
        phases: &Phases,
        run: &str,
        grace: Option<Duration>,
    ) -> Option<StopReport> {
        let live = self.live_of(run)?;
        // A phase that is starting holds the run's lock for as long as its agent takes to answer. It can be signalled.
        if phases.run_phases(run).iter().any(|(_, state)| {
            matches!(
                state,
                PhaseState::Pending {} | PhaseState::Running {} | PhaseState::Paused { .. }
            )
        }) {
            return None;
        }
        let mut live = locked(&live);
        let has_started =
            PhaseKey::new(run, &live.ctx.phase_id()).is_ok_and(|key| phases.state(&key).is_some());
        let held = holds::is_held(&live);
        if has_started && !held {
            return None;
        }
        let unstarted = |cause| live.ctx.run_state == RunState::Paused { cause };
        let between_phases = next_phase::is_due(&live);
        if !unstarted(PauseCause::Disk)
            && !unstarted(PauseCause::Cache)
            && !unstarted(PauseCause::Person)
            && !between_phases
            && !held
        {
            return None;
        }
        live.ctx.phase_due = false;
        live.ctx.gate_next = None;
        live.ctx.point_wait = None;
        live.ctx.human_phase = None;
        live.ctx.ask_phase = None;
        live.ctx.budget_wait = None;
        for runs in locked(&self.cache_waits).values_mut() {
            runs.retain(|waiting| waiting != run);
        }
        self.config.queue.clear_run(run, None);
        // Before the leftovers are committed, so a gate cannot write to the worktree after that.
        let report = self.stop_gate(phases, run, grace);
        let to = self.finish_quick(phases, &mut live, RunState::Stopped {});
        self.record_run_state(phases, &mut live, to);
        self.forget_context(&live);
        Some(report)
    }

    /// Answers a Queue item, once: the item is taken out of the Queue before anything is done, so two answers never
    /// both act. A permission request goes to the agent (allow or deny, never "always"); Resume resumes a run paused
    /// for a limit or for disk; Stop stops the run. An answer that could not be carried out is `refused` with its
    /// reason and the item stays.
    pub fn answer(
        self: &Arc<Self>,
        phases: &Phases,
        item_id: &str,
        answer: &QueueAnswer,
        answered_by: &str,
    ) -> Result<QueueAnswerResult, AnswerError> {
        let item =
            self.config.queue.get(item_id).ok_or_else(|| {
                AnswerError::NotFound(format!("the Queue has no item {item_id:?}"))
            })?;
        let kind = answer_kind(answer);
        if !item.answers.contains(&kind) {
            return Err(AnswerError::Invalid(format!(
                "item {item_id:?} takes {:?}, not {kind:?}",
                item.answers
            )));
        }
        let refused = |message: String| Ok(QueueAnswerResult::Refused { message });
        // Saved before transitions that may end the run so `finish_run_questions` sees the answer; cleared on refusal.
        let mut saved_question: Option<(i64, String)> = None;
        let outcome = match answer {
            QueueAnswer::Permission { reply } => {
                let (Some(run), Some(phase), Some(request)) =
                    (&item.run, &item.phase, &item.permission)
                else {
                    return refused(format!("item {item_id:?} holds no request"));
                };
                let key = PhaseKey::new(run, phase)
                    .map_err(|error| AnswerError::Invalid(error.to_string()))?;
                phases.answer_permission(&key, &request.id, reply.clone())
            }
            QueueAnswer::Host { reply } => {
                let (Some(run), Some(phase), Some(request)) =
                    (&item.run, &item.phase, &item.permission)
                else {
                    return refused(format!("item {item_id:?} holds no request"));
                };
                let key = PhaseKey::new(run, phase)
                    .map_err(|error| AnswerError::Invalid(error.to_string()))?;
                phases.answer_host(&key, &request.id, reply.clone())
            }
            QueueAnswer::Proceed {} => match self.config.queue.take(item_id) {
                None => Err(format!("item {item_id:?} was answered already")),
                Some(taken) if taken.kind == QueueKind::AskHuman => {
                    saved_question = self
                        .save_question_answer(&taken.id, "proceed", answered_by)
                        .map(|seq| (seq, taken.id.clone()));
                    self.resume_ask_human(phases, taken, None)
                }
                Some(taken) if taken.kind == QueueKind::Unverified => {
                    self.answer_unverified(phases, taken, true)
                }
                Some(_) => Err(format!("an item of this kind does not take {kind:?} yet")),
            },
            QueueAnswer::Text { text } => match self.config.queue.take(item_id) {
                None => Err(format!("item {item_id:?} was answered already")),
                Some(taken) if !taken.tokens.is_empty() => {
                    if matches!(taken.kind, QueueKind::AskHuman | QueueKind::HumanPhase) {
                        saved_question = self
                            .save_question_answer(&taken.id, text, answered_by)
                            .map(|seq| (seq, taken.id.clone()));
                    }
                    self.answer_token(phases, taken, text)
                }
                Some(taken) if taken.kind == QueueKind::AskHuman => {
                    saved_question = self
                        .save_question_answer(&taken.id, text, answered_by)
                        .map(|seq| (seq, taken.id.clone()));
                    self.resume_ask_human(phases, taken, Some(text.clone()))
                }
                Some(_) => Err(format!("an item of this kind does not take {kind:?} yet")),
            },
            QueueAnswer::Retry {} => match self.config.queue.take(item_id) {
                None => Err(format!("item {item_id:?} was answered already")),
                Some(taken) if taken.kind == QueueKind::Unverified => {
                    self.answer_unverified(phases, taken, false)
                }
                Some(_) => Err(format!("an item of this kind does not take {kind:?} yet")),
            },
            QueueAnswer::RaiseCap { amount } => match self.config.queue.take(item_id) {
                None => Err(format!("item {item_id:?} was answered already")),
                Some(taken) => {
                    if matches!(taken.kind, QueueKind::AskHuman | QueueKind::HumanPhase) {
                        saved_question = self
                            .save_question_answer(
                                &taken.id,
                                &format!("raise_cap:{}", amount.amount),
                                answered_by,
                            )
                            .map(|seq| (seq, taken.id.clone()));
                    }
                    self.raise_budget(phases, taken, amount)
                }
            },
            QueueAnswer::Resume {} => match self.config.queue.take(item_id) {
                None => Err(format!("item {item_id:?} was answered already")),
                Some(taken) if taken.kind == QueueKind::DiskFull => self.resume_disk(phases, taken),
                Some(taken) => self.resume_limit(phases, taken),
            },
            QueueAnswer::Stop {} => match self.config.queue.take(item_id) {
                None => Err(format!("item {item_id:?} was answered already")),
                Some(taken) => {
                    if matches!(taken.kind, QueueKind::AskHuman | QueueKind::HumanPhase) {
                        saved_question = self
                            .save_question_answer(&taken.id, "stop", answered_by)
                            .map(|seq| (seq, taken.id.clone()));
                    }
                    let run = taken.run.clone().unwrap_or_default();
                    if let Some(report) = self.stop_unstarted(phases, &run, None) {
                        for problem in &report.problems {
                            self.log(&format!("stop of run {run}: {problem}"));
                        }
                        Ok(())
                    } else {
                        phases.stop_run(&run, None).map(|_| ()).map_err(|error| {
                            self.config.queue.restore(taken);
                            error.to_string()
                        })
                    }
                }
            },
            QueueAnswer::Dismiss {} => match self.config.queue.take(item_id) {
                Some(taken) => {
                    if taken.kind == QueueKind::OutcomeUnknown {
                        self.dismiss_unknown(phases, &taken);
                        Ok(())
                    } else if taken.kind == QueueKind::AskHuman {
                        saved_question = self
                            .save_question_answer(&taken.id, "dismiss", answered_by)
                            .map(|seq| (seq, taken.id.clone()));
                        self.dismiss_ask_human(phases, taken)
                    } else {
                        Ok(())
                    }
                }
                None => Err(format!("item {item_id:?} was answered already")),
            },
            QueueAnswer::Acknowledge {} => match self.config.queue.take(item_id) {
                None => Err(format!("item {item_id:?} was answered already")),
                Some(taken) if taken.kind == QueueKind::Acknowledge => {
                    self.acknowledge_config(taken)
                }
                Some(_) => Err(format!("an item of this kind does not take {kind:?} yet")),
            },
            QueueAnswer::Accept {} => return Ok(self.accept(phases, item_id)),
            QueueAnswer::Reprompt {
                prompt,
                budget_usd,
                presence,
            } => {
                return Ok(self.reprompt(phases, item_id, prompt, *budget_usd, *presence));
            }
            QueueAnswer::Discard {} => return Ok(self.discard(phases, item_id)),
        };
        match outcome {
            Ok(()) => {
                if let Some((seq, _)) = saved_question {
                    self.export_question_seq(phases, seq);
                }
                Ok(QueueAnswerResult::Done {})
            }
            Err(message) => {
                if let Some((seq, id)) = saved_question {
                    self.clear_question_answer(seq, &id);
                }
                refused(message)
            }
        }
    }

    /// Records the run's move to `to`, from the state the context holds, and keeps `to` in the context.
    fn record_run_state(&self, phases: &Phases, live: &mut Live, to: RunState) {
        let run = live.ctx.run.clone();
        let is_final = matches!(
            to,
            RunState::Ended { .. } | RunState::Failed {} | RunState::Stopped {}
        );
        if is_final {
            let was_final = matches!(
                live.ctx.run_state,
                RunState::Ended { .. } | RunState::Failed {} | RunState::Stopped {}
            );
            if !was_final {
                self.write_handoff_note(&run, &live.ctx, &to);
                self.finish_run_questions(phases, &run, live.ctx.quick.as_ref());
            }
            if let Some(quick) = &live.ctx.quick {
                self.release_claim(&quick.board, &quick.task, &run);
            }
        }
        let from = std::mem::replace(&mut live.ctx.run_state, to.clone());
        if let Err(error) = self.record_run(phases, &run, Some(from), to) {
            self.log(&format!("run {run}: a move was not recorded: {error}"));
        }
    }

    fn record_run(
        &self,
        phases: &Phases,
        run: &str,
        from: Option<RunState>,
        to: RunState,
    ) -> Result<(), crate::store::StoreError> {
        let metrics = &self.config.metrics;
        match (&from, &to) {
            (None, RunState::Running {}) => metrics.run_started(run),
            (_, RunState::Ended { .. }) => metrics.run_ended(run, "ended"),
            (_, RunState::Failed {}) => metrics.run_ended(run, "failed"),
            (_, RunState::Stopped {}) => metrics.run_ended(run, "stopped"),
            _ => {}
        }
        phases.append_event(
            Actor {
                kind: ActorKind::Workflow,
                run: Some(run.to_string()),
                phase: None,
            },
            EventBody::RunTransition {
                run: run.to_string(),
                from,
                to,
            },
        )
    }

    /// Records a move of the workspace named `workspace`, made by `run`: the two are the same for a run that made its
    /// worktree, and not for one that took it over.
    fn record_workspace(
        &self,
        phases: &Phases,
        run: &str,
        workspace: &str,
        from: Option<WorkspaceState>,
        to: WorkspaceState,
    ) {
        let written = phases.append_event(
            Actor {
                kind: ActorKind::Workflow,
                run: Some(run.to_string()),
                phase: None,
            },
            EventBody::WorkspaceTransition {
                workspace: workspace.to_string(),
                from,
                to,
            },
        );
        if let Err(error) = written {
            self.log(&format!(
                "run {run}: a workspace event was not stored: {error}"
            ));
        }
    }

    /// Rebuilds the feed of a phase the daemon did not start, from its journal ([`crate::phases::FeedRebuilder`]): the
    /// session starts as the run's attempt did, so a permission request asked before a restart is pending again.
    pub fn rebuild_feed(&self, key: &PhaseKey, dir: &Path) -> Option<AgentFeed> {
        let live = self.live_of(&key.run)?;
        let (start, pausing, role, presence, model, cwd) = {
            let live = locked(&live);
            (
                live.ctx.session_start(),
                live.ctx.pause_asked,
                live.ctx.role(),
                live.ctx.presence,
                live.ctx.model.clone(),
                PathBuf::from(&live.ctx.workspace_path),
            )
        };
        if is_antigravity(&role.agent) {
            let adapter = AcpAdapter::new(antigravity_profile()).with_auto_permission(
                AutoPermission::Antigravity {
                    read_only: role.read_only,
                    away: presence == Presence::Absent,
                    allowed_write_dir: Some(dir.to_path_buf()),
                },
            );
            return match adapter.rebuild_feed_in(&cwd, model.as_ref(), dir) {
                Ok(feed) => Some(feed.pausing(pausing)),
                Err(error) => {
                    self.log(&format!(
                        "phase {key}: its ACP session could not be rebuilt from the journal: {error}"
                    ));
                    None
                }
            };
        }
        match AgentFeed::rebuild(Box::new(ClaudeSession::new(start).expecting_canary()), dir) {
            Ok(feed) => Some(feed.close_after_turn().pausing(pausing)),
            Err(error) => {
                self.log(&format!(
                    "phase {key}: its session could not be rebuilt from the journal: {error}"
                ));
                None
            }
        }
    }
}

/// The workspace a context describes, as the daemon that stored it left it.
fn restored_workspace(config: &FileRunConfig, ctx: &RunContext) -> BuiltinWorkspace {
    BuiltinWorkspace::restored(
        WorkspaceSpec {
            kind: WorkspaceKind::Task,
            repo: PathBuf::from(&ctx.repo),
            path: PathBuf::from(&ctx.workspace_path),
            branch: ctx.branch.clone(),
            base: ctx
                .quick
                .as_ref()
                .map_or_else(|| "HEAD".to_string(), |quick| quick.base_commit.clone()),
        },
        ctx.git_dir.as_ref().map(PathBuf::from),
        ctx.workspace_state,
    )
    .with_git_env(config.git_env.clone())
}

/// The name of the run's token file in the run's folder (ts-0247-vb), and its mode: only the daemon's user reads it.
pub const RUN_TOKEN_FILE: &str = "token";
const RUN_TOKEN_MODE: u32 = 0o600;

/// What is added to the base environment after the adapter's strip, later over earlier: the role's own `env`, the
/// adapter's context variables (`LaunchSpec::env`), then the run's markers. A context variable is set after the role's
/// `env`, so a role cannot override one (ts-0065-kx decision 3).
pub fn layered_env(
    role_env: &BTreeMap<String, String>,
    context_env: &BTreeMap<String, String>,
    run: &str,
    run_start_us: u64,
) -> BTreeMap<String, String> {
    let mut extra = role_env.clone();
    extra.extend(context_env.clone());
    extra.insert(crate::stop::RUN_MARKER.to_string(), run.to_string());
    extra.insert(RUN_START_MARKER.to_string(), run_start_us.to_string());
    extra
}

/// The effective `--max-budget-usd` for a launch: the tighter of the run's remaining total and the role's remaining
/// per-phase budget.
fn effective_budget_left(run_left: Option<f64>, role_left: Option<f64>) -> Option<f64> {
    match (run_left, role_left) {
        (Some(run), Some(role)) => Some(run.min(role)),
        (Some(run), None) => Some(run),
        (None, Some(role)) => Some(role),
        (None, None) => None,
    }
}

/// Why `budget_usd` cannot cap a phase: it is not an amount above zero.
fn budget_problem(budget_usd: Option<f64>) -> Option<String> {
    let usd = budget_usd?;
    (!usd.is_finite() || usd <= 0.0).then(|| format!("the budget {usd} is not above zero"))
}

/// The text of the task file: a file, not empty, and not larger than [`MAX_TASK_BYTES`].
fn read_task(path: &str) -> Result<String, String> {
    if !Path::new(path).is_absolute() {
        return Err(format!("the task file {path:?} is not an absolute path"));
    }
    let file = fs::File::open(path).map_err(|error| format!("the task file {path}: {error}"))?;
    let mut text = String::new();
    file.take(MAX_TASK_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|error| format!("the task file {path} is not readable text: {error}"))?;
    if text.len() as u64 > MAX_TASK_BYTES {
        return Err(format!(
            "the task file {path} is over {MAX_TASK_BYTES} bytes"
        ));
    }
    if text.trim().is_empty() {
        return Err(format!("the task file {path} is empty"));
    }
    Ok(text)
}

/// The most a task file may hold: it is one message to the agent.
pub const MAX_TASK_BYTES: u64 = 256 * 1024;

fn write_snapshot(request: &LaunchRequest, dir: &Path, definition: &str) -> Result<(), Halt> {
    let files = snapshot_files(request, definition, &Map::new())
        .map_err(|error| problem(format!("the snapshot: {error}")))?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|error| problem(format!("making {}: {error}", dir.display())))?;
    for (name, text) in files.named() {
        let path = dir.join(name);
        fs::write(&path, text)
            .map_err(|error| problem(format!("writing {}: {error}", path.display())))?;
    }
    if request.role.repo_instructions != Some(RepoInstructions::None) {
        write_skills_plugin(dir, &request.cwd).map_err(|error| {
            problem(format!(
                "writing the skills plugin in {}: {error}",
                dir.display()
            ))
        })?;
    }
    Ok(())
}

/// The first file called `program` in a folder of `path` that is a file with an execute bit.
pub(crate) fn find_on_path(program: &str, path: Option<&str>) -> Option<PathBuf> {
    std::env::split_paths(path?)
        .filter(|dir| !dir.as_os_str().is_empty())
        .find_map(|dir| crate::os::program_in(&dir, program))
}

/// A random version 4 UUID, from the system's random source.
pub(crate) fn new_uuid() -> std::io::Result<String> {
    let mut bytes = [0u8; 16];
    crate::os::random_bytes(&mut bytes)?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    ))
}

/// Reads the user's preferred model of each phase from `phase_models.json` beside `runs_dir` (`ts-0563-sp`).
/// Distinguishes a missing file (`Ok(None)`) from read/parse errors (`Err(...)`).
/// Applies only to newly launched phases; never mutates an already-running phase.
fn load_preferred_phase_models(runs_dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let Some(parent) = runs_dir.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return Ok(BTreeMap::new());
    };
    let path = parent.join("phase_models.json");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(err) => return Err(format!("reading {}: {err}", path.display())),
    };
    let map: BTreeMap<String, String> =
        serde_json::from_str(&text).map_err(|err| format!("parsing {}: {err}", path.display()))?;
    Ok(map)
}
/// Each phase's preferred model, resolved for a launch (`ts-0563-sp`). A preference is an alias of models.yaml, or a
/// model's own name as Compare models shows it; one that is neither is returned apart, to be logged.
fn preferred_models(
    runs_dir: &Path,
    mapping: &BTreeMap<String, ModelRef>,
) -> Result<(BTreeMap<String, ModelRef>, Vec<String>), String> {
    let mut models = BTreeMap::new();
    let mut refused = Vec::new();
    for (phase, pref) in load_preferred_phase_models(runs_dir)? {
        match resolve_model_alias(&pref, mapping, None) {
            Ok(model) => {
                models.insert(phase, model);
            }
            Err(_) if check_model_name(&pref, &pref, None).is_ok() => {
                models.insert(
                    phase,
                    ModelRef {
                        name: pref,
                        id: None,
                    },
                );
            }
            Err(_) => refused.push(pref),
        }
    }
    Ok((models, refused))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortened_phase_name_reads_back_as_the_workflow_name() {
        for name in ["review", "adjudicate", "closing_fix", "acceptance", "build"] {
            let first = phase_id(name, 1);
            assert_eq!(phase_of(&first), name);
            assert!(!is_report_retry(&first));
            let later = phase_id(name, 2);
            assert_eq!(phase_of(&later), name);
            assert!(!is_report_retry(&later));
            for retry in [format!("{first}.f"), format!("{later}f")] {
                assert_eq!(phase_of(&retry), name, "{retry}");
                assert!(is_report_retry(&retry), "{retry}");
            }
        }
    }

    #[test]
    fn a_uuid_is_version_4_in_the_usual_layout() {
        let uuid = new_uuid().unwrap();
        assert_eq!(uuid.len(), 36);
        assert_eq!(uuid.as_bytes()[14], b'4');
        assert!(matches!(uuid.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
        assert_ne!(uuid, new_uuid().unwrap());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_temp_folder_too_long_for_the_sandboxs_sockets_is_refused_and_an_ordinary_homes_is_not() {
        let of = |home: &str| {
            crate::daemon::DaemonPaths::for_home(Path::new(home))
                .runs_dir
                .join("run-1798143957048-1587")
                .join(RUN_TEMP_DIR)
        };
        assert_eq!(check_run_temp(&of("/home/twelve-chars")), Ok(()));
        let message = check_run_temp(&of("/home/someone-with-a-much-longer-name")).unwrap_err();
        assert!(message.contains("COLLIDE_DAEMON_ROOT"), "{message}");
    }

    #[test]
    fn run_ids_order_by_the_time_and_then_the_count_not_by_their_text() {
        let mut ids = [
            "run-1700000000001-9",
            "run-1700000000000-10",
            "run-1700000000001-10",
        ];
        ids.sort_by_key(|run| run_order(run));
        assert_eq!(
            ids,
            [
                "run-1700000000000-10",
                "run-1700000000001-9",
                "run-1700000000001-10"
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_program_is_found_in_the_first_folder_that_holds_an_executable_of_that_name() {
        assert_eq!(
            find_on_path("sh", Some("/nonexistent:/bin:/usr/bin")),
            Some(PathBuf::from("/bin/sh"))
        );
        assert_eq!(find_on_path("sh", Some("/nonexistent")), None);
        assert_eq!(find_on_path("sh", None), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_program_is_found_by_its_name_with_no_exe() {
        assert_eq!(
            find_on_path("cmd", Some(r"C:\nonexistent;C:\Windows\System32")),
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe"))
        );
        assert_eq!(find_on_path("cmd", Some(r"C:\nonexistent")), None);
    }

    #[test]
    fn a_launch_takes_each_phases_preference_as_an_alias_or_a_models_name() {
        let dir = std::env::temp_dir().join(format!("collide-phase-models-{}", std::process::id()));
        let runs_dir = dir.join("runs");
        std::fs::create_dir_all(&runs_dir).unwrap();
        let strong = ModelRef {
            name: "opus".to_string(),
            id: None,
        };
        let mapping = BTreeMap::from([("strong".to_string(), strong.clone())]);
        let read = || preferred_models(&runs_dir, &mapping);
        assert_eq!(read(), Ok((BTreeMap::new(), Vec::new())));
        std::fs::write(
            dir.join("phase_models.json"),
            r#"{"build":"strong","review":"claude-x-1","plan":"-bad"}"#,
        )
        .unwrap();
        let (models, refused) = read().unwrap();
        assert_eq!(models["build"], strong);
        assert_eq!(models["review"].name, "claude-x-1");
        assert_eq!((models.len(), refused), (2, vec!["-bad".to_string()]));
        std::fs::write(dir.join("phase_models.json"), "{corrupt").unwrap();
        assert!(read().is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn budget_wait_phase_deserializes_legacy_records_without_note() {
        let parsed: BudgetWait =
            serde_json::from_str(r#"{"kind":"phase","name":"fix","round":2}"#).unwrap();
        assert_eq!(
            parsed,
            BudgetWait::Phase {
                name: "fix".to_string(),
                round: 2,
                note: None,
            }
        );
    }

    #[test]
    fn effective_budget_left_picks_the_tighter_of_run_and_role_budgets() {
        assert_eq!(effective_budget_left(None, None), None);
        assert_eq!(effective_budget_left(Some(2.5), None), Some(2.5));
        assert_eq!(effective_budget_left(None, Some(0.5)), Some(0.5));
        assert_eq!(effective_budget_left(Some(2.5), Some(0.5)), Some(0.5));
        assert_eq!(effective_budget_left(Some(0.3), Some(0.5)), Some(0.3));
    }
}
