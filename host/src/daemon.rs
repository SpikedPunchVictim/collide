//! `collide-daemon`'s own parts (0.2; Stage 3a): the entry point, the socket and its security, and the adoption of
//! shims that outlived the last daemon. Starting the daemon is [`crate::launch`], its environment is
//! [`crate::base_env`], its storage is [`crate::store`], its clocks are [`crate::clock`] and its telemetry receiver
//! is [`crate::otlp`]. The binary (`host/src/bin/collide-daemon.rs`) calls [`run`], or [`crate::launch::ensure_daemon`]
//! for its `start` argument.
//!
//! ## What the daemon does at start, in this order
//!
//! 1. Raises its soft open-file limit ([`MIN_OPEN_FILES`], [`raise_open_file_limit`]): launchd's default of 256 broke
//!    herdr at about 40 panes, and the daemon tails three files per child.
//! 2. Records its login session ([`crate::login`]), and restarts in a new one. Ending at logout is recorded as host
//!    shutdown, not as a crash: the daemon's end writes a marker beside the runs, and the next start reads it
//!    ([`Daemon::previous_end`]) with the session it finds.
//! 3. Opens the store. A store that cannot be read is moved aside and reported ([`StoreError::Quarantined`]), a fresh
//!    one is made, and the daemon keeps running with the report in `daemon.status`. It **adopts existing shims**
//!    ([`adopt_shims`], [`Phases::adopt`]) here, before it binds the socket, so no client sees a run as gone while its
//!    shim is alive: the phases are settled from the event log, the shims' records and their processes, and a live
//!    shim gets a watcher that reconnects to it.
//! 4. Checks the socket's path and directory ([`crate::auth::prepare_daemon_socket`]), makes or reads the CLI's token
//!    file, and binds ([`bind_socket`]). A socket another daemon answers on is not taken.
//! 5. Starts the capture of the base environment on a thread of its own, so the socket answers at once and a login
//!    shell that takes seconds does not delay the start ([`crate::base_env`]).
//!
//! Then it serves ([`Daemon`]): one thread accepts, and one thread serves each connection, so a slow or hostile
//! client holds up only its own thread. The runtime is `std` threads and not tokio: the plan's tokio was for reaping
//! shims, and [`crate::phases`] does that with one blocked thread per shim the daemon started, which a handful of
//! phases does not strain.
//!
//! ## The socket
//!
//! At a short fixed path, because an `AF_UNIX` path is limited to [`MAX_SOCKET_PATH_BYTES`] bytes on macOS (measured
//! S3), and a longer path fails fast with a message naming the path and the limit ([`SocketError::PathTooLong`]).
//!
//! - Its directory is mode `0700` and the daemon checks the owner and mode at start, refusing to bind in a directory
//!   that is not the user's or is open to others ([`crate::auth::check_socket_dir`]).
//! - A connecting peer's uid must equal the daemon's (`getpeereid`), so a second local user never reaches the token
//!   check ([`SocketError::ForeignUid`], [`crate::auth::admit`]).
//! - The CLI's token is in a file of mode `0600` in that directory, made at the daemon's first start
//!   ([`TOKEN_FILE_MODE`], [`crate::auth::create_token_file`]). It is never put in an environment variable.
//! - A shim's socket follows the same rules with no token, because only the daemon talks to it
//!   ([`crate::auth::prepare_shim_socket`]).
//!
//! The rules themselves, and the actor, are [`crate::auth`]'s: pure code over traits. This module binds, accepts and
//! serves, and calls them.
//!
//! ## The wire
//!
//! The owner's JSON-RPC of `core` ([`collide_core::owner`]): one JSON message per line, at most
//! [`collide_core::owner::MAX_MESSAGE_BYTES`]. The first request of a connection is `initialize`: the uid is checked
//! first, then the token, then the protocol version, and a connection that fails any of them is answered once and
//! closed, so an unauthenticated peer learns no version. A connection that says nothing for [`HANDSHAKE_WAIT`] is
//! closed. Only `daemon.status`, `daemon.recapture_environment`, `daemon.agent_versions` (the `claude` version in use and
//! the published one, [`crate::claude_versions`]), `run.stop`, `run.start_file` (a task file run with
//! the built-in builder role, [`crate::file_run`]), `run.start` and `run.diff` (a prompt run of `collide/quick` up to
//! its review, [`crate::file_run::quick_run`]), `queue.list` and `queue.answer` (the stored Queue,
//! [`crate::queue`]; accept on a review merges the run's branch into the checkout, [`crate::file_run`]), `board.open`
//! and `board.list` (a git checkout as a board, [`crate::boards`]), and `task.get`, `task.apply` and `task.preview` for
//! any source of a board ([`crate::sources`]; the scratch source is [`crate::scratch`]), `run.list` and `run.get`
//! (from the store's index of runs, [`crate::run_store`]) and `daemon.subscribe` are served here; the other methods
//! are other items' and answer `method not found`.
//!
//! ## The event stream
//!
//! `daemon.subscribe` ([`crate::event_hub`]) makes the connection a subscriber: the answer is written first, then a
//! thread of the connection writes the events after `since` and the live ones, and each `queue.changed`. Each
//! subscriber has a bounded queue ([`DaemonOptions::subscriber_queue`]), so a publisher never waits for a client. A
//! client that does not read until its queue is full is logged and its connection is closed for writing: it reads
//! what was sent, sees the end of the stream, and subscribes again from the last `seq` it has. All writes to a
//! connection go through one lock ([`Conn`]), so a notice is never inside an answer's line.
//!
//! ## Who is asking
//!
//! A peer's pid is read with `LOCAL_PEERPID`, and the daemon walks that process's parents looking for the markers:
//! `COLLIDE_RUN` makes a run's agent, the app's process makes the app, and anything else is the CLI from a terminal
//! ([`crate::auth::Caller`]). The result is the `actor` recorded on every event, and only the app does the person-only
//! operations ([`crate::auth::judge`]). This is a guardrail (0.1), not a boundary. The daemon knows which executable is
//! the app from the file the app writes in the run folder before each connection
//! ([`crate::auth::write_app_executable`]),
//! which it reads at each check, so a daemon that the CLI started first still takes the app as the app.
//!
//! ## Stopping a run, and stopping the daemon
//!
//! `run.stop` is [`Phases::stop_run`] ([`crate::stop`]): it answers when the stop is done, with the run's state, the
//! number of processes signalled and the survivors. A run's agent may stop its own run and no other. When the daemon
//! itself stops it first ends the environment captures in flight ([`crate::base_env::CaptureSessions`]), so no login
//! shell outlives it, and the `claude --version` read in flight ([`crate::bounded_run::GroupSessions`], through
//! [`crate::claude_versions::ClaudeVersions::end_reads`]), so no `claude` outlives it either. Then it ends its watchers
//! and then boots out the launchd job its start recorded ([`crate::launch::boot_out_recorded_job`], through
//! [`DaemonOptions::launchctl`]); that is the last thing it does, because booting the job out ends the process. The
//! shims go on.
//!
//! ## The log
//!
//! The daemon writes its log through a [`Write`] it is given, one line each, and a write that fails (a full disk is
//! the case that is tested, with a writer that fails with `ENOSPC` on demand) is counted and dropped:
//! [`Daemon::log_failures`]. Logging never panics and never stops the daemon (0.2, Durability).
//!
//! ## Where the files are
//!
//! [`DaemonPaths`]. Every path is derived from one root that the environment can set ([`ROOT_ENV`]), which is how a
//! test runs a daemon in a folder of its own and never touches the user's. Without it, the defaults are
//! [`DaemonPaths::for_home`].
//!
//! | tag | function | what it does |
//! |---|---|---|
//! | `daemon: entry` | [`run`], [`Daemon::start`] | the start sequence above, then the serve loop |
//! | `daemon: socket server` | [`bind_socket`], [`Daemon`] | the bind, the handshake and the JSON-RPC loop, over [`crate::auth`]'s checks |
//! | `daemon: event stream` | [`Hub`], `subscribe` | `daemon.subscribe`, the replay, the live events, `queue.changed` |
//! | `daemon: adopt shims` | [`adopt_shims`], [`Phases::adopt`] | scan `runs_dir`, classify each shim by `exit.json` and by pid plus start time, reattach, settle |

use crate::adapters::claude::auth_status::{LoginProbe, NotChecked};
use crate::adapters::claude::env_strip;
use crate::ask_runner::{
    AskHost, AskPlan, AskRegistry, AskSink, LiveAsk, PHASE_NAME as ASK_PHASE, PendingAsk,
    asks_dir_beside,
};
use crate::ask_test;
use crate::ask_usage;
use crate::auth::{
    self, Admitted, Caller, CallerSession, Desks, ProcessTree, Session, StdFs, SystemProcessTree,
    UnixPeer,
    Verdict,
};
use crate::base_env::{BaseEnvironment, CaptureOptions, CaptureSessions, EnvSource};
use crate::board_lines::LineError;
use crate::boards::{self, NotACheckout};
use crate::builtin_packs::BuiltinPacks;
use crate::checkout::root_busy;
use crate::claude_versions::{ClaudeVersions, PublishedChoice, REFRESH_EVERY, VersionsOptions};
use crate::clock::{Clock, ClockPair, Clocks, Reading, SystemClocks, civil_date, local_utc_offset};
use crate::config_get::{
    BoardRef, ConfigService, GetError, LoadContextFactory, SetError, system_load_context,
};
use crate::corpus_service::{Corpora, CorporaConfig, source_check_id, status_check_id};
use crate::desk::{DeskHost, DeskView};
use crate::disk::{FloorSource, FreeSpace, SystemFreeSpace};
use crate::ecosystems;
use crate::event_hub::{Hub, Subscription};
use crate::file_run::find_on_path;
use crate::file_run::quick_run::{BoardTaskOps, RunDiffError};
use crate::file_run::{AnswerError, FileRunConfig, FileRuns};
use crate::first_run::{
    CHECK_TIMEOUT, ClaudeProbes, GhNotChecked, GhProbe, claude_checks, gh_check,
};
use crate::follow_ups::{RunTask, missing_text, shape_create};
use crate::github_origin::{github_to_read, origin_of};
use crate::launch::{Launchctl, boot_out_recorded_job};
use crate::listeners::ListenerCheck;
use crate::login::{self, LoginSessions, SystemLoginSession};
use crate::metrics::Metrics;
use crate::os::net::{UnixListener, UnixStream, wait_for_connection};
use crate::os::process;
use crate::pack_location::Inputs;
use crate::pack_update::PackError;
use crate::phases::{
    BIND_WAIT, ExitJson, FeedRebuilder, HostFactsOf, PhaseEndHook, PhaseKey, PhaseOptions,
    PhasePauseHook, Phases, PhasesConfig, StopRunError, process_is_running, read_exit_json,
    read_identity,
};
use crate::adapters::claude::optimize::{resolve_optimize_budget, resolve_optimize_timeout};
use crate::optimize_runner::{
    OptimizeHost, OptimizePlan, OptimizeRegistry, build_step_facts, optimizes_dir_beside,
    spawn_optimize,
};
use crate::promote_ruling::{PromoteError, PromoteRequest, promote_to_instructions};
use crate::queue::Queue;
use crate::record::{check_ref, record_touched};
use crate::run_diff::DiffError;
use crate::run_store::{RunFilter, RunRow};
use crate::run_summary::summarize;
use crate::run_token;
use crate::sampler::{Sampler, TICK};
use crate::scratch;
use crate::scratch_store::{Removal, StoredBoard};
use crate::secret_store::{MemorySecretStore, SecretStore};
use crate::set_aside;
use crate::settings_files::user_config_dir;
use crate::shim::{ChildIdentity, DaemonStart, files as shim_files};
use crate::snapshots::{
    SnapshotError, delete_snapshot, list_snapshots, read_snapshot, save_snapshot,
};
use crate::sources::{
    PLANNING_SOURCE, Source, SourceError, Sources, SourcesConfig, changed_event, plan,
};
use crate::stay_awake::{self, BatteryProbe, StayAwake, StayAwakeState, WakeBackend};
use crate::stop::{Cleanup, Processes, SystemProcesses};
use crate::store::{Store, StoreError};
use crate::supervisor::SupervisorPolicy;
use crate::task_changes;
use crate::terminals::{Opened, TerminalError, Terminals};
use crate::toolchain_cache::{self, CloneTree, NoClone};
use crate::views::{
    BeforeParse, Loaded, Lookup, SaveError, ViewCache, builtin_candidates, check_view_name,
    find_view, pack_candidates, personal_candidates, personal_dir, repo_candidates, repo_dir,
    save_view,
};
use crate::workspace::Git;
use crate::write_guard::{
    self, Applied, Fate, LineCommit, LivePhases, QueuedWrite, WriteGuard, WriteGuardConfig,
};
use collide_core::adapter::StampedEvent;
use collide_core::agent_layers::{AgentView, external_ask_agent_text};
use collide_core::ask::{
    AskCancelParams, AskMethod, AskNotice, AskStartDaemonParams, AskStartResult,
    AskTestDaemonParams, AskTestResult, AskUsageParams, AskUsageResult, NOT_CONFINED_REFUSAL,
};
use collide_core::change::{Actor, ActorKind};
use collide_core::corpus::{ListFilter, Page};
use collide_core::events::Event;
use collide_core::item::Category;
use collide_core::owner::workspace::{
    DiskCache, DiskRun, WorkspaceClearParams, WorkspaceClearResult, WorkspaceDiskParams,
    WorkspaceDiskResult,
};
use collide_core::owner::{
    Ack, AnswerKind, BoardBranchWire, BoardChanged, BoardChecksParams, BoardChecksResult,
    BoardEcosystemsParams, BoardEcosystemsResult, BoardEventPosterWire, BoardEventWire,
    BoardInitParams, BoardImportSessionsParams, BoardImportsParams, BoardListResult, BoardLocateParams, BoardLocateResult, BoardOpenParams,
    BoardOpenResult, BoardPickParams, BoardPromoteRulingParams, BoardPromoteRulingResult,
    BoardRemoveImportsParams, BoardRemoveParams, BoardSetEcosystemsParams, BoardStackPresetsParams, BoardStackPresetsResult,
    BoardSummary, BoardTrustParams, BoardTrustReviewParams, ChangeWords, ChangesPlace,
    CommitChanges, ConfigGetParams, ConfigHostsParams, ConfigHostsResult, ConfigPackAddParams,
    ConfigPackEnableParams,
    ConfigPackLinkParams, ConfigPackListParams, ConfigPackListResult, ConfigPackUpdateParams,
    ConfigResetParams, ConfigResetResult, ConfigSetParams, ConfigWriteLayer,
    DaemonHostSampleParams, DaemonHostSampleResult, DaemonLogParams, DaemonRecaptureEnvironmentResult,
    DaemonStatusResult, DaemonSubscribeParams, DaemonSubscribeResult, DeskFocusParams,
    DeskOpenParams, DeskOpenResult, DeskScreenParams, DeskScreenResult, DeskSyncParams,
    DeskSyncResult, EcosystemCache, EnvCapture, EventListParams, EventListResult, EventPostParams,
    ExternalEffectWire, FirstRunCheck, GrantAuthorizeParams, GrantAuthorizeResult,
    GrantCheckRecordWire, GrantLaunchParams, GrantRecordsResult, GroupItemStateWire,
    GroupListParams, GroupListResult, GroupStartParams, GroupSummaryWire, HeldHostRecord,
    MAX_MESSAGE_BYTES, Method, MissingReason, Notice, OWNER_PROTOCOL, OwnerInitializeResult,
    PhaseModelPrefsResult, PhaseModelSetParams, PlanOpenParams, QueueAnswer, QueueAnswerParams,
    QueueAnswerResult, QueueChanged, QueueItem, QueueKind, QueueListParams, QueueListResult,
    RecordedEgressWire, Request, Response, Routed, RpcError, RunAskAcceptParams,
    RunAskAcceptResult, RunCallsParams, RunDetachParams, RunDiffParams, RunEndTakeOverParams, RunGetParams, RunGetResult,
    RunGuardParams, RunIntervenParams, RunListParams, RunListResult, RunOptimizeCancelParams,
    RunOptimizeParams, RunOptimizeResult, RunOutputNotice,
    RunOutputParams, RunPauseParams, RunPreviewParams, RunRecordParams, RunRecordResult,
    RunResourceSampleWire, RunResumeParams, RunRevokeHostParams, RunRevokeHostResult,
    RunRewindParams, RunQuestion, RunQuestionKind, RunScope, RunSeenChanged, RunSeenGetParams, RunSeenResult, RunSeenSetParams,
    RunStartFileParams, RunStartParams, RunStartResult, RunStopParams, RunStopResult, RunSummary,
    RunTakeOverParams, RunTakeOverResult, RunTerminalInputParams, RunTerminalResizeParams,
    SessionQueueAddParams, SessionQueueDoneParams, SessionQueueEntryResult,
    SessionQueueListParams, SessionQueueListResult, SessionQueueNextParams, SessionQueueNextResult,
    StoreHealth, Survivor, TASK_BODIES_MAX, TaskApplyParams, TaskApplyResult, TaskBodiesParams,
    TaskBodiesResult, TaskBody, TaskChangesParams, TaskChangesResult, TaskCreateParams,
    TaskDeleteSnapshotParams, TaskDiffParams, TaskDiffResult, TaskGetParams, TaskGetResult,
    TaskListParams, TaskPreviewParams, TaskRecordParams, TaskRecordResult, TaskReidParams,
    TaskReidResult, TaskSaveSnapshotParams, TaskSaveSnapshotResult, TaskSaveViewParams,
    TaskSaveViewResult, TaskSectionsParams, TaskSnapshotParams, TaskSnapshotResult,
    TaskSnapshotsParams, TaskSnapshotsResult, TaskUnrecordedParams, TaskUnrecordedResult,
    TaskViewsParams, TaskViewsResult, UpNextAddParams, UpNextAdvanceParams, UpNextEntryResult,
    UpNextListParams, UpNextListResult, UpNextMoveParams, UpNextRemoveParams, UpNextResumeParams,
    UpNextSetOptionsParams, UpNextSkipParams, UsageLimit, UsageQueryParams, UsageQueryResult, ViewEntry,
    ViewRef, ViewReport, ViewTarget, WorkflowCheckRequestParams, WorkflowCheckRequestResult,
    WorkflowListTemplatesResult, WorkflowSaveTemplateParams, WorkflowStepWire,
    WorkflowTemplateWire, WriteQueued, code, encode_line, parse_request, route, source_check_title,
    status_check_detail, status_check_title,
};
use collide_core::provider::{ApplyActor, ApplyActorKind, ApplyParams, ApplyResult, GetParams};
use collide_core::questions::{
    QuestionsDefault, QuestionsKeep, QuestionsSourceCaps, effective_questions_keep,
};
use collide_core::resolve::check_model_name;
use collide_core::resolve::is_safe_token;
use collide_core::section::{ProposalFeatures, section_uses};
use collide_core::settings::AgentKind;
use collide_core::shim::ExitRecord;
use collide_core::state::PhaseState;
use collide_core::view_eval::view_report;
use collide_core::workflow::Workflow;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The longest an `AF_UNIX` socket path may be on macOS, in bytes, without the terminating NUL (measured S3).
#[cfg(unix)]
pub const MAX_SOCKET_PATH_BYTES: usize = 103;
/// The most bytes a socket path may have on Windows.
#[cfg(windows)]
pub const MAX_SOCKET_PATH_BYTES: usize = 107;

/// The open-file soft limit the daemon raises itself to. The plan names launchd's 256 as too low and gives no target;
/// this is room for the three files of each of about a hundred children.
pub const MIN_OPEN_FILES: u64 = 4096;

/// The mode of the CLI's token file (0.2).
pub const TOKEN_FILE_MODE: u32 = 0o600;

/// The mode of the socket's directory (0.2).
pub const SOCKET_DIR_MODE: u32 = 0o700;

/// The environment variable that moves every path of the daemon below one folder ([`DaemonPaths::from_env`]).
pub const ROOT_ENV: &str = "COLLIDE_DAEMON_ROOT";

/// How long a connection may take to send a whole `initialize` before it is closed. The plan sets none; a client that
/// has connected has the line ready, so this is for a peer that connects and says nothing.
pub const HANDSHAKE_WAIT: Duration = Duration::from_secs(10);

/// How many connections the daemon serves at once. Each has a thread and a descriptor, and the plan sets no number;
/// the app, the CLI and a run's agents are a handful.
pub const MAX_CONNECTIONS: usize = 256;

/// How often a blocked read and the accept loop look at whether the daemon is stopping.
const STOP_CHECK: Duration = Duration::from_millis(100);

/// How long a write to one client may block. A client that does not read is closed and not waited for.
const WRITE_WAIT: Duration = Duration::from_secs(5);

/// How long the daemon reads and drops what a client sent after a line that was too long, so that the answer is
/// delivered before the connection closes.
const DRAIN_WAIT: Duration = Duration::from_millis(500);

/// Set by the signal handler of [`run`]; the accept loop and every connection look at it.
static SIGNALED: AtomicBool = AtomicBool::new(false);

/// Where the daemon's files are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonPaths {
    /// The directory the socket and the token file are in, mode `0700`.
    pub socket_dir: PathBuf,
    pub socket: PathBuf,
    /// The CLI's token, mode `0600`.
    pub token_file: PathBuf,
    /// The lock file that serializes starts ([`crate::launch`]).
    pub lock_file: PathBuf,
    /// The directory that holds one run directory for each run, which the shims write into.
    pub runs_dir: PathBuf,
    /// The store's directory ([`Store::open`]).
    pub store_dir: PathBuf,
    /// The daemon's own log, which a start redirects the daemon's output to and the app shows when starts fail.
    pub log_file: PathBuf,
}

impl DaemonPaths {
    /// Every path below `root`: the socket, the token and the lock file in `root/run`, and the runs, the store and the
    /// log in `root/data`. `root/run/d.sock` has to fit in [`MAX_SOCKET_PATH_BYTES`].
    pub fn under(root: &Path) -> DaemonPaths {
        let run = root.join("run");
        let data = root.join("data");
        DaemonPaths {
            socket: run.join("d.sock"),
            token_file: run.join("token"),
            lock_file: run.join("lock"),
            socket_dir: run,
            runs_dir: data.join("runs"),
            store_dir: data.join("store"),
            log_file: data.join("daemon.log"),
        }
    }

    /// The user's own locations, which a real daemon uses: everything in `~/Library/Application Support/Collide`
    /// (`%USERPROFILE%\AppData\Local\Collide` on Windows, `~/.local/share/collide` on Linux, where the sandbox also needs
    /// a short path: [`crate::file_run::MAX_RUN_TEMP_BYTES`]), so that Collide makes no folder of its own in the home directory. The socket, the token and the lock file are in
    /// its `run` folder (short enough for [`MAX_SOCKET_PATH_BYTES`] for an ordinary home); the runs, the store and the
    /// log are beside it.
    pub fn for_home(home: &Path) -> DaemonPaths {
        let data = if cfg!(windows) {
            home.join("AppData").join("Local").join("Collide")
        } else if cfg!(target_os = "linux") {
            home.join(".local").join("share").join("collide")
        } else {
            home.join("Library")
                .join("Application Support")
                .join("Collide")
        };
        let run = data.join("run");
        DaemonPaths {
            socket: run.join("d.sock"),
            token_file: run.join("token"),
            lock_file: run.join("lock"),
            socket_dir: run,
            runs_dir: data.join("runs"),
            store_dir: data.join("store"),
            log_file: data.join("daemon.log"),
        }
    }

    /// The file the app writes its own executable path to, in the run folder ([`crate::auth::write_app_executable`]).
    pub fn app_executable_file(&self) -> PathBuf {
        self.socket_dir.join("app-executable")
    }

    /// The paths named by [`ROOT_ENV`] when it is set, and the user's own otherwise. `home` is `$HOME`.
    pub fn from_env(root: Option<&str>, home: Option<&str>) -> Result<DaemonPaths, String> {
        match (root, home) {
            (Some(root), _) if !root.is_empty() => Ok(DaemonPaths::under(Path::new(root))),
            (_, Some(home)) if !home.is_empty() => Ok(DaemonPaths::for_home(Path::new(home))),
            _ => Err(format!(
                "neither {ROOT_ENV} nor HOME is set, so there is no place for the daemon's files"
            )),
        }
    }
}

/// Refuses a `HOME` that names no folder (ts-0164-pa). A root below a deleted home would otherwise make the home again
/// as it makes its own folders, and the daemon would run in a home nobody asked for. An unset or empty `HOME` passes:
/// it names nothing, and [`DaemonPaths::from_env`] says when a root is needed and none is given. The check runs before
/// anything is made, in the daemon, in the start that runs it, and in the app.
pub fn check_home(home: Option<&str>) -> Result<(), String> {
    match home {
        Some(home) if !home.is_empty() && !Path::new(home).is_dir() => Err(format!(
            "HOME names no folder: {home}. Collide does not make it, so nothing was started. \
             Make the folder, or set HOME to one that exists"
        )),
        _ => Ok(()),
    }
}

/// Why the daemon could not start or serve. Each message names the path or the limit.
#[derive(Debug)]
pub enum SocketError {
    /// The socket path is over [`MAX_SOCKET_PATH_BYTES`].
    PathTooLong {
        path: PathBuf,
        len: usize,
    },
    /// The directory is not the daemon's, or its mode lets others in (or is not `0700` at all).
    UnsafeDir {
        dir: PathBuf,
        mode: u32,
        owner_uid: u32,
        daemon_uid: u32,
    },
    /// Where the socket's directory should be there is a file, or a link.
    NotADirectory {
        path: PathBuf,
    },
    /// The token file's mode is not [`TOKEN_FILE_MODE`], so it is not read.
    UnsafeTokenFile {
        path: PathBuf,
        mode: u32,
    },
    /// A peer's uid is not the daemon's.
    ForeignUid {
        uid: u32,
        daemon_uid: u32,
    },
    /// A peer closed before its pid could be read (`ENOTCONN`). Nothing asked to come in and nothing was refused: a
    /// probe that connects and leaves ends here, and [`log_refusal`] does not log it.
    PeerClosed,
    /// A daemon already answers on the socket, so this one did not take it.
    AlreadyRunning {
        socket: PathBuf,
    },
    /// The store could not be opened, and it was not one that is moved aside (a store from a newer build, a disk
    /// error). The daemon does not run without its store.
    Store(StoreError),
    Io {
        context: String,
        source: io::Error,
    },
}

impl fmt::Display for SocketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SocketError::PathTooLong { path, len } => write!(
                f,
                "the socket path {} is {len} bytes, over the {MAX_SOCKET_PATH_BYTES}-byte limit of a socket path",
                path.display()
            ),
            SocketError::UnsafeDir {
                dir,
                mode,
                owner_uid,
                daemon_uid,
            } => write!(
                f,
                "the socket directory {} is mode {mode:04o} and owned by uid {owner_uid}, and must be mode {SOCKET_DIR_MODE:04o} and owned by uid {daemon_uid}, the daemon's user",
                dir.display()
            ),
            SocketError::NotADirectory { path } => write!(
                f,
                "the socket directory {} is not a directory (a file or a link is there)",
                path.display()
            ),
            SocketError::UnsafeTokenFile { path, mode } => write!(
                f,
                "the token file {} is mode {mode:04o}, and must be a file of mode {TOKEN_FILE_MODE:04o}, so it was not read",
                path.display()
            ),
            SocketError::ForeignUid { uid, daemon_uid } => write!(
                f,
                "a connection from uid {uid} is refused: the daemon's user is uid {daemon_uid}"
            ),
            SocketError::PeerClosed => {
                write!(f, "the connecting peer closed before its pid was read")
            }
            SocketError::AlreadyRunning { socket } => write!(
                f,
                "a daemon already answers on {}, so this one did not start",
                socket.display()
            ),
            SocketError::Store(error) => write!(f, "the store could not be opened: {error}"),
            SocketError::Io { context, source } => write!(f, "{context}: {source}"),
        }
    }
}

impl std::error::Error for SocketError {}

/// An existing shim, as the daemon finds it at start: which phase, where its directory is, which process, and either
/// the exit record it left or the fact that it is still alive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptedShim {
    pub key: PhaseKey,
    /// The phase's directory, `<runs_dir>/<run>/<phase>`.
    pub dir: PathBuf,
    /// The shim's pid and start time from `shim.json`, when it left one.
    pub identity: Option<ChildIdentity>,
    pub state: AdoptedState,
}

/// What adoption found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdoptedState {
    /// The pid is alive and its start time matches the one recorded, so it is the same shim.
    Alive,
    /// The shim ended and left `exit.json`. The daemon takes the totals from it.
    Exited(ExitRecord),
    /// `exit.json` is there and is not a record (cut, empty, or another protocol). The daemon moves it aside and the
    /// phase is `lost`.
    Damaged { reason: String },
    /// The shim is gone and left no `exit.json`: its phase is `lost` (0.2). When the child is still running, the
    /// daemon stops it as it marks the phase `lost`.
    Lost,
}

// ---- the open-file limit ----------------------------------------------------------------------------------------

/// What [`raise_open_file_limit`] found and did: the soft limit before and after, and the hard limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenFileLimit {
    pub soft_before: u64,
    pub soft_after: u64,
    pub hard: u64,
}

/// The soft limit to set: `want`, held to the hard limit, and only when it is above the soft one (the limit is never
/// lowered). `None` when nothing needs to change.
pub fn open_file_target(soft: u64, hard: u64, want: u64) -> Option<u64> {
    let target = want.min(hard);
    (target > soft).then_some(target)
}

/// Windows has no such limit to raise: a process opens as many handles as memory holds.
#[cfg(windows)]
pub fn raise_open_file_limit(want: u64) -> io::Result<OpenFileLimit> {
    Ok(OpenFileLimit {
        soft_before: want,
        soft_after: want,
        hard: want,
    })
}

/// Raises the soft open-file limit to `want`, as far as the hard limit allows (`getrlimit`, `setrlimit`).
#[cfg(unix)]
pub fn raise_open_file_limit(want: u64) -> io::Result<OpenFileLimit> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `getrlimit` writes one `rlimit` through the pointer, which is to a value that lives for the call.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // `rlim_t` is `u64` on macOS and differs elsewhere, so the cast stays.
    #[allow(clippy::unnecessary_cast)]
    let (soft, hard) = (limit.rlim_cur as u64, limit.rlim_max as u64);
    let Some(target) = open_file_target(soft, hard, want) else {
        return Ok(OpenFileLimit {
            soft_before: soft,
            soft_after: soft,
            hard,
        });
    };
    limit.rlim_cur = target as libc::rlim_t;
    // SAFETY: `setrlimit` reads one `rlimit` through the pointer, which is to a value that lives for the call.
    if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(OpenFileLimit {
        soft_before: soft,
        soft_after: target,
        hard,
    })
}

// ---- the log ----------------------------------------------------------------------------------------------------

/// The daemon's log: lines through a writer that may fail. A failure is counted and dropped, and nothing here panics.
struct DaemonLog {
    sink: Mutex<Box<dyn Write + Send>>,
    failures: AtomicU64,
    clocks: Arc<dyn Clocks + Send + Sync>,
}

impl DaemonLog {
    fn line(&self, text: &str) {
        let ms = self.clocks.read(Clock::Wall).nanos / 1_000_000;
        let line = format!("{ms} {text}\n");
        // A poisoned lock only means a writer panicked once; the log is still the log.
        let mut sink = self.sink.lock().unwrap_or_else(|e| e.into_inner());
        if sink
            .write_all(line.as_bytes())
            .and_then(|()| sink.flush())
            .is_err()
        {
            self.failures.fetch_add(1, Ordering::SeqCst);
        }
    }
}

// ---- the daemon -------------------------------------------------------------------------------------------------

/// Everything the daemon is started with. [`DaemonOptions::new`] gives the real defaults; a test replaces the log, the
/// clocks, the capture's timeout and the shell.
pub struct DaemonOptions {
    pub paths: DaemonPaths,
    /// The login shell the base environment is captured from (`$SHELL`).
    pub shell: String,
    pub capture: CaptureOptions,
    /// The app's executable, so a peer below it is the app ([`crate::auth::SystemProcessTree`]). `None`, the default,
    /// is
    /// the app that writes its own path to the run folder ([`system_process_tree`]).
    pub app_executable: Option<PathBuf>,
    /// Who is asking is read from this tree of processes. `None` is the system's own ([`SystemProcessTree`] over
    /// `app_executable`). A test that runs the daemon in its own process gives a tree that stops at the test, because
    /// the test process is the peer's parent, and a test run inside a run of Collide has the run's `COLLIDE_RUN` in
    /// the environment it was started with, which no test can change (ts-0074-cu).
    pub process_tree: Option<Arc<dyn ProcessTree + Send + Sync>>,
    /// The Desks this daemon starts or finds running. The system's own tree reads it; a test gives it to its tree too.
    pub desks: Arc<Desks>,
    pub clocks: Arc<dyn Clocks + Send + Sync>,
    /// The zone, in seconds east of UTC, that dates the `at` of an actor ([`ApplyActor`]). `None`, the default, is the
    /// machine's own zone. A test gives one so its date does not depend on where it runs.
    pub utc_offset_secs: Option<i64>,
    /// Where the log goes.
    pub log: Box<dyn Write + Send>,
    pub handshake_wait: Duration,
    /// The open-file limit asked for at start.
    pub min_open_files: u64,
    /// The `collide` binary that runs `collide shim <run-dir>`. Without it the daemon starts no phase (it still adopts).
    pub shim_exe: Option<PathBuf>,
    /// What a shim needs to start the daemon again, written into each phase's `spec.json`. `None` makes shims that
    /// never start one: the tests that run a shim without the full product.
    pub daemon_start: Option<DaemonStart>,
    /// The waits of the phases ([`PhaseOptions::default`]).
    pub phases: PhaseOptions,
    /// Called when a phase reaches a final state ([`PhaseEndHook`]).
    pub on_phase_end: Option<PhaseEndHook>,
    /// The process table a stop reads and signals ([`SystemProcesses`]); a test passes one that cannot signal a process
    /// it did not start.
    pub processes: Arc<dyn Processes + Send + Sync>,
    /// The workspace implementation's `cleanup` hook, run by a stop (Stage 7 makes it; `None` until then).
    pub cleanup: Option<Arc<dyn Cleanup + Send + Sync>>,
    /// The `launchctl` that boots out the daemon's recorded job when the daemon stops. `None`, which a daemon under an
    /// overridden root gets ([`crate::launch::launchctl_from_env`]), calls no `launchctl`.
    pub launchctl: Option<Arc<dyn Launchctl>>,
    /// The home directory `models.yaml` is read from, for a file-task run (`$HOME` unless a test gives its own).
    pub home: Option<String>,
    /// The folder the worktrees of file-task runs are made in. `None` is `workspaces` beside the runs.
    pub workspaces_dir: Option<PathBuf>,
    /// Where free space is read from. The floor under which nothing starts is the `disk.floor_gib` setting of the
    /// run's board, 5 GiB when none sets it (0.2, Durability).
    pub free_space: Arc<dyn FreeSpace + Send + Sync>,
    /// Added to the environment of every git command a file-task run's workspace runs. A test passes
    /// `GIT_CONFIG_GLOBAL=/dev/null` here.
    pub git_env: Vec<(String, String)>,
    /// Where the daemon reads its login session ([`SystemLoginSession`]); a test passes one it can log out of.
    pub login: Arc<dyn LoginSessions>,
    /// How a usage limit's timer waits between two looks at the wall clock (`thread::sleep`). A test passes one that
    /// moves its fake clocks, as a machine that sleeps does.
    pub sleep: Arc<dyn Fn(Duration) + Send + Sync>,
    /// How often a limit's timer looks at the wall clock.
    pub limit_poll: Duration,
    /// The least a run stays paused for a limit before its reset time resumes it, on the continuous clock.
    pub limit_min_pause: Duration,
    /// How often the sampler reads the clocks ([`crate::sampler::TICK`]). A test passes a short one.
    pub sampler_tick: Duration,
    /// Where the published `claude` version comes from. `Off` (the default) never fetches: only the daemon's own binary
    /// asks for the registry, and only when no root is overridden (ts-0068-wx).
    pub claude_published: PublishedChoice,
    /// How the first-run checks ask whether `claude` is logged in (ts-0192-es). [`DaemonOptions::new`] gives
    /// [`NotChecked`], which never starts `claude` ("could not check"): only the daemon's own binary gives the real
    /// probe, and only when no root is overridden ([`probe_from_env`]).
    pub claude_login: Arc<dyn LoginProbe>,
    /// How the first-run checks ask whether `gh` is signed in (ts-0289-fe). [`DaemonOptions::new`] gives
    /// [`GhNotChecked`], which never starts `gh` ("could not check"): only the daemon's own binary gives the real
    /// probe, and only when no root is overridden ([`gh_probe_from_env`]).
    pub gh_login: Arc<dyn GhProbe>,
    /// The longest the first-run checks wait on one `claude` process ([`CHECK_TIMEOUT`]). A test passes its own.
    pub claude_check_timeout: Duration,
    /// How often the published version is fetched again ([`REFRESH_EVERY`]). A test passes a short one.
    pub claude_refresh_every: Duration,
    /// How many notices a subscriber may have waiting before the daemon ends its subscription ([`SUBSCRIBER_QUEUE`]).
    /// A test passes a small one.
    pub subscriber_queue: usize,
    /// Rebuilds the feed of an agent phase after a restart, tried before the file runs' own (Claude's): `None`, the
    /// default, leaves a phase that is not a file run's with no session. A test passes the ACP adapter's here, until
    /// Stage 6b chooses the adapter of a run.
    pub feed_rebuilder: Option<FeedRebuilder>,
    /// The role and the git hosts of each phase, for a phase that is not a file run's (a test of two roles passes
    /// one). `None`, the default, is the file runs': the built-in builder role and the run's remotes.
    pub host_facts: Option<HostFactsOf>,
    /// Makes the loader's context for `config.get` (the cache, the SDK, the built-in packs). `None`, the default,
    /// finds the bundle from the process and keeps the cache beside the runs. A test passes one over fixtures.
    pub load_context: Option<LoadContextFactory>,
    /// Where `config.set --secret` keeps a secret and the load checks look for one. [`DaemonOptions::new`] gives a
    /// store in memory, so no daemon touches the OS keychain unless it is given one: `collide-daemon` gives
    /// [`crate::secret_store::system_secret_store`] when it runs for a person (ts-0099-bw).
    pub secret_store: Arc<dyn SecretStore>,
    /// How the providers of a board's sources are supervised: the timeout of each method and the backoff between
    /// restarts. A test gives short ones.
    pub supervisor: SupervisorPolicy,
    /// How often the writer looks at the queued writes of a checkout that is still busy ([`WRITE_POLL`]). A write
    /// also goes at once when a phase ends. A test passes a short one.
    pub write_poll: Duration,
    /// How often a board's corpus looks at its checkouts and at the sources that need a new list ([`CORPUS_RECHECK`]).
    /// A test passes a short one.
    pub corpus_recheck: Duration,
    /// Called with a view's `where` text just before it is parsed. A test makes it panic, to see that one view whose
    /// compile panics is that view's error and nothing else's. `None`, the default, parses as usual.
    pub view_before_parse: Option<BeforeParse>,
    /// How an ACP ask's listener check finds the listening ports of the agent's process, and how long after the start
    /// it first looks (ts-0208-dx). [`DaemonOptions::new`] gives `lsof` ([`ListenerCheck::system`]); a test gives a
    /// fake source, or `lsof` with no wait.
    pub listener_check: ListenerCheck,
    /// The program of the snapshot's `PreToolUse` hook (`collide-guard`; ts-0249-zx). `None`, the default, is the one
    /// beside the daemon's own binary ([`crate::guard_hook::guard_beside`]). A test gives its own path, so that none
    /// depends on where the test binary sits.
    pub guard_exe: Option<PathBuf>,
    /// How a board's toolchain cache is cloned from the person's caches. [`DaemonOptions::new`] gives
    /// [`NoClone`] (every folder starts empty), so no test's daemon clones what may be the person's caches; the
    /// daemon binary sets [`toolchain_cache::clone_for_root`].
    pub cache_clone: Arc<dyn CloneTree + Send + Sync>,
    /// The wake backend and battery probe of run-bound Stay Awake (ts-0337-aw). `None`, the default, never holds the
    /// machine awake, whatever `power.stay_awake` says, so no test's daemon starts `caffeinate`; the daemon binary sets
    /// [`crate::stay_awake::for_root`].
    pub stay_awake: Option<(Box<dyn WakeBackend>, Box<dyn BatteryProbe>)>,
}

/// Who is asking, as the daemon reads it when its options give no tree: the system's own answer, with the app known by
/// `app_executable` when the options name it, and otherwise by the file the app writes in the run folder
/// ([`auth::write_app_executable`]). A test that runs the daemon in its own process wraps this to stop at the test.
pub fn system_process_tree(
    paths: &DaemonPaths,
    app_executable: Option<PathBuf>,
) -> SystemProcessTree {
    SystemProcessTree::new(app_executable).with_app_file(paths)
}

/// How many notices a subscribed connection may have waiting ([`DaemonOptions::subscriber_queue`]).
pub const SUBSCRIBER_QUEUE: usize = 1024;

/// How often a limit's timer looks at the wall clock ([`DaemonOptions::limit_poll`]).
pub const LIMIT_POLL: Duration = Duration::from_secs(1);

/// The least a run stays paused for a limit ([`DaemonOptions::limit_min_pause`]): a reset time that is already past must
/// not resume a run into the same limit again at once.
pub const LIMIT_MIN_PAUSE: Duration = Duration::from_secs(30);

impl DaemonOptions {
    pub fn new(paths: DaemonPaths, shell: String, log: Box<dyn Write + Send>) -> DaemonOptions {
        DaemonOptions {
            paths,
            shell,
            capture: CaptureOptions::default(),
            app_executable: None,
            process_tree: None,
            desks: Arc::default(),
            clocks: Arc::new(SystemClocks),
            utc_offset_secs: None,
            log,
            handshake_wait: HANDSHAKE_WAIT,
            min_open_files: MIN_OPEN_FILES,
            shim_exe: None,
            daemon_start: None,
            phases: PhaseOptions::default(),
            on_phase_end: None,
            processes: Arc::new(SystemProcesses),
            cleanup: None,
            launchctl: None,
            home: std::env::var("HOME").ok(),
            workspaces_dir: None,
            free_space: Arc::new(SystemFreeSpace),
            git_env: Vec::new(),
            login: Arc::new(SystemLoginSession),
            sleep: Arc::new(std::thread::sleep),
            limit_poll: LIMIT_POLL,
            limit_min_pause: LIMIT_MIN_PAUSE,
            sampler_tick: TICK,
            claude_published: PublishedChoice::Off,
            claude_login: Arc::new(NotChecked),
            gh_login: Arc::new(GhNotChecked),
            claude_check_timeout: CHECK_TIMEOUT,
            claude_refresh_every: REFRESH_EVERY,
            subscriber_queue: SUBSCRIBER_QUEUE,
            feed_rebuilder: None,
            host_facts: None,
            load_context: None,
            secret_store: Arc::new(MemorySecretStore::new()),
            supervisor: SupervisorPolicy::default(),
            write_poll: WRITE_POLL,
            corpus_recheck: CORPUS_RECHECK,
            view_before_parse: None,
            listener_check: ListenerCheck::system(),
            guard_exe: None,
            cache_clone: Arc::new(NoClone),
            stay_awake: None,
        }
    }
}

/// How often a board's corpus reads the checkouts again and lists the sources that have no `watch` (0.10, Corpus).
pub const CORPUS_RECHECK: Duration = Duration::from_secs(10);

/// How often a queued write looks again at a checkout that was busy, for what no phase's end tells it: a rebase that
/// ended (ts-0114-hr).
pub const WRITE_POLL: Duration = Duration::from_secs(1);

/// How long the daemon waits for its asks to stop when it stops: a cancel stops a phase, which takes its grace.
const ASK_STOP_WAIT: Duration = Duration::from_secs(30);

/// What every thread of the daemon shares.
struct Shared {
    paths: DaemonPaths,
    token: String,
    store: Arc<Store>,
    health: StoreHealth,
    warnings: Mutex<Vec<String>>,
    env: Arc<Mutex<Option<BaseEnvironment>>>,
    file_runs: Arc<FileRuns>,
    shell: String,
    capture: CaptureOptions,
    /// The sessions of the captures in flight; the daemon's stop ends them ([`CaptureSessions::end_all`]).
    captures: CaptureSessions,
    tree: Arc<dyn ProcessTree + Send + Sync>,
    /// The Desks the daemon started or found running (ts-0459-nj).
    desks: Arc<Desks>,
    /// The `collide` binary a Desk finds first on its `PATH`.
    collide_exe: Option<PathBuf>,
    uid: u32,
    clocks: Arc<dyn Clocks + Send + Sync>,
    /// [`DaemonOptions::utc_offset_secs`].
    utc_offset_secs: Option<i64>,
    log: Arc<DaemonLog>,
    phases: Phases,
    launchctl: Option<Arc<dyn Launchctl>>,
    handshake_wait: Duration,
    /// Added to the environment of the git commands that open a board ([`DaemonOptions::git_env`]).
    git_env: Vec<(String, String)>,
    started_wall_ms: u64,
    started_uptime: Reading,
    login: Arc<dyn LoginSessions>,
    /// How the daemon before this one ended ([`login::End`]).
    previous_end: login::End,
    stop: AtomicBool,
    connections: AtomicUsize,
    /// The numbers connections are told apart by in the hub.
    next_connection: AtomicU64,
    /// Who has subscribed to the event stream, and the notices that reach them.
    hub: Arc<Hub>,
    /// The version of `claude` and the published one; the thread that refreshes the second.
    claude: Arc<ClaudeVersions>,
    /// How the first-run checks ask whether `claude` is logged in, and how long they wait on one `claude` process.
    claude_login: Arc<dyn LoginProbe>,
    claude_check_timeout: Duration,
    /// How the first-run checks ask whether `gh` is signed in; they wait on it as long as on `claude`.
    gh_login: Arc<dyn GhProbe>,
    claude_refresher: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// What `config.get` reads: the user's files and the loader.
    config: ConfigService,
    /// The providers behind each board's sources ([`crate::sources`]). They stop with the daemon.
    sources: Arc<Sources>,
    /// The corpus of each board ([`crate::corpus_service`]). Set once, right after `Shared` is made, because its
    /// threads reach the daemon through a weak reference.
    corpora: std::sync::OnceLock<Corpora>,
    /// The line locks, the live phases and the queued writes ([`crate::write_guard`]).
    guard: WriteGuard,
    /// What each view's members were, for the corpus they were worked out on ([`crate::views`]).
    views: ViewCache,
    /// The asks that are running (ts-0201-us), by id, each tied to the connection that started it.
    asks: Arc<AskRegistry>,
    /// Running Optimize… research agents (ts-0448-az), each tied to the connection that started it.
    optimizes: Arc<OptimizeRegistry>,
    /// The views of agents' terminals that clients have open.
    terminals: Arc<Terminals>,
    /// The keychain, which an ask's `secrets` resolve from at launch.
    secrets: Arc<dyn SecretStore>,
    /// One-launch external action grant sets (ts-0504-sg), immutable once registered.
    grants: Arc<Mutex<BTreeMap<String, crate::external_grants::GrantSet>>>,
    /// Serializes JSON/JSONL read-modify-write persistence (`events.jsonl`, `groups.json`, templates, phase models).
    persist_lock: Mutex<()>,
    /// Serializes `group.advance`, `up_next.advance`, and Up next group state mutations (resume/skip/remove) so
    /// concurrent callers cannot double-launch, overwrite a live run state, or launch tasks from a removed group.
    group_advance_lock: Mutex<()>,
    /// What each board's window shares with its Desk, and the focus the Desk waits to hand it (ts-0498-hb). Held in
    /// memory only: a window says it again within seconds.
    desk_views: Mutex<BTreeMap<String, DeskView>>,
    /// Turn-end checkout watchers for boards whose Desk has opened, keyed by canonical main checkout path (ts-0460-db).
    desk_watches: Mutex<BTreeMap<PathBuf, ActiveDeskWatch>>,
    /// Synchronizes Collide's own checkout commits/merges/writes with `check_desk_turn` (ts-0460-db).
    desk_mutation_gate: Arc<crate::desk_watch::DeskMutationGate>,
    /// Desk phase keys (`<run>/<phase>`) that already have a transcript turn-end watcher thread (ts-0460-db).
    desk_turn_watchers: Mutex<BTreeSet<String>>,
    /// Weak self-handle so background watchers spawned from `desk_open` do not keep `Shared` alive (ts-0460-db).
    self_weak: std::sync::OnceLock<Weak<Shared>>,
    /// [`DaemonOptions::listener_check`], lent to an ACP ask.
    listener_check: ListenerCheck,
}

struct ActiveDeskWatch {
    owner: PhaseKey,
    watch: crate::desk_watch::DeskWatch,
}

impl Shared {
    fn stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst) || SIGNALED.load(Ordering::SeqCst)
    }

    /// Starts watching `root` for Desk turn-end changes (ts-0460-db) and spawns a transcript watcher for the session.
    fn start_desk_watch(
        &self,
        board: &str,
        root: &Path,
        home: Option<&Path>,
        session_id: &str,
        phase_key: &PhaseKey,
    ) {
        let canonical = write_guard::canonical(root);
        {
            let mut watches = self.desk_watches.lock().unwrap_or_else(|e| e.into_inner());
            let same_owner = watches
                .get(&canonical)
                .is_some_and(|active| active.owner == *phase_key);
            if !same_owner {
                match crate::desk_watch::DeskWatch::with_git_env(&canonical, self.git_env.clone()) {
                    Ok(watch) => {
                        watches.insert(
                            canonical.clone(),
                            ActiveDeskWatch {
                                owner: phase_key.clone(),
                                watch,
                            },
                        );
                    }
                    Err(error) => {
                        self.log.line(&format!(
                            "board {board}: Desk checkout watch did not start: {error}"
                        ));
                        return;
                    }
                }
            }
        }
        let Some(transcript) =
            crate::adapters::claude::desk::transcript_path(home, &canonical, session_id)
        else {
            return;
        };
        let Some(weak) = self.self_weak.get().cloned() else {
            return;
        };
        let watch_key = format!("{}/{}", phase_key.run, phase_key.phase);
        {
            let mut watched = self
                .desk_turn_watchers
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !watched.insert(watch_key.clone()) {
                return;
            }
        }
        let board = board.to_string();
        let phase_key = phase_key.clone();
        let mut offset = std::fs::metadata(&transcript).map(|m| m.len()).unwrap_or(0);
        let _ = spawn_named("collide-desk-watch", move || {
            use std::io::{Read, Seek, SeekFrom};
            let mut pending = Vec::<u8>::new();
            loop {
                std::thread::sleep(Duration::from_millis(200));
                let Some(shared) = weak.upgrade() else {
                    break;
                };
                if shared.stopping() {
                    break;
                }
                let live = matches!(
                    shared.phases.state(&phase_key),
                    Some(PhaseState::Pending {} | PhaseState::Running {})
                );
                let mut saw_turn_end = false;
                if let Ok(mut file) = std::fs::File::open(&transcript)
                    && let Ok(len) = file.metadata().map(|m| m.len())
                {
                    if len < offset {
                        offset = 0;
                        pending.clear();
                    }
                    if len > offset && file.seek(SeekFrom::Start(offset)).is_ok() {
                        let mut buf = Vec::new();
                        if file.read_to_end(&mut buf).is_ok() {
                            offset += buf.len() as u64;
                            pending.extend_from_slice(&buf);
                            while let Some(pos) = pending.iter().position(|&b| b == b'\n') {
                                let line_bytes: Vec<u8> = pending.drain(..=pos).collect();
                                let line = String::from_utf8_lossy(&line_bytes);
                                if crate::desk_watch::is_turn_end_line(line.trim()) {
                                    saw_turn_end = true;
                                }
                            }
                        }
                    }
                }
                if saw_turn_end
                    && let Err(error) = shared.check_desk_turn(&board, &canonical, Some(&phase_key))
                {
                    shared.log.line(&format!(
                        "board {board}: Desk checkout turn-end check failed: {error}"
                    ));
                }
                if !live {
                    let mut watches = shared
                        .desk_watches
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if watches
                        .get(&canonical)
                        .is_some_and(|active| active.owner == phase_key)
                    {
                        watches.remove(&canonical);
                    }
                    drop(watches);
                    shared
                        .desk_turn_watchers
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&watch_key);
                    break;
                }
            }
        });
    }

    fn note_own_commit(&self, checkout: &Path, commit: &str) {
        let canonical = write_guard::canonical(checkout);
        let mut watches = self.desk_watches.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = watches.get_mut(&canonical)
            && let Err(error) = active.watch.note_own_commit(commit)
        {
            self.log.line(&format!(
                "checkout {}: could not note own commit `{commit}` for Desk watch: {error}",
                canonical.display()
            ));
        }
    }

    fn note_own_merge(&self, checkout: &Path, before: &str, after: &str) {
        let canonical = write_guard::canonical(checkout);
        let mut watches = self.desk_watches.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = watches.get_mut(&canonical)
            && let Err(error) = active.watch.note_own_merge(before, after)
        {
            self.log.line(&format!(
                "checkout {}: could not note own merge `{before}..{after}` for Desk watch: {error}",
                canonical.display()
            ));
        }
    }

    fn note_own_write(&self, root: &Path, files: &[String]) {
        let canonical = write_guard::canonical(root);
        let mut watches = self.desk_watches.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = watches.get_mut(&canonical)
            && let Err(error) = active.watch.note_own_write(files)
        {
            self.log.line(&format!(
                "checkout {}: could not note own write for Desk watch: {error}",
                canonical.display()
            ));
        }
    }

    /// Checks `root` against the Desk turn baseline, flags any changed files with their diffs on the board's event
    /// feed, and leaves every file as it is.
    fn check_desk_turn(
        &self,
        board: &str,
        root: &Path,
        owner: Option<&PhaseKey>,
    ) -> Result<crate::desk_watch::DeskTurnReport, String> {
        let canonical = write_guard::canonical(root);
        let _check_guard = self.desk_mutation_gate.begin_check(&canonical);
        let report = {
            let mut watches = self.desk_watches.lock().unwrap_or_else(|e| e.into_inner());
            let Some(active) = watches.get_mut(&canonical) else {
                return Err(format!("no Desk watch is active for board `{board}`"));
            };
            if let Some(expected_owner) = owner
                && active.owner != *expected_owner
            {
                return Ok(crate::desk_watch::DeskTurnReport {
                    files: Vec::new(),
                    more: 0,
                    note: crate::desk_watch::TURN_CHECK_NOTE.to_string(),
                });
            }
            active.watch.end_turn()?
        };
        drop(_check_guard);
        if report.is_empty() {
            return Ok(report);
        }
        let count = report.files.len() + report.more as usize;
        let noun = if count == 1 { "file" } else { "files" };
        let title = format!("Desk turn changed {count} {noun} in the main checkout");
        self.log.line(&format!("board {board}: {title}"));
        let now_ms = self.clocks.read(Clock::Wall).nanos / 1_000_000;
        let id = unique_id("ev", now_ms);
        match crate::events_feed::build_event(
            id,
            crate::events_feed::PostBoardEventInput {
                board: board.to_string(),
                title,
                body: Some(report.format_markdown()),
                label: Some("checkout".to_string()),
                icon: None,
                parent_id: None,
            },
            crate::events_feed::EventPoster::Desk,
            now_ms,
            None,
        ) {
            Ok(event) => {
                let path = self.paths.runs_dir.with_file_name("events.jsonl");
                let saved = {
                    let _guard = self.persist_lock.lock().unwrap_or_else(|e| e.into_inner());
                    crate::events_feed::append_event(&path, &event)
                };
                match saved {
                    Ok(()) => self.hub.publish_board_event(event_to_wire(event)),
                    Err(error) => self.log.line(&format!(
                        "board {board}: could not record Desk checkout warning event: {error}"
                    )),
                }
            }
            Err(error) => self.log.line(&format!(
                "board {board}: could not build Desk checkout warning event: {error}"
            )),
        }
        Ok(report)
    }

    /// Whether a board name is already used on disk: its folder of the user's files, or its pack data. A new board
    /// never takes one (ts-0191-nv).
    fn board_name_taken(&self, name: &str) -> bool {
        self.config.lines().board_folder_exists(name)
            || self
                .paths
                .runs_dir
                .with_file_name("pack-data")
                .join(name)
                .exists()
    }

    /// Records the root commits of the repository at `root` for `board`, when none are recorded. A failure is logged
    /// and does not fail the request: the board works without them, and the next look tries again.
    fn note_root_commits(&self, board: &str, root: &Path) {
        match self.store.root_commits(board) {
            Ok(Some(_)) => return,
            Ok(None) => {}
            Err(error) => return self.log.line(&format!("board {board}: {error}")),
        }
        let recorded = boards::root_commits(root, &self.git_env).and_then(|commits| {
            self.store
                .record_root_commits(board, &commits)
                .map_err(|error| error.to_string())
        });
        if let Err(error) = recorded {
            self.log.line(&format!(
                "board {board}: root commits not recorded: {error}"
            ));
        }
    }

    fn warn(&self, text: String) {
        self.warnings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(text);
    }

    /// Captures the environment now and keeps the newest good capture. A capture that fell back does not replace one
    /// the login shell gave: a failed second capture should not make the daemon forget a working `PATH`.
    fn capture_environment(&self) -> BaseEnvironment {
        let new = BaseEnvironment::capture_in(
            &self.shell,
            self.clocks.as_ref(),
            &self.capture,
            &self.captures,
        );
        self.log.line(&new.source.describe());
        let mut current = self.env.lock().unwrap_or_else(|e| e.into_inner());
        let keep_old = matches!(new.source, EnvSource::Minimal { .. })
            && matches!(
                current.as_ref().map(|e| &e.source),
                Some(EnvSource::LoginShell { .. })
            );
        if let EnvSource::Minimal { reason, .. } = &new.source {
            self.warn(format!("the base environment is the minimal one: {reason}"));
        }
        if keep_old {
            self.log
                .line("the earlier capture from the login shell is kept");
        } else {
            *current = Some(new.clone());
        }
        new
    }
}

/// A running daemon: the accept thread and what it shares. Dropping it stops it.
pub struct Daemon {
    shared: Arc<Shared>,
    accept: Option<JoinHandle<()>>,
    sampler: Option<JoinHandle<()>>,
    writer: Option<JoinHandle<()>>,
    /// Run-bound Stay Awake's thread (ts-0337-aw), when the options give it a backend.
    awake: Option<JoinHandle<()>>,
}

impl Daemon {
    /// Runs the start sequence of the module doc and returns once the socket is bound and accepting.
    pub fn start(options: DaemonOptions) -> Result<Daemon, SocketError> {
        let DaemonOptions {
            paths,
            shell,
            capture,
            app_executable,
            process_tree,
            desks,
            clocks,
            utc_offset_secs,
            log,
            handshake_wait,
            min_open_files,
            shim_exe,
            daemon_start,
            phases: phase_options,
            on_phase_end,
            processes,
            cleanup,
            launchctl,
            home,
            workspaces_dir,
            free_space,
            git_env,
            login,
            sleep,
            limit_poll,
            limit_min_pause,
            sampler_tick,
            claude_published,
            claude_login,
            gh_login,
            claude_check_timeout,
            claude_refresh_every,
            subscriber_queue,
            write_poll,
            corpus_recheck,
            view_before_parse,
            listener_check,
            feed_rebuilder,
            host_facts,
            load_context,
            secret_store,
            supervisor,
            guard_exe,
            cache_clone,
            stay_awake,
        } = options;
        let log = Arc::new(DaemonLog {
            sink: Mutex::new(log),
            failures: AtomicU64::new(0),
            clocks: clocks.clone(),
        });
        log.line(&format!(
            "daemon {} starting, pid {}",
            env!("CARGO_PKG_VERSION"),
            std::process::id()
        ));
        let mut warnings = Vec::new();

        // The login session (step 2): how the last daemon ended, and this one's record.
        let session_file = paths.runs_dir.with_file_name(login::FILE);
        let previous_end = match login::begin(
            &session_file,
            login.as_ref(),
            clocks.read(Clock::Wall).nanos / 1_000_000,
        ) {
            Ok(end) => {
                log.line(end.describe());
                end
            }
            Err(error) => {
                log.line(&format!("the login session could not be recorded: {error}"));
                login::End::First
            }
        };

        // Fail fast, before anything is made: the path's length, then the directory.
        auth::prepare_daemon_socket(&StdFs, auth::daemon_uid(), &paths)
            .inspect_err(|e| log.line(&format!("cannot start: {e}")))?;

        match raise_open_file_limit(min_open_files) {
            Ok(limit) if limit.soft_after < min_open_files => {
                let text = format!(
                    "the open-file limit is {} and the hard limit is {}, under the {min_open_files} the daemon wants",
                    limit.soft_after, limit.hard
                );
                log.line(&text);
                warnings.push(text);
            }
            Ok(limit) => log.line(&format!(
                "open-file soft limit {} (was {})",
                limit.soft_after, limit.soft_before
            )),
            Err(error) => {
                let text = format!("the open-file limit could not be raised: {error}");
                log.line(&text);
                warnings.push(text);
            }
        }

        let (store, health) = open_store(&paths, &log, &mut warnings)?;
        let store = Arc::new(store);
        let token = load_or_make_token(&paths.token_file)?;
        let queue = Arc::new(Queue::load(store.clone(), {
            let log = log.clone();
            Arc::new(move |text: &str| log.line(text))
        }));
        // The event stream's hub: the Queue tells it of each change, and the events' door tells it of each event.
        let hub = Arc::new(Hub::new(subscriber_queue, {
            let log = log.clone();
            Arc::new(move |text: &str| log.line(text))
        }));
        queue.on_change({
            let hub = hub.clone();
            Arc::new(move |changed| hub.publish_queue(changed))
        });

        // The metrics every run is recorded in, whatever the observers are set to (ts-0067-kw).
        let metrics = Arc::new(Metrics::new(store.clone(), clocks.clone(), {
            let log = log.clone();
            Arc::new(move |text: &str| log.line(text))
        }));

        // File-task runs (ts-0065-kx). They wait for the first capture of the base environment, which is in `env`, and
        // they end their run and release their workspace in the phase-end hook, ahead of the hook the options carry.
        let env: Arc<Mutex<Option<BaseEnvironment>>> = Arc::new(Mutex::new(None));
        let claude = ClaudeVersions::new(VersionsOptions {
            refresh_every: claude_refresh_every,
            home: home.clone(),
            log: {
                let log = log.clone();
                Arc::new(move |text: &str| log.line(text))
            },
        });
        // A source is made once the start capture ends: until then the published version is "not known yet"
        // (ts-0166-rq).
        if !matches!(claude_published, PublishedChoice::Off) {
            claude.expect_source();
        }
        let ask_secrets = secret_store.clone();
        // `config.get` reads the repo's layer through the loader. The cache is beside the runs, like the workspaces.
        let config = ConfigService::new(
            home.clone(),
            load_context.unwrap_or_else(|| {
                system_load_context(
                    paths.runs_dir.with_file_name("cache"),
                    Inputs::from_process(),
                    home.clone().filter(|home| !home.is_empty()).map(Into::into),
                )
            }),
            git_env.clone(),
            secret_store,
        )
        .with_workspaces({
            // The worktree root and the paths the store recorded: a `dev:` folder may not be under either.
            let root = paths.runs_dir.with_file_name("workspaces");
            let store = store.clone();
            Arc::new(move || {
                let mut found = vec![root.clone()];
                if let Ok(contexts) = store.run_contexts() {
                    for (_, json) in contexts {
                        let value: serde_json::Value =
                            serde_json::from_str(&json).unwrap_or_default();
                        if let Some(path) =
                            value.get("workspace_path").and_then(|path| path.as_str())
                        {
                            found.push(std::path::PathBuf::from(path));
                        }
                    }
                }
                found
            })
        });
        // The floor a run starts above is the `disk.floor_gib` of its board, read at each check.
        let floor: FloorSource = {
            let (config, store, env, log) =
                (config.clone(), store.clone(), env.clone(), log.clone());
            Arc::new(move |board| {
                let root = board.and_then(|id| store.board_root(id).ok().flatten());
                let board = board.zip(root.as_deref()).map(|(id, root)| BoardRef {
                    id,
                    root: Path::new(root),
                });
                let read = config.floor(board, &captured_path(&env));
                for problem in &read.problems {
                    log.line(&format!("disk.floor_gib: {problem}"));
                }
                read.floor
            })
        };
        let live = Arc::new(LivePhases::new());
        let guard = WriteGuard::new(WriteGuardConfig {
            queue: queue.clone(),
            live: live.clone(),
            git_env: git_env.clone(),
            now_ms: {
                let clocks = clocks.clone();
                Arc::new(move || clocks.read(Clock::Wall).nanos / 1_000_000)
            },
            log: {
                let log = log.clone();
                Arc::new(move |text: &str| log.line(text))
            },
        });
        let collide_exe = shim_exe.clone();
        let file_runs = Arc::new(FileRuns::new(FileRunConfig {
            live,
            runs_dir: paths.runs_dir.clone(),
            workspaces_dir: workspaces_dir
                .clone()
                .unwrap_or_else(|| paths.runs_dir.with_file_name("workspaces")),
            home: home.clone(),
            clocks: clocks.clone(),
            free_space: free_space.clone(),
            floor: floor.clone(),
            git_env: git_env.clone(),
            base_env: {
                let env = env.clone();
                Arc::new(move |wait| wait_for_environment(&env, wait))
            },
            capture_wait: capture.timeout + CAPTURE_WAIT_MARGIN,
            log: {
                let log = log.clone();
                Arc::new(move |text: &str| log.line(text))
            },
            store: store.clone(),
            queue: queue.clone(),
            sleep,
            limit_poll,
            limit_min_pause,
            metrics: metrics.clone(),
            claude: claude.clone(),
            collide_exe: collide_exe.clone(),
            daemon_socket: paths.socket.clone(),
            token_file: paths.token_file.clone(),
            guard_exe: guard_exe.or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|exe| crate::guard_hook::guard_beside(&exe))
            }),
            cache_clone: cache_clone.clone(),
        }));
        let on_phase_pause: Option<PhasePauseHook> = {
            let runs = file_runs.clone();
            Some(Box::new(move |phases, paused| {
                runs.on_phase_pause(phases, paused);
            }))
        };
        let on_phase_end: Option<PhaseEndHook> = {
            let runs = file_runs.clone();
            Some(Box::new(move |phases, end| {
                runs.on_phase_end(phases, end);
                if let Some(hook) = &on_phase_end {
                    hook(phases, end);
                }
            }))
        };
        let grants: Arc<Mutex<BTreeMap<String, crate::external_grants::GrantSet>>> = Arc::default();
        // Adoption comes before the bind: a client that connects sees every phase in the state it is in.
        let phases = Phases::new(PhasesConfig {
            runs_dir: paths.runs_dir.clone(),
            shim_exe,
            daemon_start,
            options: phase_options,
            on_phase_end,
            store: store.clone(),
            clocks: clocks.clone(),
            log: {
                let log = log.clone();
                Arc::new(move |text: &str| log.line(text))
            },
            processes,
            cleanup,
            disk: Some((free_space.clone(), floor)),
            queue: queue.clone(),
            on_phase_pause,
            rebuild_feed: {
                let runs = file_runs.clone();
                Some(Box::new(move |key, dir| {
                    feed_rebuilder
                        .as_ref()
                        .and_then(|rebuild| rebuild(key, dir))
                        .or_else(|| runs.rebuild_feed(key, dir))
                }))
            },
            metrics: metrics.clone(),
            presence_of: {
                let runs = file_runs.clone();
                Some(Arc::new(move |run: &str| runs.presence_of(run)))
            },
            host_facts: host_facts.or_else(|| {
                let runs = file_runs.clone();
                Some(Arc::new(move |key: &PhaseKey| runs.host_facts(key)))
            }),
            read_guard_of: {
                let runs = file_runs.clone();
                Some(Arc::new(move |key: &PhaseKey| runs.read_guard(key)))
            },
            on_event: {
                let hub = hub.clone();
                let grants = grants.clone();
                Some(Arc::new(move |event: &Event| {
                    // A launch's grants end with it (ts-0504-sg): a later re-prompt does not get them back.
                    if let collide_core::events::EventBody::RunTransition { run, to, .. } =
                        &event.body
                        && crate::held_hosts::is_over(to)
                        && let Some(set) = grants
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .get_mut(run)
                    {
                        set.close();
                    }
                    hub.publish_event(event)
                }))
            },
            on_output: {
                let hub = hub.clone();
                Some(Arc::new(
                    move |key: &PhaseKey, index, event: &StampedEvent| {
                        hub.publish_output(RunOutputNotice {
                            run: key.run.clone(),
                            phase: key.phase.clone(),
                            instance: None,
                            entry: crate::run_output::entry(index, event),
                        });
                    },
                ))
            },
        })
        .map_err(SocketError::Store)?;
        match adopt_shims(&paths.runs_dir) {
            Ok(found) => {
                log.line(&format!("adopting {} shim directories", found.len()));
                phases.adopt(found);
                for key in crate::desk::know_again(&phases, &desks) {
                    log.line(&format!(
                        "{key}: the Desk that ran before could not be found again, so its calls are not known as its own"
                    ));
                }
            }
            Err(error) => {
                let text = format!("the runs could not be scanned for shims: {error}");
                log.line(&text);
                warnings.push(text);
            }
        }
        // What the shims decided while no daemon ran is in their logs.
        record_egress_of_all_runs(&store, &paths.runs_dir, &log);
        // A limit that reset while no daemon ran is resumed by this one, with no client connected.
        file_runs.recover(&phases);
        // What a clear that was cut short left aside.
        if let Some(data_dir) = paths.runs_dir.parent().map(Path::to_path_buf) {
            std::thread::spawn(move || {
                let _ = toolchain_cache::sweep(&data_dir);
            });
        }
        let listener =
            bind_socket(&paths).inspect_err(|e| log.line(&format!("cannot start: {e}")))?;
        log.line(&format!("listening on {}", paths.socket.display()));

        // The providers of a board's sources: their data folders are beside the runs, and they wait for the first
        // capture of the base environment like a run does.
        let sources = Arc::new(Sources::new(SourcesConfig {
            config: config.clone(),
            store: store.clone(),
            data_root: paths.runs_dir.with_file_name("pack-data"),
            policy: supervisor,
            base_env: {
                let env = env.clone();
                let wait = capture.timeout + CAPTURE_WAIT_MARGIN;
                Arc::new(move || wait_for_environment(&env, wait))
            },
            git_env: git_env.clone(),
        }));

        let uid = auth::daemon_uid();
        let tree = process_tree.unwrap_or_else(|| {
            Arc::new(system_process_tree(&paths, app_executable).with_desks(desks.clone()))
        });
        let shared = Arc::new(Shared {
            paths,
            token,
            store,
            health,
            warnings: Mutex::new(warnings),
            env,
            file_runs,
            shell,
            capture,
            captures: CaptureSessions::default(),
            tree,
            uid,
            started_wall_ms: clocks.read(Clock::Wall).nanos / 1_000_000,
            started_uptime: clocks.read(Clock::Uptime),
            clocks,
            utc_offset_secs,
            log,
            phases,
            launchctl,
            handshake_wait,
            git_env,
            login,
            previous_end,
            stop: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
            next_connection: AtomicU64::new(1),
            hub,
            claude,
            claude_login,
            claude_check_timeout,
            gh_login,
            claude_refresher: Mutex::new(None),
            config,
            sources,
            corpora: std::sync::OnceLock::new(),
            guard,
            views: ViewCache::new(view_before_parse),
            asks: Arc::new(AskRegistry::default()),
            optimizes: Arc::new(OptimizeRegistry::default()),
            terminals: Arc::new(Terminals::default()),
            desks,
            collide_exe,
            secrets: ask_secrets,
            grants,
            persist_lock: Mutex::new(()),
            group_advance_lock: Mutex::new(()),
            desk_views: Mutex::default(),
            desk_watches: Mutex::default(),
            desk_mutation_gate: Arc::default(),
            desk_turn_watchers: Mutex::default(),
            self_weak: std::sync::OnceLock::new(),
            listener_check,
        });
        let corpora = make_corpora(&shared, workspaces_dir, corpus_recheck);
        let _ = shared.corpora.set(corpora);
        let _ = shared.self_weak.set(Arc::downgrade(&shared));
        shared
            .file_runs
            .set_task_ops(Arc::new(DaemonTaskOps(Arc::downgrade(&shared))));
        // Restart Desk checkout watches and turn-end watchers for live Desk sessions adopted on startup (ts-0460-db).
        for key in shared.phases.live_keys() {
            if let Some(adopted) = crate::desk::adopted_desk(&shared.phases, &key) {
                let watch_home = shared
                    .config
                    .lines()
                    .home()
                    .map(Path::to_path_buf)
                    .or_else(|| home.as_deref().map(PathBuf::from));
                shared.start_desk_watch(
                    &adopted.board,
                    &adopted.root,
                    watch_home.as_deref(),
                    &adopted.session_id,
                    &adopted.key,
                );
            }
        }

        let capturing = shared.clone();
        spawn_named("collide-env-capture", move || {
            let captured = capturing.capture_environment();
            // The version of `claude` is read at start, and the published one is fetched, once there is an
            // environment to find the binary and the proxy in.
            capturing.file_runs.read_claude_version(Duration::ZERO);
            if let Some(source) = claude_published.source(captured.vars) {
                let refresher = capturing.claude.start_refreshing(source);
                *capturing
                    .claude_refresher
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(refresher);
            }
        })
        .map_err(|source| SocketError::Io {
            context: "could not start the environment capture's thread".to_string(),
            source,
        })?;

        let serving = shared.clone();
        let accept = spawn_named("collide-accept", move || accept_loop(&serving, &listener))
            .map_err(|source| SocketError::Io {
                context: "could not start the accept thread".to_string(),
                source,
            })?;
        #[cfg(target_os = "linux")]
        {
            // It ends with the daemon's stop flag, and holds nothing that a stop waits for.
            let calls = shared.clone();
            spawn_named("collide-run-calls", move || mailbox_loop(&calls)).map_err(|source| {
                SocketError::Io {
                    context: "could not start the thread of the runs' calls".to_string(),
                    source,
                }
            })?;
        }
        let sampling = shared.clone();
        let sampler = spawn_named("collide-sampler", move || {
            sampler_loop(&sampling, &metrics, sampler_tick);
        })
        .map_err(|source| SocketError::Io {
            context: "could not start the sampler's thread".to_string(),
            source,
        })?;
        let writing = shared.clone();
        let writer = spawn_named("collide-write-queue", move || {
            writer_loop(&writing, write_poll);
        })
        .map_err(|source| SocketError::Io {
            context: "could not start the queued writes' thread".to_string(),
            source,
        })?;
        let awake = match stay_awake {
            Some((backend, battery)) => {
                let waking = shared.clone();
                let awake_home = home.clone();
                Some(
                    spawn_named("collide-stay-awake", move || {
                        stay_awake_loop(&waking, StayAwake::new(backend, battery), awake_home);
                    })
                    .map_err(|source| SocketError::Io {
                        context: "could not start the stay-awake thread".to_string(),
                        source,
                    })?,
                )
            }
            None => None,
        };
        // Each stored board's corpus fills on its own thread, so nothing here waits for a provider.
        if let Some(corpora) = shared.corpora.get() {
            corpora.start_stored();
        }
        Ok(Daemon {
            shared,
            accept: Some(accept),
            sampler: Some(sampler),
            writer: Some(writer),
            awake,
        })
    }

    /// How the daemon before this one ended: a stop, host shutdown at logout, or a crash.
    pub fn previous_end(&self) -> login::End {
        self.shared.previous_end
    }

    /// Holds `board`'s cache as `workspace.clear` does while it deletes ([`FileRuns::hold_cache`]).
    pub fn hold_cache(&self, board: &str) -> Option<crate::file_run::CacheHold<'_>> {
        self.shared.file_runs.hold_cache(board)
    }

    pub fn paths(&self) -> &DaemonPaths {
        &self.shared.paths
    }

    /// [`FileRuns::set_on_cold`], for a test: no pack's workflow is launched yet.
    pub fn set_on_cold(&self, on_cold: collide_core::workflow::OnCold) {
        self.shared.file_runs.set_on_cold(on_cold);
    }

    /// The daemon's phases: start one, write to one, ask its state. Cloning it shares them.
    pub fn phases(&self) -> Phases {
        self.shared.phases.clone()
    }

    /// The daemon's store, for a reader of the events and of the metrics tables.
    pub fn store(&self) -> Arc<Store> {
        self.shared.store.clone()
    }

    /// The live phases the line guards read. A test registers a phase here, as a run's workspace does, to see a write
    /// wait for it.
    pub fn live_phases(&self) -> Arc<LivePhases> {
        self.shared.guard.live().clone()
    }

    /// The Queue items the daemon holds, those of `run` when it is given.
    pub fn queue_items(&self, run: Option<&str>) -> Vec<QueueItem> {
        self.shared.file_runs.queue_items(run)
    }

    /// Exports one stored run-question row (`seq`) to its task's source according to `questions.keep`.
    pub fn export_question_seq(&self, seq: i64) {
        self.shared
            .file_runs
            .export_question_seq(&self.shared.phases, seq);
    }

    /// The events of the store after `seq`, oldest first.
    pub fn events_since(&self, seq: u64) -> Result<Vec<Event>, StoreError> {
        self.shared.store.events_since(seq)
    }

    /// Checks `board`'s main checkout for files changed during the current Desk turn (ts-0460-db).
    /// When changes are found, flags them with their diff on the board's event feed and leaves them as they are.
    pub fn check_desk_turn(
        &self,
        board: &str,
    ) -> Result<crate::desk_watch::DeskTurnReport, String> {
        let root = board_root(&self.shared, board).map_err(|error| error.message)?;
        self.shared.check_desk_turn(board, Path::new(&root), None)
    }

    /// The newest base environment, as a value a phase copies. `None` until the first capture ends.
    pub fn base_environment(&self) -> Option<BaseEnvironment> {
        self.shared
            .env
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// How many log lines a failing writer has dropped.
    pub fn log_failures(&self) -> u64 {
        self.shared.log.failures.load(Ordering::SeqCst)
    }

    /// Stops accepting, closes the connections as they notice, and removes the socket. The token file stays: it is
    /// made once, at the first start.
    pub fn stop(mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.join();
    }

    /// Blocks until the daemon is stopped, by [`Daemon::stop`] from another thread or by a signal ([`run`]).
    pub fn wait(mut self) {
        self.join();
    }

    fn join(&mut self) {
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        // The sampler ends within a slice of the stop flag; nothing else ends it.
        if let Some(sampler) = self.sampler.take() {
            self.shared.stop.store(true, Ordering::SeqCst);
            let _ = sampler.join();
        }
        if let Some(writer) = self.writer.take() {
            self.shared.stop.store(true, Ordering::SeqCst);
            let _ = writer.join();
        }
        // Stay Awake releases what it holds when it sees the stop.
        if let Some(awake) = self.awake.take() {
            self.shared.stop.store(true, Ordering::SeqCst);
            let _ = awake.join();
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // A capture runs in a session of its own, which nothing else ends: the daemon would leave its shell behind.
        self.shared.captures.end_all();
        // The same for a `claude --version` in flight, which runs in a group of its own.
        self.shared.claude.end_reads();
        self.join();
        // An ask belongs to its connection, and the connections are gone, so each ask is cancelled and stopping: wait
        // for its child to be stopped, not left to run.
        self.shared.optimizes.cancel_all();
        if !self.shared.asks.wait_idle(ASK_STOP_WAIT) {
            self.shared
                .log
                .line("an ask was still running when the daemon stopped");
        }
        if !self.shared.optimizes.wait_idle(ASK_STOP_WAIT) {
            self.shared
                .log
                .line("an optimize agent was still running when the daemon stopped");
        }
        // The providers of the sources end with the daemon: no child outlives it.
        self.shared.sources.stop();
        // The corpus threads end once the sources do: a call that waited on a provider has returned.
        if let Some(corpora) = self.shared.corpora.get() {
            corpora.shutdown();
        }
        // The limit timers end first: one that is resuming a run needs the phases.
        self.shared.file_runs.shutdown();
        self.shared.claude.stop();
        let refresher = self
            .shared
            .claude_refresher
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(refresher) = refresher {
            let _ = refresher.join();
        }
        // The shims go on: they belong to no daemon. Only the daemon's watchers of them end.
        self.shared.phases.stop();
        // Whether the daemon ends because the login session does is the last thing it records.
        match login::finish(
            &self.shared.paths.runs_dir.with_file_name(login::FILE),
            self.shared.login.as_ref(),
        ) {
            Ok(end) => self.shared.log.line(end.describe()),
            Err(error) => self
                .shared
                .log
                .line(&format!("the login session was not marked ended: {error}")),
        }
        // Last, because booting out the job ends this process: a stopped daemon leaves no loaded job behind.
        if let Some(launchctl) = &self.shared.launchctl {
            match boot_out_recorded_job(&self.shared.paths.lock_file, launchctl.as_ref()) {
                Ok(Some(label)) => self
                    .shared
                    .log
                    .line(&format!("booted out the launchd job {label}")),
                Ok(None) => {}
                Err(error) => self
                    .shared
                    .log
                    .line(&format!("the launchd job could not be booted out: {error}")),
            }
        }
    }
}

/// The longest the sampler sleeps before it looks at the stop flag again.
const SAMPLER_SLICE: Duration = Duration::from_millis(50);

/// Puts in the store what every run's shims logged (ts-0346-bt). A failure is logged: the daemon starts without it,
/// and `run.record` reads the run's logs again.
fn record_egress_of_all_runs(store: &Store, runs_dir: &Path, log: &DaemonLog) {
    let Ok(runs) = std::fs::read_dir(runs_dir) else {
        return;
    };
    for run in runs.flatten() {
        let run = run.file_name().to_string_lossy().into_owned();
        if let Err(error) = crate::egress_log::record_run_egress(store, runs_dir, &run) {
            log.line(&format!(
                "run {run}: its egress decisions were not recorded: {error}"
            ));
        }
    }
}

/// One tick every `tick`: reads the clocks and records a sleep the sampler finds ([`Sampler::tick`]). It sleeps in
/// slices so a stop is seen within one.
fn sampler_loop(shared: &Shared, metrics: &Metrics, tick: Duration) {
    let mut sampler = Sampler::new(ClockPair::read(shared.clocks.as_ref()));
    let slice = SAMPLER_SLICE.min(tick);
    loop {
        let mut waited = Duration::ZERO;
        while waited < tick {
            if shared.stopping() {
                return;
            }
            std::thread::sleep(slice);
            waited += slice;
        }
        let ticked = sampler.tick(shared.clocks.as_ref());
        if let Some(sleep) = ticked.sleep {
            metrics.sleep_interval(sleep.length, &ticked.now);
        }
    }
}

/// Run-bound Stay Awake (ts-0337-aw): every [`stay_awake::TICK`], reads `power.*` from the user's file and the live
/// phases, and reconciles; logs each change of state; releases everything when the daemon stops. It sleeps in slices
/// so a stop is seen within one.
fn stay_awake_loop(shared: &Shared, mut manager: StayAwake, home: Option<String>) {
    let mut last: Option<StayAwakeState> = None;
    loop {
        let now_ms = shared.clocks.read(Clock::Continuous).nanos / 1_000_000;
        let live = shared.phases.live();
        let state = manager.reconcile(now_ms, live, stay_awake::read_settings(home.as_deref()));
        let changed = match (&last, &state) {
            (
                Some(StayAwakeState::Holding { live_runs: a, .. }),
                StayAwakeState::Holding { live_runs: b, .. },
            ) => a != b,
            (Some(before), now) => before != now,
            (None, StayAwakeState::Disabled) => false,
            (None, _) => true,
        };
        if changed {
            shared.log.line(&state.to_string());
        }
        last = Some(state);
        let mut waited = Duration::ZERO;
        while waited < stay_awake::TICK {
            if shared.stopping() {
                manager.shutdown();
                return;
            }
            std::thread::sleep(SAMPLER_SLICE);
            waited += SAMPLER_SLICE;
        }
    }
}

/// Applies the queued writes of every checkout that can have them applied now, at start and then whenever a phase ended
/// or `poll` passed. It sleeps in slices so a stop is seen within one.
fn writer_loop(shared: &Shared, poll: Duration) {
    let slice = SAMPLER_SLICE.min(poll);
    drain_all(shared);
    loop {
        let mut waited = Duration::ZERO;
        while waited < poll {
            if shared.stopping() {
                return;
            }
            if shared.guard.live().take_released() {
                break;
            }
            std::thread::sleep(slice);
            waited += slice;
        }
        if shared.stopping() {
            return;
        }
        drain_all(shared);
    }
}

fn drain_all(shared: &Shared) {
    for checkout in shared.guard.checkouts_waiting() {
        shared
            .guard
            .hold(&checkout, || drain_checkout(shared, &checkout));
    }
}

/// Applies the queued writes of `checkout`, oldest first. The caller holds its line lock.
fn drain_checkout(shared: &Shared, checkout: &Path) {
    shared
        .guard
        .drain(checkout, &mut |write| apply_queued(shared, write));
}

/// Applies a stored write as the person who asked: the same `apply` and the same events as a write that was not
/// queued. A write whose version is old is not applied: the source says conflict, and the Queue says which task moved.
fn apply_queued(shared: &Shared, write: QueuedWrite) -> Applied {
    let root = match board_root(shared, &write.board) {
        Ok(root) => root,
        Err(error) => return Applied::Problem(error.message),
    };
    let source = match source_of(shared, &write.board, &root, &write.source) {
        Ok(source) => source,
        Err(error) => return Applied::Problem(source_failed(error).message),
    };
    if let Some(commit) = &write.commit
        && let Err(error) = check_ref(&write.checkout, &commit.line)
    {
        return Applied::Problem(error.to_string());
    }
    let _watch_guard = shared.desk_mutation_gate.enter(&write.checkout);
    match apply_and_record(
        shared,
        &write.board,
        write.actor.clone(),
        &source,
        &write.apply,
    ) {
        Ok(result) => {
            if let Some(commit) = &write.commit {
                commit_write(shared, &write.checkout, &result, commit);
            } else if shared.guard.live().has_at_root(&write.checkout) {
                commit_root_write(shared, &write.checkout, &result, &write.apply.op);
            }
            settled(&result)
        }
        Err(error) => Applied::Problem(source_failed(error).message),
    }
}

/// Keeps the files of a person's write for `task.record`. The write is made whether or not this is.
fn remember_unrecorded(shared: &Shared, board: &str, files: &[String]) {
    let Some(data_dir) = shared.paths.runs_dir.parent() else {
        return;
    };
    let added = board_root(shared, board)
        .map_err(|error| error.message)
        .and_then(|root| {
            crate::unrecorded::add(data_dir, board, Path::new(&root), files)
                .map_err(|error| error.to_string())
        });
    if let Err(error) = added {
        shared.log.line(&format!(
            "board {board}: the files to record were not kept: {error}"
        ));
    }
}

/// The files of the board's root that wait for Record, and why they cannot be committed now.
fn unrecorded_of(
    shared: &Shared,
    board: &str,
) -> Result<(PathBuf, TaskUnrecordedResult), RpcError> {
    let failed = |message: String| RpcError::new(code::INTERNAL_ERROR, message);
    let root = PathBuf::from(board_root(shared, board)?);
    let files = crate::unrecorded::dirty(data_dir(shared)?, board, &root)
        .map_err(|error| failed(error.to_string()))?;
    let waits = root_busy(&shared.git_env, &root)
        .map_err(|error| failed(error.to_string()))?
        .map(|what| {
            format!("{what} is in progress in your checkout. Finish or abort it, then record.")
        });
    Ok((root, TaskUnrecordedResult { files, waits }))
}

fn task_unrecorded(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskUnrecordedParams = read_params("task.unrecorded", params)?;
    let (_, result) = unrecorded_of(shared, &params.board)?;
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `task.record`: commits the listed files that still wait, under the line lock. Nothing else is committed, also
/// when the list names it.
fn task_record(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskRecordParams = read_params("task.record", params)?;
    refuse_agent(session, "record task edits")?;
    let (root, waiting) = unrecorded_of(shared, &params.board)?;
    if let Some(reason) = waiting.waits {
        return Err(RpcError::new(code::UNAVAILABLE, reason));
    }
    let files: Vec<String> = waiting
        .files
        .into_iter()
        .filter(|file| params.files.contains(file))
        .collect();
    if files.is_empty() {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            "none of these files waits to be recorded",
        ));
    }
    let message = match files.as_slice() {
        [one] => format!("Record {one}"),
        many => format!("Record {} task files", many.len()),
    };
    let _watch_guard = shared.desk_mutation_gate.enter(&root);
    let commit = record_touched(&root, None, &files, &message)
        .map_err(|error| RpcError::new(code::INTERNAL_ERROR, error.to_string()))?;
    shared.note_own_commit(&root, &commit);
    drop(_watch_guard);
    Ok(serde_json::to_value(TaskRecordResult { commit }).expect("a result is JSON"))
}

/// Commits the files of a task write made at a root with a live root-started phase (0.4; revision 22),
/// so no uncommitted Collide edit is left for the agent's `git add` or merge to sweep up.
fn commit_root_write(shared: &Shared, checkout: &Path, result: &ApplyResult, op: &str) {
    if let ApplyResult::Ok { files, .. } = result
        && !files.is_empty()
    {
        let _watch_guard = shared.desk_mutation_gate.enter(checkout);
        let message = format!("Apply `{op}`");
        match record_touched(checkout, None, files, &message) {
            Ok(commit) => shared.note_own_commit(checkout, &commit),
            Err(error) => shared
                .log
                .line(&format!("`{message}` was not committed: {error}")),
        }
    }
}

/// Commits exactly the files an `ok` write reported. A failure is logged and the files are left written: the write
/// is made, so there is nothing to ask for again.
fn commit_write(shared: &Shared, checkout: &Path, result: &ApplyResult, commit: &LineCommit) {
    if let ApplyResult::Ok { files, .. } = result
        && !files.is_empty()
    {
        let _watch_guard = shared.desk_mutation_gate.enter(checkout);
        match record_touched(checkout, Some(&commit.line), files, &commit.message) {
            Ok(hash) => shared.note_own_commit(checkout, &hash),
            Err(error) => shared
                .log
                .line(&format!("`{}` was not committed: {error}", commit.message)),
        }
    }
}

/// A workflow's write to a line root that records itself (0.4): the write and its commit are one step under the line
/// lock. When `enqueue_if_busy` is true, a busy root keeps both in the Queue; otherwise it refuses without queueing.
/// A root off its line is not written.
fn write_and_commit(
    shared: &Shared,
    board: &str,
    actor: Actor,
    source: &Source,
    apply: &ApplyParams,
    commit: LineCommit,
    enqueue_if_busy: bool,
) -> Result<(), String> {
    let checkout = write_guard::canonical(Path::new(apply.checkout.as_deref().unwrap_or_default()));
    shared.guard.hold(&checkout, || {
        drain_checkout(shared, &checkout);
        if let Some(reason) = shared.guard.blocked(&checkout)? {
            if !enqueue_if_busy {
                return Err(format!("{reason}; finish or abort it, then try again"));
            }
            let write = QueuedWrite {
                board: board.to_string(),
                source: source.name().to_string(),
                apply: apply.clone(),
                checkout: checkout.clone(),
                actor,
                commit: Some(commit),
            };
            shared.guard.enqueue(&write, &reason)?;
            return Err(format!(
                "{reason}; the write and its commit wait in the Queue"
            ));
        }
        check_ref(&checkout, &commit.line).map_err(|error| error.to_string())?;
        let _watch_guard = shared.desk_mutation_gate.enter(&checkout);
        let result = apply_and_record(shared, board, actor, source, apply)
            .map_err(|error| source_failed(error).message)?;
        commit_write(shared, &checkout, &result, &commit);
        match settled(&result) {
            Applied::Done => Ok(()),
            Applied::Problem(message) => Err(message),
        }
    })
}

/// How a stored write ended, from the source's answer to it, in Collide's words.
fn settled(result: &ApplyResult) -> Applied {
    match result {
        ApplyResult::Ok { .. } => Applied::Done,
        ApplyResult::Conflict { current } => Applied::Problem(format!(
            "{} changed since this write was asked for; it is now {}. Read it and ask again",
            current.key, current.state.status
        )),
        ApplyResult::Refused { message } => Applied::Problem(message.clone()),
    }
}

/// The corpus services of the daemon's boards. Their threads hold the daemon weakly: a daemon that is dropped ends
/// them.
fn make_corpora(
    shared: &Arc<Shared>,
    workspaces_dir: Option<PathBuf>,
    recheck: Duration,
) -> Corpora {
    let weak = Arc::downgrade(shared);
    let phases = shared.phases.clone();
    let log = shared.log.clone();
    let clocks = shared.clocks.clone();
    let told = weak.clone();
    // One notice at a time, so the sizes in the notices are in the order of the changes.
    let in_order = Mutex::new(());
    Corpora::new(CorporaConfig {
        sources: shared.sources.clone(),
        store: shared.store.clone(),
        git_env: shared.git_env.clone(),
        workspaces_dir: workspaces_dir
            .unwrap_or_else(|| shared.paths.runs_dir.with_file_name("workspaces")),
        tools: {
            let weak = weak.clone();
            Arc::new(move || {
                weak.upgrade()
                    .map(|shared| tools_path(&shared))
                    .unwrap_or_default()
            })
        },
        record: {
            let log = log.clone();
            Arc::new(move |body| {
                let actor = Actor {
                    kind: collide_core::change::ActorKind::Workflow,
                    run: None,
                    phase: None,
                };
                if let Err(error) = phases.append_event(actor, body) {
                    log.line(&format!("a corpus event was not recorded: {error}"));
                }
            })
        },
        log: {
            let log = log.clone();
            Arc::new(move |text: &str| log.line(text))
        },
        stopping: Arc::new(move || weak.upgrade().is_none_or(|shared| shared.stopping())),
        recheck,
        leaving: shared.file_runs.leaving(),
        now_ms: Arc::new(move || clocks.read(Clock::Wall).nanos / 1_000_000),
        checks_changed: Arc::new(move |_board: &str, added: &[String], removed: &[String]| {
            let Some(shared) = told.upgrade() else {
                return;
            };
            let _order = in_order.lock().unwrap_or_else(|e| e.into_inner());
            // The size is the Queue's as `queue.list` with no params gives it.
            shared.hub.publish_queue(QueueChanged {
                count: queue_item_count(&shared),
                added: added.to_vec(),
                removed: removed.to_vec(),
            });
        }),
    })
}

fn spawn_named(name: &str, body: impl FnOnce() + Send + 'static) -> io::Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name(name.to_string())
        .spawn(body)
}

/// Opens the store. One that cannot be read has been moved aside by [`Store::open`], so it is opened again for the
/// fresh one and the move is the health the daemon reports. Any other failure ends the start.
fn open_store(
    paths: &DaemonPaths,
    log: &DaemonLog,
    warnings: &mut Vec<String>,
) -> Result<(Store, StoreHealth), SocketError> {
    match Store::open(&paths.store_dir) {
        Ok(store) => Ok((store, StoreHealth::Ok {})),
        Err(StoreError::Quarantined { moved_to, reason }) => {
            let text = format!(
                "the store could not be read ({reason}); it was moved to {}, and a new store was made",
                moved_to.display()
            );
            log.line(&text);
            warnings.push(text);
            let store = Store::open(&paths.store_dir).map_err(SocketError::Store)?;
            Ok((
                store,
                StoreHealth::Quarantined {
                    moved_to: moved_to.display().to_string(),
                    reason,
                },
            ))
        }
        Err(error) => {
            log.line(&format!("cannot start: {error}"));
            Err(SocketError::Store(error))
        }
    }
}

/// The CLI's token: the one in the token file when there is a file (after the mode check), and a new one, written
/// with mode `0600`, at the first start. A token that is empty is refused, since it would match an empty one.
fn load_or_make_token(path: &Path) -> Result<String, SocketError> {
    let existing = match std::fs::symlink_metadata(path) {
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(source) => {
            return Err(SocketError::Io {
                context: format!("could not look at the token file {}", path.display()),
                source,
            });
        }
    };
    if !existing {
        // The directory is the socket's, made by the launcher or by [`bind_socket`]'s check; make it here too, so a
        // daemon started by hand finds it.
        if let Some(dir) = path.parent() {
            auth::check_socket_dir(&StdFs, auth::daemon_uid(), dir)?;
        }
        match auth::create_token_file(path, &auth::mint_token()?) {
            Ok(()) => {}
            Err(SocketError::Io { source, .. })
                if source.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    let text = auth::read_token_file(path)?;
    let token = text.trim().to_string();
    if token.is_empty() {
        return Err(SocketError::Io {
            context: format!("the token file {} is empty", path.display()),
            source: io::Error::from(io::ErrorKind::InvalidData),
        });
    }
    Ok(token)
}

/// Checks the socket's path and directory ([`crate::auth::prepare_daemon_socket`]), and binds it. A file left by a
/// daemon that died is removed; a socket that answers is another daemon's and is not taken
/// ([`SocketError::AlreadyRunning`]).
pub fn bind_socket(paths: &DaemonPaths) -> Result<UnixListener, SocketError> {
    auth::prepare_daemon_socket(&StdFs, auth::daemon_uid(), paths)?;
    let io_error = |context: String| move |source| SocketError::Io { context, source };
    match std::fs::symlink_metadata(&paths.socket) {
        Ok(meta) if crate::os::fs::is_socket(&meta) => {
            if UnixStream::connect(&paths.socket).is_ok() {
                return Err(SocketError::AlreadyRunning {
                    socket: paths.socket.clone(),
                });
            }
            std::fs::remove_file(&paths.socket).map_err(io_error(format!(
                "could not remove the stale socket {}",
                paths.socket.display()
            )))?;
        }
        Ok(_) => {
            return Err(SocketError::Io {
                context: format!(
                    "{} is there and is not a socket, so it was not replaced",
                    paths.socket.display()
                ),
                source: io::Error::from(io::ErrorKind::AlreadyExists),
            });
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(SocketError::Io {
                context: format!("could not look at {}", paths.socket.display()),
                source,
            });
        }
    }
    let listener = UnixListener::bind(&paths.socket).map_err(io_error(format!(
        "could not bind the socket {}",
        paths.socket.display()
    )))?;
    // The directory is `0700` already; the socket file is made private as well.
    crate::os::fs::set_mode(&paths.socket, 0o600).map_err(io_error(format!(
        "could not set the mode of the socket {}",
        paths.socket.display()
    )))?;
    listener.set_nonblocking(true).map_err(io_error(
        "could not make the listener non-blocking".to_string(),
    ))?;
    Ok(listener)
}

/// Accepts until the daemon stops, a thread for each connection, and removes the socket at the end.
fn accept_loop(shared: &Arc<Shared>, listener: &UnixListener) {
    while !shared.stopping() {
        if !wait_for_connection(listener, STOP_CHECK) {
            continue;
        }
        match listener.accept() {
            Ok((stream, _)) => admit_connection(shared, stream, None),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) => {
                shared.log.line(&format!("accept failed: {e}"));
                std::thread::sleep(STOP_CHECK);
            }
        }
    }
    let _ = std::fs::remove_file(&shared.paths.socket);
    shared.log.line("daemon stopped");
}

/// Takes the calls of the live runs' commands until the daemon stops (`crate::run_mailbox`).
#[cfg(target_os = "linux")]
fn mailbox_loop(shared: &Arc<Shared>) {
    const LOOK: Duration = Duration::from_millis(50);
    let mut boxes = crate::run_mailbox::Mailboxes::new(shared.paths.runs_dir.clone());
    while !shared.stopping() {
        for (run, stream) in boxes.take() {
            admit_connection(shared, stream, Some(run));
        }
        std::thread::sleep(LOOK);
    }
}

/// Serves `stream` on a thread of its own. `run` is the run whose temp folder it came through, if it did.
fn admit_connection(shared: &Arc<Shared>, stream: UnixStream, run: Option<String>) {
    if shared.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
        shared.connections.fetch_sub(1, Ordering::SeqCst);
        shared.log.line(&format!(
            "a connection was refused: {MAX_CONNECTIONS} are open"
        ));
        return;
    }
    let serving = shared.clone();
    let started = spawn_named("collide-connection", move || {
        serve_connection(&serving, stream, run);
        serving.connections.fetch_sub(1, Ordering::SeqCst);
    });
    if let Err(e) = started {
        shared.connections.fetch_sub(1, Ordering::SeqCst);
        shared
            .log
            .line(&format!("could not start a connection's thread: {e}"));
    }
}

// ---- one connection ---------------------------------------------------------------------------------------------

/// What reading one line found.
enum Line {
    Text(String),
    /// The bytes were not UTF-8.
    NotText,
    /// More than [`MAX_MESSAGE_BYTES`] and no end of line.
    TooLong,
    Closed,
    Stopping,
    /// The deadline passed.
    TimedOut,
}

/// Reads newline-ended lines from a socket with a read timeout, keeping a partial line across timeouts and never
/// holding more than one message.
struct LineReader {
    reader: BufReader<UnixStream>,
    buf: Vec<u8>,
}

impl LineReader {
    fn next(&mut self, stopping: impl Fn() -> bool, deadline: Option<Instant>) -> io::Result<Line> {
        loop {
            let room = (MAX_MESSAGE_BYTES + 2).saturating_sub(self.buf.len()) as u64;
            match (&mut self.reader)
                .take(room)
                .read_until(b'\n', &mut self.buf)
            {
                Ok(0) => return Ok(Line::Closed),
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    if stopping() {
                        return Ok(Line::Stopping);
                    }
                    if deadline.is_some_and(|d| Instant::now() >= d) {
                        return Ok(Line::TimedOut);
                    }
                    continue;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
            if self.buf.last() == Some(&b'\n') {
                self.buf.pop();
                if self.buf.last() == Some(&b'\r') {
                    self.buf.pop();
                }
                let bytes = std::mem::take(&mut self.buf);
                return Ok(match String::from_utf8(bytes) {
                    Ok(text) => Line::Text(text),
                    Err(_) => Line::NotText,
                });
            }
            if self.buf.len() > MAX_MESSAGE_BYTES {
                self.buf = Vec::new();
                return Ok(Line::TooLong);
            }
            // EOF in the middle of a line, or a read that stopped for another reason: the next read says which.
        }
    }
}

fn send(stream: &mut UnixStream, response: &Response) -> io::Result<()> {
    stream.write_all(encode_line(response).as_bytes())
}

fn too_long() -> Response {
    Response::failure(
        None,
        RpcError::new(
            code::INVALID_REQUEST,
            format!("the message is over the {MAX_MESSAGE_BYTES}-byte limit"),
        ),
    )
}

fn not_text() -> Response {
    Response::failure(
        None,
        RpcError::new(code::PARSE_ERROR, "not JSON: the line is not UTF-8 text"),
    )
}

/// After an answer that ends a connection with bytes still coming, reads and drops them for a moment, so that the
/// answer reaches the client before the close.
fn drain_then_close(stream: &mut UnixStream) {
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(STOP_CHECK));
    let until = Instant::now() + DRAIN_WAIT;
    let mut sink = [0u8; 65536];
    while Instant::now() < until {
        match stream.read(&mut sink) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
    }
}

/// Logs why [`auth::admit`] turned a connection away. A peer that closed before it was read asked for nothing, so it
/// is not logged; every other refusal is.
fn log_refusal(log: &DaemonLog, refused: &SocketError) {
    if matches!(refused, SocketError::PeerClosed) {
        return;
    }
    log.line(&format!("a connection was refused: {refused}"));
}

fn serve_connection(shared: &Shared, mut stream: UnixStream, through_run: Option<String>) {
    // The peer of a call through a run's folder is this process, which copies it.
    let pid = match through_run {
        Some(_) => None,
        None => crate::sysproc::peer_pid(&stream).ok(),
    };
    let admitted = match &through_run {
        Some(run) => Ok(Admitted::of_run(run.clone())),
        None => auth::admit(
            shared.uid,
            &UnixPeer { stream: &stream },
            shared.tree.as_ref(),
        ),
    };
    let admitted = match admitted {
        Ok(admitted) => admitted,
        Err(refused) => {
            log_refusal(&shared.log, &refused);
            return;
        }
    };
    let configured = stream
        .set_nonblocking(false)
        .and_then(|()| stream.set_read_timeout(Some(STOP_CHECK)))
        .and_then(|()| stream.set_write_timeout(Some(WRITE_WAIT)));
    let reader = match configured.and_then(|()| stream.try_clone()) {
        Ok(clone) => clone,
        Err(e) => {
            shared
                .log
                .line(&format!("a connection could not be set up: {e}"));
            return;
        }
    };
    let mut lines = LineReader {
        reader: BufReader::new(reader),
        buf: Vec::new(),
    };
    let Some(session) = handshake(shared, &mut lines, &mut stream, admitted, pid) else {
        return;
    };
    // Another run's token does not make it that run.
    if let Some(run) = &through_run
        && !matches!(session.caller(), Caller::RunAgent { run: signed_in } if signed_in == run)
    {
        shared.log.line(&format!(
            "a call from run {run} signed in as {:?} and was closed",
            session.caller()
        ));
        return;
    }
    shared.log.line(&format!(
        "pid {} connected as {:?}",
        pid.map_or("?".to_string(), |p| p.to_string()),
        session.caller()
    ));
    let conn = Arc::new(Conn {
        id: shared.next_connection.fetch_add(1, Ordering::SeqCst),
        writer: Mutex::new(stream),
    });
    converse(shared, &mut lines, &conn, &session);
    shared.hub.remove(conn.id);
    // The connection rule (0.2): an ask lives as long as the connection that started it.
    shared.asks.cancel_connection(conn.id);
    shared.optimizes.cancel_connection(conn.id);
    // A view of a terminal lives as long too. The session goes on in its shim.
    shared.terminals.close_connection(conn.id);
}

/// The first request: it must be `initialize`, with the token and then the version right. Anything else is answered
/// once and the connection is closed. Returns the session when it passed.
fn handshake(
    shared: &Shared,
    lines: &mut LineReader,
    stream: &mut UnixStream,
    admitted: Admitted,
    pid: Option<u32>,
) -> Option<Session> {
    let deadline = Instant::now() + shared.handshake_wait;
    let line = match lines.next(|| shared.stopping(), Some(deadline)) {
        Ok(Line::Text(line)) => line,
        Ok(Line::NotText) => {
            let _ = send(stream, &not_text());
            return None;
        }
        Ok(Line::TooLong) => {
            let _ = send(stream, &too_long());
            drain_then_close(stream);
            return None;
        }
        Ok(Line::TimedOut) => {
            shared.log.line(&format!(
                "a connection from pid {} said nothing for {} s and was closed",
                pid.map_or("?".to_string(), |p| p.to_string()),
                shared.handshake_wait.as_secs_f64()
            ));
            return None;
        }
        // A probe connects and leaves, or the daemon is stopping.
        Ok(Line::Closed | Line::Stopping) | Err(_) => return None,
    };
    let request = match parse_request(&line) {
        Ok(request) => request,
        Err(response) => {
            let _ = send(stream, &response);
            return None;
        }
    };
    let refuse = |stream: &mut UnixStream, error: RpcError| {
        shared.log.line(&format!(
            "initialize from pid {} refused: {}",
            pid.map_or("?".to_string(), |p| p.to_string()),
            error.message
        ));
        let _ = send(stream, &Response::failure(Some(request.id.clone()), error));
    };
    let params = match route(false, &request) {
        Ok(Routed::Initialize(params)) => params,
        Ok(Routed::Call(_)) => unreachable!("route(false, ..) never routes a call"),
        Err(error) => {
            refuse(stream, error);
            return None;
        }
    };
    let runs_dir = &shared.paths.runs_dir;
    match admitted.initialize_with_runs(|| params, &shared.token, &|token| {
        run_token::run_of_token(runs_dir, token)
    }) {
        Ok(session) => {
            let result = OwnerInitializeResult {
                protocol: OWNER_PROTOCOL,
                daemon_version: env!("CARGO_PKG_VERSION").to_string(),
                actor: session.actor(),
            };
            let value = serde_json::to_value(&result).expect("a result is JSON");
            send(stream, &Response::success(request.id, value)).ok()?;
            Some(session)
        }
        Err(error) => {
            refuse(stream, error);
            None
        }
    }
}

/// A connection after its handshake. Everything written to the socket goes through `writer`, so an answer and the
/// notices of a subscription never mix inside a line.
struct Conn {
    id: u64,
    writer: Mutex<UnixStream>,
}

impl Conn {
    fn stream(&self) -> MutexGuard<'_, UnixStream> {
        self.writer.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn send(&self, response: &Response) -> io::Result<()> {
        send(&mut self.stream(), response)
    }

    /// Writes a notice of a subscription, unless the subscription was cancelled. The flag is read with the lock held:
    /// a subscription that is replaced writes nothing after the answer of the one that replaced it. A failed write
    /// has left half a line, so the connection is closed.
    fn send_notice(&self, cancelled: &AtomicBool, notice: &Notice) -> bool {
        let mut stream = self.stream();
        if cancelled.load(Ordering::SeqCst) {
            return false;
        }
        let line = encode_line(&notice.to_notification());
        if stream.write_all(line.as_bytes()).is_err() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
            return false;
        }
        true
    }

    /// Writes one line of an ask's notice. A failed write has left half a line, so the connection is closed.
    fn send_raw(&self, line: &str) -> bool {
        let mut stream = self.stream();
        if stream.write_all(line.as_bytes()).is_err() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
            return false;
        }
        true
    }

    /// Ends what the daemon writes to the connection, after the notices already written: the client reads those,
    /// then the end of the stream. What the client writes is still read, until it closes.
    fn close(&self, cancelled: &AtomicBool) {
        let stream = self.stream();
        if !cancelled.load(Ordering::SeqCst) {
            let _ = stream.shutdown(std::net::Shutdown::Write);
        }
    }
}

/// What a subscription sends after its answer: the events the client asked for, then the live ones. A live event whose
/// `seq` is at or below `floor` was in the replay or came before the answer, and is not sent again.
struct Pump {
    subscription: Subscription,
    replay: Vec<Event>,
    floor: u64,
}

/// The requests after `initialize`, until the client closes or the daemon stops.
fn converse(shared: &Shared, lines: &mut LineReader, conn: &Arc<Conn>, session: &Session) {
    loop {
        let line = match lines.next(|| shared.stopping(), None) {
            Ok(Line::Text(line)) => line,
            Ok(Line::NotText) => {
                if conn.send(&not_text()).is_err() {
                    return;
                }
                continue;
            }
            Ok(Line::TooLong) => {
                let _ = conn.send(&too_long());
                drain_then_close(&mut conn.stream());
                return;
            }
            Ok(Line::Closed | Line::Stopping | Line::TimedOut) | Err(_) => return,
        };
        let (response, After { pump, ask, view }) = match parse_request(&line) {
            Err(response) => (response, After::default()),
            Ok(request) => answer(shared, conn, session, request),
        };
        if conn.send(&response).is_err() {
            return;
        }
        // The answer is written: the replay and the live events come after it.
        if let Some(pump) = pump {
            start_pump(shared, conn, pump);
        }
        // So are an ask's events.
        if let Some(ask) = ask
            && let Err(error) = ask.run()
        {
            shared
                .log
                .line(&format!("an ask's thread was not started: {error}"));
        }
        // And a terminal's output, which goes on from the replay in the answer.
        if let Some(view) = view {
            follow_terminal(shared, conn, view);
        }
    }
}

/// What a request starts once its answer is written.
#[derive(Default)]
struct After {
    pump: Option<Pump>,
    ask: Option<PendingAsk>,
    view: Option<Opened>,
}

fn answer(
    shared: &Shared,
    conn: &Arc<Conn>,
    session: &Session,
    request: Request,
) -> (Response, After) {
    let id = request.id.clone();
    let mut after = After::default();
    // `ask.start` and `ask.cancel` are not in the owner protocol's method list ([`collide_core::ask`]).
    let result = match AskMethod::from_name(&request.method) {
        Some(AskMethod::Start) => {
            ask_start(shared, conn, session, &request.params).map(|(value, pending)| {
                after.ask = Some(pending);
                value
            })
        }
        Some(AskMethod::Cancel) => ask_cancel(shared, session, &request.params),
        Some(AskMethod::Test) => ask_test(shared, conn, session, &request.params),
        Some(AskMethod::Usage) => ask_usage(shared, session, &request.params),
        None => route_owner(shared, conn, session, &request, &mut after),
    };
    let response = match result {
        Ok(value) => Response::success(id, value),
        Err(error) => Response::failure(Some(id), error),
    };
    (response, after)
}

fn route_owner(
    shared: &Shared,
    conn: &Conn,
    session: &Session,
    request: &Request,
    after: &mut After,
) -> Result<serde_json::Value, RpcError> {
    match route(true, request) {
        Err(error) => Err(error),
        Ok(Routed::Initialize(_)) => unreachable!("route(true, ..) refuses a second initialize"),
        Ok(Routed::Call(Method::DaemonSubscribe)) => subscribe(shared, conn.id, &request.params)
            .map(|(value, started)| {
                after.pump = Some(started);
                value
            }),
        Ok(Routed::Call(Method::RunTakeOver)) => {
            run_take_over(shared, conn.id, session, &request.params).map(|(value, opened)| {
                after.view = Some(opened);
                value
            })
        }
        Ok(Routed::Call(Method::PlanOpen)) => {
            refuse_agent(session, "open a planning session")?;
            plan_open(shared, session, &request.params)
        }
        Ok(Routed::Call(Method::DeskOpen)) => {
            refuse_agent(session, "open the Desk")?;
            desk_open(shared, session, &request.params)
        }
        Ok(Routed::Call(Method::DeskSync)) => desk_sync(shared, session, &request.params),
        Ok(Routed::Call(Method::DeskScreenRead)) => desk_screen(shared, session, &request.params),
        Ok(Routed::Call(Method::DeskFocusSet)) => desk_focus(shared, session, &request.params),
        Ok(Routed::Call(Method::RunOptimize)) => {
            run_optimize(shared, conn.id, session, &request.params)
        }
        Ok(Routed::Call(Method::RunOptimizeCancel)) => {
            run_optimize_cancel(shared, session, &request.params)
        }
        Ok(Routed::Call(Method::RunTerminalInput)) => {
            refuse_agent(session, "type in a terminal")?;
            let params: RunTerminalInputParams =
                read_params("run.terminal_input", &request.params)?;
            told(
                shared
                    .terminals
                    .input(conn.id, &params.terminal, &params.data),
            )
        }
        Ok(Routed::Call(Method::RunTerminalResize)) => {
            refuse_agent(session, "resize a terminal")?;
            let params: RunTerminalResizeParams =
                read_params("run.terminal_resize", &request.params)?;
            check_size(params.cols, params.rows)?;
            told(
                shared
                    .terminals
                    .resize(conn.id, &params.terminal, params.cols, params.rows),
            )
        }
        Ok(Routed::Call(Method::RunDetach)) => {
            refuse_agent(session, "close a terminal's view")?;
            let params: RunDetachParams = read_params("run.detach", &request.params)?;
            told(shared.terminals.detach(conn.id, &params.terminal))
        }
        Ok(Routed::Call(Method::RunEndTakeOver)) => {
            run_end_take_over(shared, session, &request.params)
        }
        Ok(Routed::Call(method)) => call(shared, session, method, &request.params),
    }
}

/// `run.take_over`: opens a view, on this connection, of a session that already runs in a terminal (ts-0408-gp),
/// or switches a running headless phase into an interactive PTY terminal in the same session (ts-0410-tx).
fn run_take_over(
    shared: &Shared,
    connection: u64,
    session: &Session,
    params: &serde_json::Value,
) -> Result<(serde_json::Value, Opened), RpcError> {
    let params: RunTakeOverParams = read_params("run.take_over", params)?;
    refuse_agent(session, "open a terminal")?;
    if session.defaults() {
        return Err(refused_in_defaults("run.take_over"));
    }
    check_size(params.cols, params.rows)?;
    let key = PhaseKey::new(&params.run, &params.phase)
        .map_err(|error| RpcError::new(code::INVALID_PARAMS, error.to_string()))?;
    let named = format!("phase {} of run {}", params.phase, params.run);
    match shared.phases.state(&key) {
        None => {
            return Err(RpcError::new(
                code::NOT_FOUND,
                format!("the daemon has no {named}"),
            ));
        }
        Some(PhaseState::Running {}) => {}
        Some(_) => {
            return Err(RpcError::new(
                code::CONFLICT,
                format!("{named} is not running, so it has no terminal to open"),
            ));
        }
    }
    let socket = shared.phases.socket(&key);
    let opened = match shared
        .terminals
        .open(connection, &socket, params.cols, params.rows)
    {
        Ok(opened) => opened,
        Err(TerminalError::Refused(_))
            if !shared.phases.is_pty(&key) && shared.file_runs.has_run(&params.run) =>
        {
            shared
                .file_runs
                .take_over(
                    &shared.phases,
                    &params.run,
                    &params.phase,
                    params.cols,
                    params.rows,
                )
                .map_err(|why| RpcError::new(code::CONFLICT, format!("{named}: {why}")))?;
            shared
                .terminals
                .open(connection, &socket, params.cols, params.rows)
                .map_err(|error| match error {
                    TerminalError::Refused(why) => {
                        RpcError::new(code::CONFLICT, format!("{named}: {why}"))
                    }
                    other => terminal_failed(other),
                })?
        }
        Err(TerminalError::Refused(why)) => {
            return Err(RpcError::new(code::CONFLICT, format!("{named}: {why}")));
        }
        Err(other) => return Err(terminal_failed(other)),
    };
    let is_take_over = shared.phases.is_take_over(&key);
    let result = RunTakeOverResult {
        terminal: opened.terminal.clone(),
        session_id: session_id_of(shared, &params.run, &params.phase),
        replay: opened.replay.clone(),
        notice: is_take_over.then(|| crate::phases::TAKE_OVER_NOTICE.to_string()),
    };
    Ok((
        serde_json::to_value(result).expect("a result is JSON"),
        opened,
    ))
}

/// `run.end_take_over` (ts-0410-tx): ends a running terminal phase as `ended`, so its gates run as usual.
fn run_end_take_over(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunEndTakeOverParams = read_params("run.end_take_over", params)?;
    refuse_agent(session, "end a take-over")?;
    if session.defaults() {
        return Err(refused_in_defaults("run.end_take_over"));
    }
    let key = PhaseKey::new(&params.run, &params.phase)
        .map_err(|error| RpcError::new(code::INVALID_PARAMS, error.to_string()))?;
    let named = format!("phase {} of run {}", params.phase, params.run);
    match shared.phases.state(&key) {
        None => {
            return Err(RpcError::new(
                code::NOT_FOUND,
                format!("the daemon has no {named}"),
            ));
        }
        Some(PhaseState::Running {}) => {}
        Some(_) => {
            return Err(RpcError::new(
                code::CONFLICT,
                format!("{named} is not running"),
            ));
        }
    }
    shared
        .phases
        .end_take_over(&key)
        .map_err(|why| RpcError::new(code::CONFLICT, format!("{named}: {why}")))?;
    Ok(serde_json::to_value(Ack {}).expect("an Ack is JSON"))
}

/// `desk.open` (ts-0459-nj): the board's Desk, started when none runs. `run.take_over` then shows its terminal.
fn desk_open(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: DeskOpenParams = read_params("desk.open", params)?;
    if session.defaults() {
        return Err(refused_in_defaults("desk.open"));
    }
    let root = std::path::PathBuf::from(board_root(shared, &params.board)?);
    let ask = ask_host(shared, std::path::PathBuf::new());
    let home = ask.home.clone();
    let host = DeskHost {
        phases: ask.phases,
        desks: shared.desks.clone(),
        base: ask.base,
        home: ask.home,
        runs_dir: shared.paths.runs_dir.clone(),
        collide: shared.collide_exe.clone(),
        log: ask.log,
    };
    let opened = crate::desk::open(&host, &params.board, &root)
        .map_err(|why| RpcError::new(code::UNAVAILABLE, why))?;
    shared.start_desk_watch(
        &params.board,
        &root,
        home.as_deref(),
        &opened.session_id,
        &opened.key,
    );
    let result = DeskOpenResult {
        run: opened.key.run,
        phase: opened.key.phase,
        session_id: opened.session_id,
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// The most tasks a focus names, and the most bytes of one of its strings.
const DESK_TASKS: usize = 2000;
const DESK_TEXT: usize = 500;

/// `desk.sync` (ts-0498-hb): the window's alone, since what it says is what the person shares.
fn desk_sync(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("desk.sync"));
    }
    if !matches!(session.caller(), Caller::App) {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            "only the Collide window says what is on screen",
        ));
    }
    let params: DeskSyncParams = read_params("desk.sync", params)?;
    let _ = board_root(shared, &params.board)?;
    // The screen's tasks are not capped: the board shows as many as it has, and the frame limit bounds the message.
    let mut views = shared.desk_views.lock().unwrap_or_else(|e| e.into_inner());
    let view = views.entry(params.board).or_default();
    let result = DeskSyncResult {
        focus: view.sync(params.screen, Instant::now()),
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `desk.plan` (ts-0433-fz): the planning session of a proposal, started when none runs.
fn plan_open(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: PlanOpenParams = read_params("desk.plan", params)?;
    if session.defaults() {
        return Err(refused_in_defaults("desk.plan"));
    }
    let root = std::path::PathBuf::from(board_root(shared, &params.board)?);
    let ask = ask_host(shared, std::path::PathBuf::new());
    let host = DeskHost {
        phases: ask.phases,
        desks: shared.desks.clone(),
        base: ask.base,
        home: ask.home,
        runs_dir: shared.paths.runs_dir.clone(),
        collide: shared.collide_exe.clone(),
        log: ask.log,
    };
    let opened = crate::desk::open_plan(
        &host,
        &params.board,
        &root,
        &params.proposal,
        params.words.as_deref(),
        params.agent.as_deref(),
    )
    .map_err(|why| RpcError::new(code::UNAVAILABLE, why))?;
    let result = DeskOpenResult {
        run: opened.key.run,
        phase: opened.key.phase,
        session_id: opened.session_id,
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// Refuses all but the Desk and the window: no run's agent sees or moves the window (0.9).
fn desk_only(session: &Session, what: &str) -> Result<(), RpcError> {
    match session.caller() {
        Caller::Desk | Caller::App => Ok(()),
        _ => Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("only the Desk may {what}"),
        )),
    }
}

/// `desk.screen` (ts-0498-hb).
fn desk_screen(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    desk_only(session, "read the screen")?;
    let params: DeskScreenParams = read_params("desk.screen", params)?;
    let views = shared.desk_views.lock().unwrap_or_else(|e| e.into_inner());
    let result = DeskScreenResult {
        screen: views
            .get(&params.board)
            .filter(|view| view.is_open(Instant::now()))
            .and_then(|view| view.screen.clone()),
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `desk.focus` (ts-0498-hb): kept until the window takes it; a later one replaces it.
fn desk_focus(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    desk_only(session, "focus the window")?;
    let params: DeskFocusParams = read_params("desk.focus", params)?;
    let _ = board_root(shared, &params.board)?;
    let focus = &params.focus;
    let long = |text: &str| text.len() > DESK_TEXT;
    if focus.entries.len() > DESK_TASKS
        || long(&focus.label)
        || focus
            .entries
            .iter()
            .any(|e| long(&e.key) || long(&e.reason))
    {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            "the focus is too large",
        ));
    }
    let mut views = shared.desk_views.lock().unwrap_or_else(|e| e.into_inner());
    let Some(view) = views
        .get_mut(&params.board)
        .filter(|view| view.is_open(Instant::now()))
    else {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "no Collide window shows this board",
        ));
    };
    view.focus = Some(params.focus);
    Ok(serde_json::to_value(Ack {}).expect("an Ack is JSON"))
}
/// The agent session of the phase's last round, empty while none is bound.
fn session_id_of(shared: &Shared, run: &str, phase: &str) -> String {
    if let Some(id) = shared.file_runs.session_id_of(run, phase) {
        return id;
    }
    let row = shared.store.run(run).ok().flatten();
    row.and_then(|row| summary_of(shared, &row).ok())
        .and_then(|(summary, _)| {
            let of_phase = summary.phases.into_iter().rfind(|p| p.name == phase)?;
            of_phase.instances.into_iter().find_map(|i| i.session_id)
        })
        .unwrap_or_default()
}

fn check_size(cols: u16, rows: u16) -> Result<(), RpcError> {
    if cols == 0 || rows == 0 {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            "a terminal has at least one column and one row",
        ));
    }
    Ok(())
}

fn told(result: Result<(), TerminalError>) -> Result<serde_json::Value, RpcError> {
    result
        .map(|()| serde_json::to_value(Ack {}).expect("an Ack is JSON"))
        .map_err(terminal_failed)
}

fn terminal_failed(error: TerminalError) -> RpcError {
    match error {
        TerminalError::Refused(why) => RpcError::new(code::CONFLICT, why),
        TerminalError::NotOpen(terminal) => RpcError::new(
            code::NOT_FOUND,
            format!("this connection has no terminal {terminal:?} open"),
        ),
        TerminalError::NotBase64 => {
            RpcError::new(code::INVALID_PARAMS, "what was typed is not base64")
        }
        TerminalError::Gone(why) => {
            RpcError::new(code::UNAVAILABLE, format!("the terminal is gone: {why}"))
        }
    }
}

/// Starts the thread that writes a terminal's output to the connection that opened its view.
fn follow_terminal(shared: &Shared, conn: &Arc<Conn>, opened: Opened) {
    let (terminals, writing) = (shared.terminals.clone(), conn.clone());
    let name = opened.terminal.clone();
    let started = spawn_named("collide-terminal", move || {
        terminals.follow(opened, |closed, output| {
            writing.send_notice(closed, &Notice::RunTerminalOutput(output))
        });
    });
    if let Err(e) = started {
        shared
            .log
            .line(&format!("could not start a terminal's thread: {e}"));
        let _ = shared.terminals.detach(conn.id, &name);
    }
}

/// An ask's notices, written to the connection that started it, under the same lock as its answers.
struct ConnSink(Arc<Conn>);

impl AskSink for ConnSink {
    fn send(&self, notice: &AskNotice) -> bool {
        self.0.send_raw(&encode_line(&notice.to_notification()))
    }
}

/// `ask.start` (ts-0201-us): resolves the entry and refuses what it can before anything is made, takes the id, and
/// answers; the ask itself starts when the answer is written ([`PendingAsk::run`]). An ask the daemon accepted ends
/// with an `ask.outcome`, a failure to launch included. What is refused here is an owner error: params that do not
/// read, an id that cannot name a folder or is in use, a board the daemon does not know, an agent id no entry has,
/// and an External entry.
fn ask_start(
    shared: &Shared,
    conn: &Arc<Conn>,
    session: &Session,
    params: &serde_json::Value,
) -> Result<(serde_json::Value, PendingAsk), RpcError> {
    let params: AskStartDaemonParams = read_params("ask.start", params)?;
    refuse_run_agent(session, "start an ask")?;
    if session.defaults() {
        return Err(refused_in_defaults("ask.start"));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let ask = params.ask.as_str();
    PhaseKey::new(ask, ASK_PHASE).map_err(|error| {
        RpcError::new(
            code::INVALID_PARAMS,
            format!("the ask's id {ask:?} cannot name a folder: {error}"),
        )
    })?;
    // The board the window shows, which is the one `<board root>` stands for. A board the daemon does not know is
    // refused here, before the entry is read or anything is made.
    let board_id = params.board.as_str();
    let board_root = std::path::PathBuf::from(board_root(shared, board_id)?);
    let agent = ask_agent(shared, board_id, &board_root, params.agent.as_str())?;
    let asks_dir = asks_dir_beside(&shared.paths.runs_dir);
    // A red entry is refused before anything is made, until the person acknowledges it (0.7, The probe for
    // confinement); then it runs, with its bodies withheld.
    let withheld = match ask_test::gate(&asks_dir, &agent) {
        ask_test::Gate::Refused => {
            return Err(RpcError::new(code::CONFLICT, NOT_CONFINED_REFUSAL));
        }
        ask_test::Gate::Withheld => true,
        ask_test::Gate::Open => false,
    };
    let live = admit_ask(shared, conn, ask, &asks_dir)?;
    let host = ask_host(shared, asks_dir);
    let plan = AskPlan {
        ask: ask.to_string(),
        request: params.request.as_str().to_string(),
        agent,
        board_root,
        board: board_id.to_string(),
        endpoint: params.endpoint.as_str().to_string(),
        token: params.token.as_str().to_string(),
    };
    shared.log.line(&format!(
        "ask {ask}: accepted for agent {}{}",
        params.agent.as_str(),
        if withheld { " (bodies withheld)" } else { "" }
    ));
    let pending = PendingAsk::new(
        host,
        shared.asks.clone(),
        live,
        plan,
        Arc::new(ConnSink(conn.clone())),
    );
    Ok((
        serde_json::to_value(AskStartResult { withheld }).expect("an AskStartResult is JSON"),
        pending,
    ))
}

/// The entry an ask or a test names, resolved over the board's layers. An agent id no entry has is `NOT_FOUND`, a
/// problem in the settings is `CONFLICT`, and an External entry is refused: Collide launches nothing for it.
fn ask_agent(
    shared: &Shared,
    board_id: &str,
    board_root: &std::path::Path,
    agent: &str,
) -> Result<AgentView, RpcError> {
    let board_ref = Some(BoardRef {
        id: board_id,
        root: board_root,
    });
    let agent = match shared
        .config
        .agent_entry(board_ref, &tools_path(shared), agent)
    {
        Ok(agent) => agent,
        Err(GetError::NotFound(message)) => {
            return Err(RpcError::new(code::NOT_FOUND, message));
        }
        Err(GetError::Refused(message)) => return Err(RpcError::new(code::CONFLICT, message)),
    };
    if agent.entry.kind == Some(AgentKind::External) {
        return Err(RpcError::new(
            code::CONFLICT,
            external_ask_agent_text(&agent.id),
        ));
    }
    Ok(agent)
}

/// Takes the id for an ask of `conn`. An id is used once: one that is running or has run is `CONFLICT`.
fn admit_ask(
    shared: &Shared,
    conn: &Arc<Conn>,
    ask: &str,
    asks_dir: &std::path::Path,
) -> Result<Arc<LiveAsk>, RpcError> {
    let used = shared.phases.has_run(ask) || asks_dir.join(ask).exists();
    let live = if used {
        None
    } else {
        shared.asks.admit(ask, conn.id)
    };
    live.ok_or_else(|| {
        RpcError::new(
            code::CONFLICT,
            format!("the ask id {ask:?} is running or has run: an ask id is used once"),
        )
    })
}

/// What the daemon lends an ask.
fn ask_host(shared: &Shared, asks_dir: std::path::PathBuf) -> AskHost {
    AskHost {
        phases: shared.phases.clone(),
        secrets: shared.secrets.clone(),
        listeners: shared.listener_check.clone(),
        base: {
            let env = shared.env.clone();
            let wait = shared.capture.timeout + CAPTURE_WAIT_MARGIN;
            Arc::new(move || wait_for_environment(&env, wait))
        },
        home: shared
            .config
            .lines()
            .home()
            .map(std::path::Path::to_path_buf),
        asks_dir,
        log: {
            let log = shared.log.clone();
            Arc::new(move |text| log.line(text))
        },
    }
}

/// `ask.test` (ts-0209-kb; 0.7, Test this agent): runs the smallest ask for the entry, on this connection's thread, and
/// answers once with what it saw and the confinement probe ([`crate::ask_test`]). It sends no `ask.event` and no
/// `ask.outcome`. The test needs a board for `<board root>` in the entry's `read`, and its params name none, so it is
/// the board the window picked last (`board.pick`). The last result is kept for the entry; a test is not behind the
/// gate, because it is how a red entry turns green. What is refused is an owner error, as for `ask.start`; a test
/// that cannot run (no board, no `claude`) answers with the failure in plain text and the probe not tested.
fn ask_test(
    shared: &Shared,
    conn: &Arc<Conn>,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: AskTestDaemonParams = read_params("ask.test", params)?;
    refuse_run_agent(session, "test an agent")?;
    if session.defaults() {
        return Err(refused_in_defaults("ask.test"));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let ask = params.ask.as_str();
    PhaseKey::new(ask, ASK_PHASE).map_err(|error| {
        RpcError::new(
            code::INVALID_PARAMS,
            format!("the ask's id {ask:?} cannot name a folder: {error}"),
        )
    })?;
    let agent_id = params.agent.as_str();
    if !is_safe_token(agent_id) {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            format!("the agent id {agent_id:?} cannot name a file, so its test could not be kept"),
        ));
    }
    let answered = |result: &AskTestResult| {
        Ok(serde_json::to_value(result).expect("an AskTestResult is JSON"))
    };
    let Some(board_id) = last_picked_board(shared)? else {
        let agent = ask_agent_without_board(shared, agent_id)?;
        return answered(&ask_test::not_run(
            &agent,
            "no board is open; open a folder first",
        ));
    };
    let board_root = std::path::PathBuf::from(board_root(shared, &board_id)?);
    let agent = ask_agent(shared, &board_id, &board_root, agent_id)?;
    let asks_dir = asks_dir_beside(&shared.paths.runs_dir);
    let live = admit_ask(shared, conn, ask, &asks_dir)?;
    let probe = match ask_test::make_probe_folder(&asks_dir, ask) {
        Ok(probe) => probe,
        Err(error) => {
            shared.asks.finish(ask);
            let text = format!("the probe's folder could not be made: {error}");
            return answered(&ask_test::not_run(&agent, &text));
        }
    };
    shared
        .log
        .line(&format!("ask {ask}: a test of agent {agent_id}"));
    let sink = Arc::new(ask_test::TestSink::new());
    let plan = AskPlan {
        ask: ask.to_string(),
        request: ask_test::test_request(&probe),
        agent: agent.clone(),
        board_root,
        board: board_id.clone(),
        endpoint: params.endpoint.as_str().to_string(),
        token: params.token.as_str().to_string(),
    };
    let pending = PendingAsk::new(
        ask_host(shared, asks_dir.clone()),
        shared.asks.clone(),
        live,
        plan,
        sink.clone(),
    );
    let result = match pending.run_inline() {
        Some(finished) => ask_test::result_of(&agent, &sink, &finished, &probe),
        None => ask_test::not_run(&agent, "the test did not run"),
    };
    if let Err(error) = ask_test::remove_probe_folder(&probe) {
        shared.log.line(&format!(
            "ask {ask}: the probe's folder was not removed: {error}"
        ));
    }
    if let Err(error) = ask_test::write_last(&asks_dir, agent_id, &result) {
        // A result that is not kept is not a result the gate can use: say so, and do not call it a pass.
        shared.log.line(&format!(
            "ask {ask}: the result of the test of {agent_id} was not kept: {error}"
        ));
        return Err(RpcError::new(
            code::INTERNAL_ERROR,
            format!("the result of the test was not kept: {error}"),
        ));
    }
    answered(&result)
}

/// The board the window picked last, which is the one with the latest `last_opened_ms`. `None` when no board was ever
/// opened or picked.
fn last_picked_board(shared: &Shared) -> Result<Option<String>, RpcError> {
    let boards = shared.store.boards().map_err(store_failed)?;
    Ok(boards
        .into_iter()
        .filter_map(|board| board.last_opened_ms.map(|at| (at, board.id)))
        .max()
        .map(|(_, id)| id))
}

/// The entry a test names when there is no board to resolve it over: the user's layers alone.
fn ask_agent_without_board(shared: &Shared, agent: &str) -> Result<AgentView, RpcError> {
    match shared.config.agent_entry(None, &tools_path(shared), agent) {
        Ok(agent) => Ok(agent),
        Err(GetError::NotFound(message)) => Err(RpcError::new(code::NOT_FOUND, message)),
        Err(GetError::Refused(message)) => Err(RpcError::new(code::CONFLICT, message)),
    }
}

/// `ask.cancel`: cancels the ask, from any connection. An ask that is not running is answered all the same, because
/// the window and the daemon race at the end of every ask.
fn ask_cancel(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: AskCancelParams = read_params("ask.cancel", params)?;
    refuse_run_agent(session, "cancel an ask")?;
    if session.defaults() {
        return Err(refused_in_defaults("ask.cancel"));
    }
    shared.asks.cancel(params.ask.as_str());
    Ok(serde_json::to_value(Ack {}).expect("an Ack is JSON"))
}

/// `ask.usage` (ts-0210-mz): one row for each entry the Agents page names, from the ask records and the kept test
/// results ([`crate::ask_usage`]). It reads files only and starts nothing.
fn ask_usage(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: AskUsageParams = read_params("ask.usage", params)?;
    refuse_run_agent(session, "read the usage of an agent")?;
    if session.defaults() {
        return Err(refused_in_defaults("ask.usage"));
    }
    let agents: Vec<String> = params
        .agents
        .iter()
        .map(|id| id.as_str().to_string())
        .collect();
    let now_ms = shared.clocks.read(Clock::Wall).nanos / 1_000_000;
    let asks_dir = asks_dir_beside(&shared.paths.runs_dir);
    // An entry's `asks` is its kind's capability. The repo's file may not set an entry, so the user's layers hold
    // them all: an id no entry has, or a config with a problem, reads as not known.
    let path = tools_path(shared);
    let asks_of = |id: &str| {
        let kind = shared
            .config
            .agent_entry(None, &path, id)
            .ok()
            .and_then(|agent| agent.entry.kind);
        ask_usage::asks_of_kind(kind)
    };
    let rows = ask_usage::usage_of(&asks_dir, &agents, now_ms, &asks_of);
    Ok(serde_json::to_value(AskUsageResult { agents: rows }).expect("an AskUsageResult is JSON"))
}

/// `daemon.subscribe` (ts-0076-cw): registers for the live events first, then reads the head and the events after
/// `since`, so an event is in the replay, in the queue, or in both, and never in neither. The queue's copy of an event
/// the replay has is dropped by its `seq` ([`Pump::floor`]).
fn subscribe(
    shared: &Shared,
    connection: u64,
    params: &serde_json::Value,
) -> Result<(serde_json::Value, Pump), RpcError> {
    let params: DaemonSubscribeParams = read_params("daemon.subscribe", params)?;
    let subscription = shared.hub.register(connection);
    let read = || -> Result<(u64, u64, Vec<Event>), StoreError> {
        let head = shared.store.last_seq()?;
        let oldest = shared.store.oldest_seq()?;
        let replay = match params.since {
            Some(since) => shared
                .store
                .events_since(since)?
                .into_iter()
                .filter(|event| event.seq <= head)
                .collect(),
            None => Vec::new(),
        };
        Ok((head, oldest, replay))
    };
    let (head, oldest, replay) = read().map_err(|error| {
        shared.hub.remove(connection);
        store_failed(error)
    })?;
    let result = DaemonSubscribeResult {
        head_seq: head,
        oldest_seq: oldest,
        replayed: replay.len() as u64,
    };
    let value = serde_json::to_value(result).expect("a result is JSON");
    Ok((
        value,
        Pump {
            subscription,
            replay,
            floor: head,
        },
    ))
}

/// Starts the thread that writes a subscription's notices to its connection.
fn start_pump(shared: &Shared, conn: &Arc<Conn>, pump: Pump) {
    let log = shared.log.clone();
    let writing = conn.clone();
    let started = spawn_named("collide-subscription", move || {
        run_pump(&log, &writing, pump);
    });
    if let Err(e) = started {
        shared
            .log
            .line(&format!("could not start a subscription's thread: {e}"));
        shared.hub.remove(conn.id);
    }
}

/// Writes the replay, then each notice of the queue, until the subscription is cancelled, the client is gone, or the
/// queue was full: then the socket is closed, and the client subscribes again from the last `seq` it has.
fn run_pump(log: &DaemonLog, conn: &Conn, pump: Pump) {
    let Pump {
        subscription,
        replay,
        floor,
    } = pump;
    let cancelled = &subscription.cancelled;
    for event in replay {
        if !conn.send_notice(cancelled, &Notice::DaemonEvent(Box::new(event))) {
            return;
        }
    }
    while let Ok(notice) = subscription.notices.recv() {
        if matches!(&notice, Notice::DaemonEvent(event) if event.seq <= floor) {
            continue;
        }
        if !conn.send_notice(cancelled, &notice) {
            return;
        }
    }
    if subscription.overflowed.load(Ordering::SeqCst) {
        log.line(&format!(
            "connection {} was closed: it did not read its events fast enough",
            conn.id
        ));
        conn.close(cancelled);
    }
}

/// The methods a defaults connection is served (ts-0215-gt): the reads of what it may see, and `config.reset`, which
/// is how a window gets out of a mode it cannot write in. Every other method is refused, so a method added later is
/// refused in defaults mode until it is named here: a write cannot get through by being new. `board.pick` is such a
/// write (ts-0218-sc): a window that started with defaults saves nothing, so it does not say which board is next.
fn defaults_serves(method: Method) -> bool {
    matches!(
        method,
        Method::DaemonStatus
            | Method::DaemonHostSample
            | Method::DaemonAgentVersions
            | Method::DaemonSubscribe
            | Method::DaemonLog
            | Method::EventList
            | Method::GroupList
            | Method::WorkflowListTemplates
            | Method::WorkflowGetPhaseModels
            | Method::GrantRecords
            | Method::BoardList
            | Method::BoardOpen
            | Method::BoardImports
            | Method::BoardChecks
            | Method::BoardStackPresets
            | Method::BoardTrustReview
            | Method::TaskList
            | Method::TaskGet
            | Method::TaskBodies
            | Method::TaskViews
            | Method::TaskSections
            | Method::TaskChanges
            | Method::TaskDiff
            | Method::TaskUnrecorded
            | Method::RunList
            | Method::RunGet
            | Method::RunRecord
            | Method::RunUsage
            | Method::RunDiff
            | Method::RunOutput
            | Method::RunCalls
            | Method::QueueList
            | Method::QueueContext
            | Method::WorkspaceList
            | Method::ConfigGet
            | Method::ConfigPackList
            | Method::ConfigReset
    )
}

/// The refusal of a write on a defaults connection. It names the mode, so the person knows why and how to leave it.
fn refused_in_defaults(what: &str) -> RpcError {
    RpcError::new(
        code::NOT_PERMITTED,
        format!(
            "this window started with defaults, so `{what}` is refused: your settings, views and packs are set aside \
             for it. Start with my settings to change them"
        ),
    )
}

/// `daemon.host_sample` (ts-0564-sb): what the status bar shows of this computer.
fn host_sample(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let DaemonHostSampleParams { slow } = read_params("daemon.host_sample", params)?;
    let sample = crate::sampler_os::sample_host();
    let ticks = crate::sampler_os::cpu_ticks();
    let live = shared.phases.live_run_pids();
    let roots: Vec<(String, u32, Option<u64>)> = live
        .iter()
        .map(|(run, pid, started, _)| (run.clone(), *pid, Some(*started)))
        .collect();
    let mut runs = Vec::new();
    if let Ok(by_run) = crate::sampler::sample_process_trees(&roots) {
        for (run, tree) in by_run {
            if tree.is_empty() {
                continue;
            }
            let pids: Vec<u32> = tree.iter().map(|p| p.pid).collect();
            let mut agg = RunResourceSampleWire {
                work_copy: live
                    .iter()
                    .find(|(each, ..)| *each == run)
                    .and_then(|(.., work_copy)| work_copy.clone()),
                ports: slow
                    .then(|| crate::listeners::ports_of(&pids).ok())
                    .flatten(),
                run,
                cpu_nanos: 0,
                resident_bytes: 0,
                disk_read_bytes: 0,
                disk_write_bytes: 0,
            };
            for p in tree {
                agg.cpu_nanos = agg.cpu_nanos.saturating_add(p.cpu_nanos);
                agg.resident_bytes = agg.resident_bytes.saturating_add(p.resident_bytes);
                agg.disk_read_bytes = agg.disk_read_bytes.saturating_add(p.disk_read_bytes);
                agg.disk_write_bytes = agg.disk_write_bytes.saturating_add(p.disk_write_bytes);
            }
            runs.push(agg);
        }
    }
    // A defaults connection runs no `git` in a project's folder.
    let branches = if slow && !session.defaults() {
        shared
            .store
            .boards()
            .map_err(store_failed)?
            .into_iter()
            .map(|board| {
                let (branch, unpushed) =
                    crate::boards::branch_state(Path::new(&board.root), &shared.git_env);
                BoardBranchWire {
                    board: board.id,
                    branch,
                    unpushed,
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(serde_json::to_value(DaemonHostSampleResult {
        ram_used_bytes: sample.ram_used_bytes,
        ram_total_bytes: sample.ram_total_bytes,
        load_avg_1m: sample.load_avg_1m,
        cpu_busy_ticks: ticks.map(|(busy, _)| busy),
        cpu_total_ticks: ticks.map(|(_, total)| total),
        cpus: std::thread::available_parallelism()
            .ok()
            .and_then(|n| u32::try_from(n.get()).ok()),
        free_disk_bytes: slow.then(crate::sampler_os::free_disk_bytes).flatten(),
        branches,
        runs,
    })
    .expect("a result is JSON"))
}

fn call(
    shared: &Shared,
    session: &Session,
    method: Method,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() && !defaults_serves(method) {
        return Err(refused_in_defaults(method.name()));
    }
    match method {
        Method::DaemonHostSample => host_sample(shared, session, params),
        Method::DaemonStatus => {
            let uptime = shared.clocks.read(Clock::Uptime);
            let result = DaemonStatusResult {
                daemon_version: env!("CARGO_PKG_VERSION").to_string(),
                protocol: OWNER_PROTOCOL,
                pid: std::process::id(),
                started_ms: shared.started_wall_ms,
                uptime_secs: uptime.nanos.saturating_sub(shared.started_uptime.nanos)
                    / 1_000_000_000,
                head_seq: shared.store.last_seq().unwrap_or(0),
                live_runs: u32::try_from(shared.phases.live()).unwrap_or(u32::MAX),
                store: shared.health.clone(),
                warnings: {
                    let mut warnings = shared
                        .warnings
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone();
                    warnings.extend(
                        shared
                            .phases
                            .unresponsive()
                            .into_iter()
                            .map(|name| format!("the shim of phase {name} is not answering")),
                    );
                    warnings
                },
            };
            Ok(serde_json::to_value(result).expect("a result is JSON"))
        }
        Method::DaemonRecaptureEnvironment => {
            let captured = shared.capture_environment();
            let capture = match captured.source {
                EnvSource::LoginShell { shell } => EnvCapture::Captured {
                    shell,
                    variables: captured.vars.len() as u32,
                },
                #[cfg(windows)]
                EnvSource::System => EnvCapture::Captured {
                    shell: "Windows".to_string(),
                    variables: captured.vars.len() as u32,
                },
                EnvSource::Minimal { shell, reason } => EnvCapture::FellBack {
                    shell: shell.unwrap_or_default(),
                    reason,
                },
            };
            Ok(
                serde_json::to_value(DaemonRecaptureEnvironmentResult { capture })
                    .expect("a result is JSON"),
            )
        }
        Method::DaemonAgentVersions => {
            // What is known now; a daemon whose capture has ended and that has read nothing yet reads the binary.
            shared
                .file_runs
                .read_claude_version(shared.capture.timeout + CAPTURE_WAIT_MARGIN);
            Ok(serde_json::to_value(shared.claude.status()).expect("a result is JSON"))
        }
        Method::DaemonLog => {
            let query: DaemonLogParams = read_params("daemon.log", params)?;
            let result = crate::log_cap::read_daemon_log(&shared.paths.log_file, &query)
                .map_err(|error| RpcError::new(code::INTERNAL_ERROR, error.to_string()))?;
            Ok(serde_json::to_value(result).expect("a result is JSON"))
        }
        Method::RunStop => run_stop(shared, session, params),
        Method::RunStartFile => run_start_file(shared, session, params),
        Method::RunStart => run_start(shared, session, params),
        Method::RunPreview => run_preview(shared, params),
        Method::RunDiff => run_diff(shared, params),
        Method::RunOutput => run_output(shared, params),
        Method::RunCalls => run_calls(shared, params),
        Method::RunOptimize | Method::RunOptimizeCancel => {
            unreachable!("routed in route_owner with conn.id")
        }
        Method::RunRecord => run_record(shared, session, params),
        Method::RunUsage => usage_query(shared, params),
        Method::RunGuard => run_guard(shared, params),
        Method::RunList => run_list(shared, params),
        Method::RunGet => run_get(shared, params),
        Method::QueueList => queue_list(shared, params),
        Method::QueueAnswer => queue_answer(shared, session, params),
        Method::SessionQueueAdd => session_queue_add(shared, session, params),
        Method::SessionQueueNext => session_queue_next(shared, session, params),
        Method::SessionQueueDone => session_queue_done(shared, session, params),
        Method::SessionQueueList => session_queue_list(shared, session, params),
        Method::UpNextAdd => up_next_add(shared, session, params),
        Method::UpNextList => up_next_list(shared, session, params),
        Method::UpNextMove => up_next_move(shared, session, params),
        Method::UpNextRemove => up_next_remove(shared, session, params),
        Method::UpNextSetOptions => up_next_set_options(shared, session, params),
        Method::UpNextResume => up_next_resume(shared, session, params),
        Method::UpNextSkip => up_next_skip(shared, session, params),
        Method::UpNextAdvance => up_next_advance(shared, session, params),
        Method::RunRevokeHost => run_revoke_host(shared, session, params),
        Method::RunRewind => run_rewind(shared, session, params),
        Method::RunPause => run_pause(shared, session, params, true),
        Method::RunResume => run_pause(shared, session, params, false),
        Method::RunIntervene => run_intervene(shared, session, params),
        Method::RunSeenSet => run_seen_set(shared, session, params),
        Method::RunSeenGet => run_seen_get(shared, params),
        Method::GroupStart => group_start(shared, session, params),
        Method::GroupList => group_list(shared),
        Method::GroupAdvance => group_advance(shared, session, params),
        Method::WorkflowSaveTemplate => workflow_save_template(shared, session, params),
        Method::WorkflowListTemplates => workflow_list_templates(shared),
        Method::WorkflowCheckRequest => workflow_check_request(shared, params),
        Method::WorkflowSetPhaseModel => workflow_set_phase_model(shared, session, params),
        Method::WorkflowGetPhaseModels => workflow_get_phase_models(shared),
        Method::GrantAuthorize => grant_authorize(shared, session, params),
        Method::GrantClose => grant_close(shared, session, params),
        Method::GrantRecords => grant_records(shared, session, params),
        Method::RunAskAccept => run_ask_accept(shared, session, params),
        Method::ConfigGet => config_get(shared, session, params),
        Method::ConfigSet => config_set(shared, session, params),
        Method::ConfigHosts => config_hosts(shared, params),
        Method::ConfigPackUpdate => config_pack_update(shared, session, params),
        Method::ConfigPackList => config_pack_list(shared, session, params),
        Method::ConfigReset => config_reset(shared, session, params),
        Method::ConfigPackAdd => config_pack_add(shared, session, params),
        Method::ConfigPackLink => config_pack_link(shared, session, params),
        Method::ConfigPackEnable => config_pack_enable(shared, session, params),
        Method::BoardOpen => board_open(shared, session, params),
        Method::BoardChecks => board_checks(shared, params),
        Method::BoardStackPresets => board_stack_presets(shared, params),
        Method::BoardPromoteRuling => board_promote_ruling(shared, session, params),
        Method::BoardLocate => board_locate(shared, session, params),
        Method::BoardPick => board_pick(shared, params),
        Method::BoardEcosystems => board_ecosystems(shared, params),
        Method::BoardSetEcosystems => board_set_ecosystems(shared, session, params),
        Method::BoardImports => board_imports(shared, params),
        Method::BoardImportSessions => board_import_sessions(shared, session, params),
        Method::BoardRemoveImports => board_remove_imports(shared, session, params),
        Method::BoardRemove => board_remove(shared, session, params),
        Method::WorkspaceDisk => workspace_disk(shared, params),
        Method::WorkspaceClear => workspace_clear(shared, session, params),
        Method::BoardList => board_list(shared, session),
        Method::BoardInit => board_init(shared, session, params),
        Method::BoardTrust => board_trust(shared, session, params),
        Method::BoardTrustReview => board_trust_review(shared, session, params),
        Method::EventPost => event_post(shared, session, params),
        Method::EventList => event_list(shared, params),
        Method::TaskList => task_list(shared, session, params),
        Method::TaskGet => task_get(shared, session, params),
        Method::TaskBodies => task_bodies(shared, session, params),
        Method::TaskApply => task_apply(shared, session, params),
        Method::TaskCreate => task_create(shared, session, params),
        Method::TaskReid => task_reid(shared, session, params),
        Method::TaskSections => task_sections(shared, params),
        Method::TaskChanges => task_changes(shared, params),
        Method::TaskUnrecorded => task_unrecorded(shared, params),
        Method::TaskRecord => task_record(shared, session, params),
        Method::TaskDiff => task_diff(shared, params),
        Method::TaskPreview => task_preview(shared, session, params),
        Method::TaskViews => task_views(shared, session, params),
        Method::TaskSaveView => task_save_view(shared, session, params),
        Method::TaskSaveSnapshot => task_save_snapshot(shared, session, params),
        Method::TaskSnapshots => task_snapshots(shared, params),
        Method::TaskSnapshot => task_snapshot(shared, params),
        Method::TaskDeleteSnapshot => task_delete_snapshot(shared, session, params),
        other => Err(RpcError::new(
            code::METHOD_NOT_FOUND,
            format!(
                "method not found: `{}` is not served by this daemon yet",
                other.name()
            ),
        )),
    }
}

/// How long past the capture's own timeout a run waits for the first capture: the capture always ends, in the login
/// shell's environment or the minimal one, within its timeout.
const CAPTURE_WAIT_MARGIN: Duration = Duration::from_secs(5);

/// The base environment once the first capture has finished, waiting for it for up to `wait`.
fn wait_for_environment(
    env: &Mutex<Option<BaseEnvironment>>,
    wait: Duration,
) -> Option<BaseEnvironment> {
    let until = std::time::Instant::now() + wait;
    loop {
        if let Some(captured) = env.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Some(captured);
        }
        if std::time::Instant::now() >= until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `run.start_file` (`collide run`, for one task file): makes the worktree, starts the builder phase and answers with
/// the run's id. A run paused for disk is started and answers the same; its state and its Queue item say it is paused.
/// It may take as long as the first capture of the base environment and the worktree take.
fn run_start_file(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunStartFileParams = serde_json::from_value(params.clone()).map_err(|e| {
        RpcError::new(
            code::INVALID_PARAMS,
            format!("the params of run.start_file are not readable: {e}"),
        )
    })?;
    if let Caller::RunAgent { run } = session.caller() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("the agent of run {run} may not start a run"),
        ));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let result = match shared.file_runs.start(&shared.phases, &params) {
        Ok(run) => RunStartResult::Started { run },
        Err(problems) => RunStartResult::Refused { problems },
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `run.start` for a prompt (ts-0078-ye): one scratch task of a board, run through `collide/quick` in a worktree up to
/// its review. A board the daemon does not know is `NOT_FOUND`; everything the run is refused for is in the answer, in
/// Collide's words. It may take as long as the first capture of the base environment and the worktree take. It does
/// not wait for the board's toolchain cache, which takes minutes the first time: the run is `paused` for `cache` while
/// the cache is made in the background (ts-0260-rt), and its first phase starts when it is whole.
fn run_start(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunStartParams = read_params("run.start", params)?;
    if let Caller::RunAgent { run } = session.caller() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("the agent of run {run} may not start a run"),
        ));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    if !params.approved_external.is_empty() {
        if session.defaults() {
            return Err(refused_in_defaults("approving external actions"));
        }
        if let Some(agent) = session.caller().agent() {
            return Err(RpcError::new(
                code::NOT_PERMITTED,
                format!("{agent} may not approve external actions"),
            ));
        }
    }
    let root = board_root(shared, &params.board)?;
    let result = match shared.file_runs.start_quick(
        &shared.phases,
        &params,
        &root,
        matches!(session.caller(), Caller::Desk),
    ) {
        Ok(run) => {
            register_grants(shared, &run, &params.approved_external);
            RunStartResult::Started { run }
        }
        Err(problems) => RunStartResult::Refused { problems },
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `run.preview` (Stage 9a): resolves the workflow, phases, implementations, checkout branch, guard mode, and task
/// readiness without side effects.
fn run_preview(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: RunPreviewParams = read_params("run.preview", params)?;
    let root = board_root(shared, &params.board)?;
    let preview = shared
        .file_runs
        .preview_run(&params, &root)
        .map_err(|message| RpcError::new(code::CONFLICT, message))?;
    Ok(serde_json::to_value(preview).expect("a result is JSON"))
}

/// Bridges `FileRuns` to the daemon's non-scratch board task sources (`plan`, `github`, etc.) without creating an
/// `Arc` cycle with [`Shared`].
struct DaemonTaskOps(Weak<Shared>);

impl BoardTaskOps for DaemonTaskOps {
    fn pause_desk_watch(&self, checkout: &Path) -> Option<Box<dyn Send>> {
        self.0
            .upgrade()
            .map(|shared| Box::new(shared.desk_mutation_gate.enter(checkout)) as Box<dyn Send>)
    }

    fn note_own_merge(&self, checkout: &Path, before: &str, after: &str) {
        if let Some(shared) = self.0.upgrade() {
            shared.note_own_merge(checkout, before, after);
        }
    }

    fn read_workflow(&self, board: &str, root: &str, name: &str) -> Result<Workflow, String> {
        let Some(shared) = self.0.upgrade() else {
            return Err("the daemon is shutting down".to_string());
        };
        let board = BoardRef {
            id: board,
            root: Path::new(root),
        };
        shared
            .sources
            .workflow(board, name, &tools_path(&shared))
            .map_err(|error| source_failed(error).message)
    }

    fn pack_files(
        &self,
        board: &str,
        root: &str,
        pack_name: &str,
    ) -> Result<(collide_core::pack::PackManifest, PathBuf), String> {
        let Some(shared) = self.0.upgrade() else {
            return Err("the daemon is shutting down".to_string());
        };
        let board = BoardRef {
            id: board,
            root: Path::new(root),
        };
        shared
            .sources
            .pack_files(board, pack_name, &tools_path(&shared))
            .map_err(|error| source_failed(error).message)
    }

    fn read_task(
        &self,
        board: &str,
        key: &str,
    ) -> Result<collide_core::provider::Task, collide_core::owner::LaunchProblem> {
        let task_problem = |message: String| collide_core::owner::LaunchProblem {
            task: Some(key.to_string()),
            message,
        };
        let Some(shared) = self.0.upgrade() else {
            return Err(task_problem("the daemon is shutting down".to_string()));
        };
        let root = board_root(&shared, board).map_err(|e| task_problem(e.message))?;
        let Some((source_name, id)) = key.split_once(':') else {
            return Err(task_problem(format!(
                "{key} must name a source as `<source>:<id>`"
            )));
        };
        let source = source_of(&shared, board, &root, source_name)
            .map_err(|e| task_problem(format!("reading {key}: {}", source_failed(e).message)))?;
        let found = source
            .get(&GetParams {
                id: id.to_string(),
                checkout: Some(root),
            })
            .map_err(|e| task_problem(format!("reading {key}: {}", source_failed(e).message)))?;
        found
            .task
            .ok_or_else(|| task_problem(format!("the board has no task {key}")))
    }

    fn move_task(
        &self,
        _phases: &Phases,
        board: &str,
        key: &str,
        category: Category,
        run: &str,
        line: &str,
    ) -> Result<(), String> {
        let Some(shared) = self.0.upgrade() else {
            return Err("the daemon is shutting down".to_string());
        };
        let root = board_root(&shared, board).map_err(|e| e.message)?;
        let Some((source_name, id)) = key.split_once(':') else {
            return Err(format!("{key} must name a source as `<source>:<id>`"));
        };
        let source =
            source_of(&shared, board, &root, source_name).map_err(|e| source_failed(e).message)?;
        let declared = source.declared().map_err(|e| source_failed(e).message)?;
        let status = declared
            .statuses
            .iter()
            .find(|s| s.category == category)
            .map(|s| s.name.clone())
            .ok_or_else(|| {
                format!("source `{source_name}` declares no status for category `{category:?}`")
            })?;
        // A source may refuse a write that does not say which version it changes (`collide/plan` does), and the run holds
        // none: the file may have changed since it started.
        let version = source
            .get(&GetParams {
                id: id.to_string(),
                checkout: Some(root.clone()),
            })
            .map_err(|e| source_failed(e).message)?
            .task
            .ok_or_else(|| format!("the board has no task {key}"))?
            .version;
        let actor = Actor {
            kind: ActorKind::Workflow,
            run: Some(run.to_string()),
            phase: None,
        };
        let apply = ApplyParams {
            actor: None,
            op: "setStatus".to_string(),
            id: Some(id.to_string()),
            args: BTreeMap::from([("status".to_string(), serde_json::json!(status))]),
            version: Some(version),
            checkout: Some(root.clone()),
        };
        if category == Category::Done && source.writes_checkout() {
            let commit = LineCommit {
                message: format!("Mark {key} done (run {run})"),
                line: line.to_string(),
            };
            return write_and_commit(&shared, board, actor, &source, &apply, commit, true);
        }
        let applied = apply_and_record(&shared, board, actor, &source, &apply)
            .map_err(|e| source_failed(e).message)?;
        match applied {
            ApplyResult::Ok { .. } => Ok(()),
            ApplyResult::Refused { message } => Err(message),
            ApplyResult::Conflict { .. } => Err(format!("{key} changed under the run")),
        }
    }

    fn task_declared(
        &self,
        board: &str,
        key: &str,
    ) -> Result<collide_core::provider::InitializeResult, String> {
        let Some(shared) = self.0.upgrade() else {
            return Err("the daemon is shutting down".to_string());
        };
        let root = board_root(&shared, board).map_err(|e| e.message)?;
        let Some((source_name, _)) = key.split_once(':') else {
            return Err(format!("{key} must name a source as `<source>:<id>`"));
        };
        let source =
            source_of(&shared, board, &root, source_name).map_err(|e| source_failed(e).message)?;
        source.declared().map_err(|e| source_failed(e).message)
    }

    fn questions_keep(&self, board: &str, key: &str) -> QuestionsKeep {
        let Some(shared) = self.0.upgrade() else {
            return QuestionsKeep::Local;
        };
        let Ok(root) = board_root(&shared, board) else {
            return QuestionsKeep::Local;
        };
        let Some((source_name, _)) = key.split_once(':') else {
            return QuestionsKeep::Local;
        };
        if source_name == crate::scratch::SOURCE {
            return QuestionsKeep::Local;
        }
        let board_ref = BoardRef {
            id: board,
            root: Path::new(&root),
        };
        let configured = shared
            .config
            .questions_keep_for(board_ref, source_name, &tools_path(&shared))
            .map(|entry| entry.value)
            .unwrap_or(QuestionsDefault::Notes);
        let caps = source_of(&shared, board, &root, source_name)
            .and_then(|s| s.declared())
            .map(|d| questions_caps(&d))
            .unwrap_or_default();
        effective_questions_keep(source_name, configured, caps).0
    }

    fn keep_question(
        &self,
        _phases: &Phases,
        board: &str,
        question: &RunQuestion,
    ) -> Result<bool, String> {
        let Some(shared) = self.0.upgrade() else {
            return Err("the daemon is shutting down".to_string());
        };
        let root = board_root(&shared, board).map_err(|e| e.message)?;
        let Some((source_name, id)) = question.task.split_once(':') else {
            return Ok(false);
        };
        if source_name == crate::scratch::SOURCE {
            return Ok(false);
        }
        let board_ref = BoardRef {
            id: board,
            root: Path::new(&root),
        };
        let configured = shared
            .config
            .questions_keep_for(board_ref, source_name, &tools_path(&shared))
            .map(|entry| entry.value)
            .unwrap_or(QuestionsDefault::Notes);
        let source =
            source_of(&shared, board, &root, source_name).map_err(|e| source_failed(e).message)?;
        let declared = source.declared().map_err(|e| source_failed(e).message)?;
        let caps = questions_caps(&declared);
        let (effective, _) = effective_questions_keep(source_name, configured, caps);
        match effective {
            QuestionsKeep::Local | QuestionsKeep::None => Ok(false),
            QuestionsKeep::Notes => {
                let op_name = note_op_of(&declared)
                    .ok_or_else(|| format!("source `{source_name}` has no note or comment op"))?;
                let task = source
                    .get(&GetParams {
                        id: id.to_string(),
                        checkout: Some(root.clone()),
                    })
                    .map_err(|e| source_failed(e).message)?
                    .task
                    .ok_or_else(|| format!("the board has no task {}", question.task))?;
                let body = format_question_note(question);
                let actor = Actor {
                    kind: ActorKind::Workflow,
                    run: Some(question.run.clone()),
                    phase: question.phase.clone(),
                };
                let apply = ApplyParams {
                    actor: None,
                    op: op_name.to_string(),
                    id: Some(id.to_string()),
                    args: BTreeMap::from([("body".to_string(), serde_json::json!(body))]),
                    version: Some(task.version),
                    checkout: Some(root),
                };
                match apply_and_record(&shared, board, actor, &source, &apply)
                    .map_err(|e| source_failed(e).message)?
                {
                    ApplyResult::Ok { .. } => Ok(true),
                    ApplyResult::Refused { message } => Err(message),
                    ApplyResult::Conflict { .. } => {
                        Err(format!("{} changed while saving question", question.task))
                    }
                }
            }
            QuestionsKeep::Items => {
                let task = source
                    .get(&GetParams {
                        id: id.to_string(),
                        checkout: Some(root.clone()),
                    })
                    .map_err(|e| source_failed(e).message)?
                    .task
                    .ok_or_else(|| format!("the board has no task {}", question.task))?;
                let mut args = BTreeMap::new();
                args.insert("kind".to_string(), serde_json::json!("question"));
                args.insert("title".to_string(), serde_json::json!(question_title(question)));
                args.insert(
                    "question".to_string(),
                    serde_json::json!(format_question_body(question)),
                );
                args.insert("run".to_string(), serde_json::json!(question.run));
                args.insert("raisedBy".to_string(), serde_json::json!(id));
                if let Some(epic) = task.epic() {
                    args.insert("epic".to_string(), serde_json::json!(epic));
                }
                let create_apply = ApplyParams {
                    actor: None,
                    op: "create".to_string(),
                    id: None,
                    args,
                    version: None,
                    checkout: Some(root.clone()),
                };
                let create_actor = Actor {
                    kind: ActorKind::Workflow,
                    run: Some(question.run.clone()),
                    phase: question.phase.clone(),
                };
                let created = match apply_and_record(
                    &shared,
                    board,
                    create_actor,
                    &source,
                    &create_apply,
                )
                .map_err(|e| source_failed(e).message)?
                {
                    ApplyResult::Ok { task, .. } => task,
                    ApplyResult::Refused { message } => return Err(message),
                    ApplyResult::Conflict { .. } => {
                        return Err("conflict creating question item".to_string());
                    }
                };
                if let Some(answer) = &question.answer {
                    let answer_text = match &question.answered_by {
                        Some(by) => format!("{answer}\n(answered by {by})"),
                        None => answer.clone(),
                    };
                    let resolve_apply = ApplyParams {
                        actor: None,
                        op: "resolve".to_string(),
                        id: Some(created.id),
                        args: BTreeMap::from([(
                            "text".to_string(),
                            serde_json::json!(answer_text),
                        )]),
                        version: Some(created.version),
                        checkout: Some(root),
                    };
                    let resolve_actor = Actor {
                        kind: ActorKind::Person,
                        run: None,
                        phase: None,
                    };
                    match apply_and_record(&shared, board, resolve_actor, &source, &resolve_apply)
                        .map_err(|e| source_failed(e).message)?
                    {
                        ApplyResult::Ok { .. } => {}
                        ApplyResult::Refused { message } => return Err(message),
                        ApplyResult::Conflict { .. } => {
                            return Err("conflict resolving question item".to_string());
                        }
                    }
                }
                Ok(true)
            }
        }
    }

    fn loaded_packs(
        &self,
        board: &str,
        root: &str,
    ) -> Result<Vec<(String, collide_core::pack::PackManifest, PathBuf)>, String> {
        let Some(shared) = self.0.upgrade() else {
            return Err("the daemon is shutting down".to_string());
        };
        let board = BoardRef {
            id: board,
            root: Path::new(root),
        };
        shared
            .sources
            .loaded_packs(board, &tools_path(&shared))
            .map_err(|e| source_failed(e).message)
    }

    fn profile_context(
        &self,
        board: &str,
        root: &str,
        view: Option<&str>,
    ) -> Result<crate::file_run::quick_run::ProfileContext, String> {
        let Some(shared) = self.0.upgrade() else {
            return Err("the daemon is shutting down".to_string());
        };
        let lines = shared.config.lines();
        let board_ref = BoardRef {
            id: board,
            root: Path::new(root),
        };
        let tools = tools_path(&shared);
        let current = lines
            .for_sources(board_ref, &tools)
            .or_else(|_| lines.for_defaults(&tools))
            .map_err(|e| format!("{e:?}"))?;
        let line_trusted = matches!(current.trust, collide_core::owner::TrustState::Trusted { .. });
        let mut ctx = crate::file_run::quick_run::ProfileContext::default();
        if line_trusted {
            ctx.repo_profiles = current.line.profiles.clone();
            ctx.board_profiles = current.line.board.profiles.clone();
            ctx.board_workflow = current.line.board.workflow.clone();
            ctx.repo_config = current.line.config.clone();
        }
        let trusted_or_local_pack = |pack: &crate::board_load::LoadedPack| {
            matches!(
                pack.origin,
                crate::board_load::PackOrigin::Builtin | crate::board_load::PackOrigin::User
            ) || line_trusted
        };
        ctx.pack_profiles = current
            .line
            .packs
            .iter()
            .filter(|pack| trusted_or_local_pack(pack))
            .map(|pack| (pack.name.clone(), pack.manifest.profiles.clone()))
            .collect();
        ctx.pack_settings = current
            .line
            .packs
            .iter()
            .filter(|pack| trusted_or_local_pack(pack))
            .map(|pack| (pack.name.clone(), pack.manifest.config.clone()))
            .collect();
        ctx.pack_origins = current
            .line
            .packs
            .iter()
            .filter(|pack| trusted_or_local_pack(pack))
            .map(|pack| (pack.name.clone(), pack.origin))
            .collect();
        ctx.dev_packs = current
            .line
            .packs
            .iter()
            .filter(|pack| trusted_or_local_pack(pack) && pack.dev)
            .map(|pack| pack.name.clone())
            .collect();
        if let Some(scope) = current.context.user.as_ref() {
            ctx.installed_user_packs =
                crate::board_load::installed_user_pack_names(&current.context, scope);
        }
        if let Some(home) = lines.home() {
            let user_files = crate::settings_files::read_user_files(home, Some(board))
                .map_err(|errors| errors.join("; "))?;
            ctx.user_profiles = user_files.profiles;
            ctx.user_config = user_files.global;
            ctx.user_board_config = user_files.board;
        }
        if let Some(view_name) = view {
            let mut candidates = builtin_candidates();
            if let Some(home) = lines.home() {
                candidates.extend(personal_candidates(home, board)?);
            }
            candidates.extend(repo_candidates(&current));
            candidates.extend(pack_candidates(&current));
            let assembled = shared.views.assemble(candidates, 0);
            if let Some(found) = assembled
                .into_iter()
                .find(|loaded| loaded.error.is_none() && loaded.view.name == view_name)
            {
                ctx.view_profile = found.view.profile;
                ctx.view_workflow = found.view.workflow;
                ctx.view_source = Some(found.source);
            } else {
                return Err(format!("the board has no view named `{view_name}`"));
            }
        }
        Ok(ctx)
    }

    fn load_user_packs(
        &self,
        board: &str,
        root: &str,
        wanted: &[String],
    ) -> Result<Vec<crate::file_run::quick_run::PinnedPack>, String> {
        let Some(shared) = self.0.upgrade() else {
            return Err("the daemon is shutting down".to_string());
        };
        let lines = shared.config.lines();
        let board_ref = BoardRef {
            id: board,
            root: Path::new(root),
        };
        let tools = tools_path(&shared);
        let current = lines
            .for_sources(board_ref, &tools)
            .or_else(|_| lines.for_defaults(&tools))
            .map_err(|e| format!("{e:?}"))?;
        let Some(scope) = current.context.user.as_ref() else {
            return Err(format!(
                "the daemon has no home folder, so user pack(s) {} cannot be loaded",
                wanted.join(", ")
            ));
        };
        let loaded = crate::board_load::load_named_user_packs(
            &current.context,
            scope,
            wanted,
            &current.line.packs,
        )
        .map_err(|problems| {
            problems
                .into_iter()
                .map(|p| p.message)
                .collect::<Vec<_>>()
                .join("; ")
        })?;
        Ok(loaded
            .into_iter()
            .map(|pack| crate::file_run::quick_run::PinnedPack {
                name: pack.name,
                manifest: pack.manifest,
                dir: pack.dir,
                dev: pack.dev,
            })
            .collect())
    }

    fn apply_workflow_op(
        &self,
        phases: &Phases,
        board: &str,
        key: &str,
        workflow: &str,
        op: &collide_core::workflow::WorkflowOp,
        run: &str,
        line: &str,
        launch: &BTreeMap<String, serde_json::Value>,
        enqueue_if_busy: bool,
        disabled_packs: &[String],
        extra_packs: &[crate::file_run::quick_run::PinnedPack],
    ) -> Result<(), String> {
        let Some(shared) = self.0.upgrade() else {
            return Err("the daemon is shutting down".to_string());
        };
        let root = board_root(&shared, board).map_err(|e| e.message)?;
        let Some((source_name, id)) = key.split_once(':') else {
            return Err(format!("{key} must name a source as `<source>:<id>`"));
        };
        let source =
            source_of(&shared, board, &root, source_name).map_err(|e| source_failed(e).message)?;
        let declared = source.declared().map_err(|e| source_failed(e).message)?;
        let task = source
            .get(&GetParams {
                id: id.to_string(),
                checkout: source.writes_checkout().then(|| root.clone()),
            })
            .map_err(|e| source_failed(e).message)?
            .task
            .ok_or_else(|| format!("the board has no task {key}"))?;
        let actor = Actor {
            kind: ActorKind::Workflow,
            run: Some(run.to_string()),
            phase: None,
        };
        if let Some(target) =
            collide_core::engine::op_target_status(op, task.kind.as_deref(), &declared)
        {
            fire_task_before_status(
                &shared,
                phases,
                board,
                &root,
                workflow,
                &task,
                &target,
                op,
                &actor,
                run,
                line,
                launch,
                disabled_packs,
                extra_packs,
            )?;
        }
        let apply = ApplyParams {
            actor: None,
            op: op.op.clone(),
            id: Some(id.to_string()),
            args: op.args.clone(),
            version: Some(task.version),
            checkout: source.writes_checkout().then(|| root.clone()),
        };
        if source.writes_checkout() {
            let commit = LineCommit {
                message: format!("Apply `{}` to {key} (run {run})", op.op),
                line: line.to_string(),
            };
            return write_and_commit(
                &shared,
                board,
                actor,
                &source,
                &apply,
                commit,
                enqueue_if_busy,
            );
        }
        let result = apply_and_record(&shared, board, actor, &source, &apply)
            .map_err(|e| source_failed(e).message)?;
        match settled(&result) {
            Applied::Done => Ok(()),
            Applied::Problem(message) => Err(message),
        }
    }
}

/// Fires `task.before_status` for every matching binding in the board's loaded packs before a workflow op applies.
/// Records a `gate.verdict` event for each handler run and returns `Err` when any handler refuses, fails, errors, or
/// answers `unverified`.
#[allow(clippy::too_many_arguments)]
fn fire_task_before_status(
    shared: &Shared,
    phases: &Phases,
    board: &str,
    root: &str,
    workflow: &str,
    task: &collide_core::provider::Task,
    target: &collide_core::change::ItemState,
    op: &collide_core::workflow::WorkflowOp,
    actor: &Actor,
    run: &str,
    line: &str,
    launch: &BTreeMap<String, serde_json::Value>,
    disabled_packs: &[String],
    extra_packs: &[crate::file_run::quick_run::PinnedPack],
) -> Result<(), String> {
    let board_ref = BoardRef {
        id: board,
        root: Path::new(root),
    };
    let loaded = shared
        .sources
        .loaded_packs(board_ref, &tools_path(shared))
        .unwrap_or_default();
    let mut pack_dirs: BTreeMap<String, PathBuf> = loaded
        .iter()
        .filter(|(name, _, _)| !disabled_packs.iter().any(|off| off == name))
        .map(|(name, _, dir)| (name.clone(), dir.clone()))
        .collect();
    let mut packs_map: BTreeMap<String, collide_core::pack::PackManifest> = loaded
        .into_iter()
        .filter(|(name, _, _)| !disabled_packs.iter().any(|off| off == name))
        .map(|(name, manifest, _)| (name, manifest))
        .collect();
    for pinned in extra_packs {
        if !disabled_packs.iter().any(|off| off == &pinned.name) {
            packs_map
                .entry(pinned.name.clone())
                .or_insert_with(|| pinned.manifest.clone());
            pack_dirs
                .entry(pinned.name.clone())
                .or_insert_with(|| pinned.dir.clone());
        }
    }
    let bindings = collide_core::engine::matching_before_status_bindings(&packs_map, target.category);
    if bindings.is_empty() {
        return Ok(());
    }
    let change = collide_core::engine::before_status_change(op, task, target, actor.clone());
    let hook_task = collide_core::engine::hook_task_of(task);
    let run_dir = shared.paths.runs_dir.join(run).join("points");
    let mut point_state: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    for (pack_name, binding, mut entry, handler_name) in bindings {
        if binding.timeout.is_some() {
            entry.timeout = binding.timeout;
        }
        let input = collide_core::hook::HookInput {
            protocol: collide_core::hook::HOOK_PROTOCOL,
            hook: format!("{pack_name}/{handler_name}"),
            pack: pack_name.to_string(),
            workflow: Some(workflow.to_string()),
            board: board.to_string(),
            line: line.to_string(),
            experiment: None,
            run: Some(run.to_string()),
            launch: launch.clone(),
            config: BTreeMap::new(),
            tasks: vec![hook_task.clone()],
            phase: None,
            workspace: None,
            history: Vec::new(),
            state: collide_core::hook::HookState {
                run: BTreeMap::new(),
                workspace: BTreeMap::new(),
                point: point_state.clone(),
            },
            change: Some(change.clone()),
            latest_run: None,
        };
        let req = collide_core::ports::HookRequest {
            kind: collide_core::hook::HookKind::Point,
            entry,
            input,
        };
        let mut exec = crate::hooks::HookExecutor::new(&run_dir).with_line_root(root);
        if let Some(dir) = pack_dirs.get(pack_name) {
            exec = exec.with_pack_dir(dir);
        }
        let result = collide_core::ports::HookRunner::run(&exec, &req).map_err(|error| {
            format!(
                "task.before_status handler `{pack_name}/{handler_name}` failed to run: {error}"
            )
        })?;
        let _ = phases.append_event(
            actor.clone(),
            collide_core::events::EventBody::GateVerdict {
                pack: pack_name.to_string(),
                gate: handler_name.clone(),
                status: result.status,
                run: Some(run.to_string()),
                phase: None,
                point: Some(collide_core::points::Point::TaskBeforeStatus),
                message: result.message.clone(),
            },
        );
        if matches!(
            result.status,
            collide_core::hook::HookStatus::Refused
                | collide_core::hook::HookStatus::Fail
                | collide_core::hook::HookStatus::Error
                | collide_core::hook::HookStatus::Unverified
        ) {
            return Err(if result.message.is_empty() {
                format!(
                    "task.before_status refused by `{pack_name}/{handler_name}` ({:?})",
                    result.status
                )
            } else {
                result.message
            });
        }
        for (k, v) in result.outputs {
            point_state.insert(k, v);
        }
    }
    Ok(())
}

/// `run.diff` (ts-0078-ye): the files a prompt run's branch changed since the commit it started from, and with `path`
/// one file's patch. A run that is not a prompt run, a branch that is gone and a file with no change are `NOT_FOUND`.
fn run_diff(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: RunDiffParams = read_params("run.diff", params)?;
    let diff = shared
        .file_runs
        .diff(&params.run, params.path.as_deref())
        .map_err(|error| match error {
            RunDiffError::NotFound(message) => RpcError::new(code::NOT_FOUND, message),
            RunDiffError::Failed(message) => RpcError::new(code::INTERNAL_ERROR, message),
        })?;
    Ok(serde_json::to_value(diff).expect("a result is JSON"))
}

/// `run.record` (`collide run`, ts-0069-bn): the run's state, its report and failure cause, and one line for each model
/// call, read from the store. A run the daemon has never heard of is `NOT_FOUND`.
fn run_record(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunRecordParams = serde_json::from_value(params.clone()).map_err(|e| {
        RpcError::new(
            code::INVALID_PARAMS,
            format!("the params of run.record are not readable: {e}"),
        )
    })?;
    let run = params.run;
    let imported = shared
        .store
        .imported_session(&run)
        .map_err(store_failed)?;
    let state = match shared.phases.settled_run_state(&run) {
        Some(state) => state,
        None if imported.is_some() => collide_core::state::RunState::Ended {
            outcome: collide_core::non_empty::NonEmpty::new("imported").expect("non-empty"),
        },
        None => {
            return Err(RpcError::new(
                code::NOT_FOUND,
                format!("the daemon has no run {run:?}"),
            ));
        }
    };
    let unreadable = |what: &str, error: crate::store::StoreError| {
        RpcError::new(
            code::INTERNAL_ERROR,
            format!("the {what} of run {run} could not be read: {error}"),
        )
    };
    let now_ns = shared.clocks.read(Clock::Continuous).nanos;
    // Read before the phase ends are: a phase that ends between the two reads as still running, never as part done.
    let running: std::collections::HashSet<String> = shared
        .phases
        .run_phases(&run)
        .into_iter()
        .filter(|(_, state)| {
            !matches!(
                state,
                PhaseState::Paused { .. }
                    | PhaseState::Ended {}
                    | PhaseState::Failed { .. }
                    | PhaseState::Stopped {}
                    | PhaseState::Lost {}
            )
        })
        .map(|(phase, _)| phase)
        .collect();
    let spans = shared
        .store
        .spans(&run)
        .map_err(|e| unreadable("spans", e))?;
    let rows = shared
        .store
        .usage_rows(&run, None)
        .map_err(|e| unreadable("usage", e))?;
    let record = shared
        .store
        .phase_record(&run, &shared.file_runs.phase_of(&run))
        .map_err(|e| unreadable("phase record", e))?
        .unwrap_or_default();
    let guard = shared.file_runs.guard_of(&run);
    let hosts = shared.file_runs.hosts_of(&run);
    let result = RunRecordResult {
        run: run.clone(),
        state,
        failure: record.failure,
        failure_evidence: record.failure_evidence,
        report: record.report,
        workspace: shared
            .file_runs
            .workspace_path(&run)
            .map(|path| path.to_string_lossy().into_owned()),
        wall_ms: crate::run_record::run_wall_ms(&spans, now_ns),
        budget_usd: shared.file_runs.budget_of(&run),
        guard_mode: guard.map(|guard| guard.mode),
        guard_source: guard.map(|guard| guard.source),
        presence: shared.file_runs.presence_of(&run),
        env_removed: shared.file_runs.env_removed_of(&run),
        env_blanked: shared.file_runs.env_blanked_of(&run),
        sessions: shared.file_runs.sessions_of(&run),
        ref_findings: shared.file_runs.ref_findings_of(&run),
        rewound: shared.file_runs.rewound_of(&run),
        handoff_note_path: shared.file_runs.handoff_note_path(&run),
        allowed_hosts: hosts.hosts,
        allowed_hosts_problems: hosts.problems,
        tool_calls: shared
            .store
            .tool_call_count(&run)
            .map_err(|e| unreadable("tool calls", e))?,
        decisions: shared
            .store
            .guard_decisions(&run)
            .map_err(|e| unreadable("decisions", e))?,
        held_hosts: shared
            .phases
            .held_hosts_since(&run)
            .into_iter()
            .map(|(held, since_ms)| HeldHostRecord {
                host: held.host,
                role: held.role,
                since_ms,
            })
            .collect(),
        calls: crate::run_record::recorded_calls(&spans, &rows, now_ns),
        phases: {
            let mut phases = crate::run_record::recorded_phases(
                &spans,
                &shared
                    .store
                    .phase_ends(&run)
                    .map_err(|e| unreadable("phase ends", e))?,
                &running,
            );
            let compactions = shared
                .store
                .compactions(&run)
                .map_err(|e| unreadable("compactions", e))?;
            let cold_returns = shared
                .store
                .cold_returns(&run)
                .map_err(|e| unreadable("cold returns", e))?;
            let findings = shared
                .store
                .findings(&run)
                .map_err(|e| unreadable("findings", e))?;
            let tool_signals = shared
                .store
                .tool_signals(&run)
                .map_err(|e| unreadable("tool signals", e))?;
            crate::run_record::attach_phase_contexts(
                &mut phases,
                &rows,
                &compactions,
                &cold_returns,
                &findings,
                &tool_signals,
            );
            phases
        },
        egress_decisions: {
            crate::egress_log::record_run_egress(&shared.store, &shared.paths.runs_dir, &run)
                .map_err(|e| unreadable("egress decisions", e))?;
            shared
                .store
                .egress_decisions(&run)
                .map_err(|e| unreadable("egress decisions", e))?
                .into_iter()
                .map(|e| RecordedEgressWire {
                    host: e.host,
                    allowed: e.allowed,
                    reason: e.reason,
                    at_ms: e.at_ms,
                })
                .collect()
        },
        grant_checks: {
            let allow_grants = match session.caller() {
                Caller::Desk => false,
                Caller::RunAgent { run: caller } => caller == &run,
                Caller::App | Caller::Cli => true,
            };
            if !allow_grants {
                Vec::new()
            } else {
                let table = shared.grants.lock().unwrap_or_else(|e| e.into_inner());
                table
                    .get(&run)
                    .map(|set| {
                        set.records()
                            .iter()
                            .map(|r| GrantCheckRecordWire {
                                host: r.host.clone(),
                                target: r.target.clone(),
                                effect: effect_to_wire(r.effect),
                                branch: r.branch.clone(),
                                permitted: r.permitted,
                                reason: r.reason.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            }
        },
        warnings: shared
            .store
            .run_warnings(&run)
            .map_err(|e| unreadable("warnings", e))?,
        imported,
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `run.guard` (ts-0246-ft): the guard mode a launch on the board would get and where it comes from, for the launch to
/// show before anything starts. It reads the user's two files only. A board the daemon does not know is `NOT_FOUND`,
/// and a value in a file that is not a guard mode is a `CONFLICT` naming the file, the key and the words, as the
/// start would refuse it.
fn run_guard(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: RunGuardParams = read_params("run.guard", params)?;
    board_root(shared, &params.board)?;
    let lines = shared.config.lines();
    // No code reads a task's author yet (Stage 6c brings the GitHub provider), so no author is untrusted here.
    let facts = crate::guard_mode::facts(
        lines.home(),
        &params.board,
        params.guard_mode,
        params.presence,
        false,
    )
    .map_err(|message| RpcError::new(code::CONFLICT, message))?;
    Ok(serde_json::to_value(facts).expect("a result is JSON"))
}

/// How many runs `run.list` gives when the request names no limit, and the most it gives.
const RUN_PAGE: u32 = 50;
const RUN_PAGE_MAX: u32 = 200;

/// When the phase's agent last wrote output: the time of its log. `None` before the first line.
fn last_output(shared: &Shared, run: &str, phase: &str) -> Option<u64> {
    let key = PhaseKey::new(run, phase).ok()?;
    let log = shared
        .phases
        .phase_dir(&key)
        .join(crate::shim::files::STDOUT_LOG);
    let wrote = std::fs::metadata(log).ok()?;
    if wrote.len() == 0 {
        return None;
    }
    let since = wrote
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// The run as `run.list` and `run.get` give it: its row, its phases from the daemon, the times of their spans from the
/// store, and its workspace folder when it has one.
fn summary_of(
    shared: &Shared,
    row: &RunRow,
) -> Result<(RunSummary, BTreeMap<String, u32>), RpcError> {
    let spans = shared.store.phase_spans(&row.run).map_err(store_failed)?;
    let workspace = shared
        .file_runs
        .workspace_path(&row.run)
        .map(|path| path.to_string_lossy().into_owned());
    let heads = shared.store.phase_heads(&row.run).map_err(store_failed)?;
    let (mut summary, rounds) = summarize(
        row,
        &shared.phases.run_phases(&row.run),
        &spans,
        &heads,
        &shared
            .store
            .usage_rows(&row.run, None)
            .map_err(store_failed)?,
        workspace,
    );
    summary.budget_usd = shared.file_runs.budget_of(&row.run);
    summary.from_desk = shared.file_runs.is_from_desk(&row.run);
    if crate::run_store::is_live(&row.state) {
        summary.last_output_ms = summary
            .phases
            .iter()
            .filter_map(|phase| last_output(shared, &row.run, &phase.name))
            .max();
    }
    summary.warnings = shared.store.run_warnings(&row.run).map_err(store_failed)?;
    summary.config_edits = shared.file_runs.config_edits(&row.run);
    for phase in &mut summary.phases {
        let running = phase
            .instances
            .iter()
            .any(|instance| matches!(instance.state, PhaseState::Running {}));
        if running
            && let Ok(key) = PhaseKey::new(&row.run, &phase.name)
            && shared.phases.is_take_over(&key)
        {
            let attached = shared.terminals.has_view(&shared.phases.socket(&key));
            phase.take_over = Some(if attached {
                collide_core::owner::TakeOverState::Attached {}
            } else {
                collide_core::owner::TakeOverState::Detached {}
            });
        }
        if let Some(session_id) = shared.file_runs.session_id_of(&row.run, &phase.name)
            && let Some(first) = phase.instances.first_mut()
            && first.session_id.is_none()
        {
            first.session_id = Some(session_id);
        }
    }
    // Only from a corpus that is loaded: a list of runs never waits for a board's sources.
    let corpus = summary
        .board
        .as_deref()
        .and_then(|board| shared.corpora.get()?.get(board));
    if let Some(corpus) = corpus {
        corpus.read(|corpus| {
            for task in &mut summary.tasks {
                task.title = corpus.get(&task.key).task.map(|found| found.title);
            }
        });
    }
    Ok((summary, rounds))
}

/// `run.usage` (ts-0562-us): the stored usage of every run, and the limits whose reset is still to come.
fn usage_query(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let UsageQueryParams { since_ms } = read_params("run.usage", params)?;
    let rows = shared
        .store
        .runs(&RunFilter {
            board: None,
            task: None,
            scope: RunScope::All,
            before: None,
            limit: u32::MAX,
        })
        .map_err(store_failed)?;
    let merged = shared.store.merged_runs().map_err(store_failed)?;
    let discarded = shared.store.discarded_runs().map_err(store_failed)?;
    let since_ms = since_ms.unwrap_or(0);
    let mut steps = Vec::new();
    for row in &rows {
        // A run that ended before the range has nothing in it, unless it was merged or discarded in it.
        let last = (merged.get(&row.run).or(discarded.get(&row.run)))
            .copied()
            .or(row.ended_ms);
        if last.is_some_and(|at| at < since_ms) {
            continue;
        }
        // Only from a corpus that is loaded, as a list of runs does.
        let epic = row.board.as_deref().and_then(|board| {
            let corpus = shared.corpora.get()?.get(board)?;
            corpus.read(|corpus| {
                let task = corpus.get(&row.tasks.first()?.key).task?;
                task.epic().map(str::to_string)
            })
        });
        let spans = shared.store.spans(&row.run).map_err(store_failed)?;
        let points = shared.store.usage_points(&row.run).map_err(store_failed)?;
        let run = crate::usage_query::UsageRun {
            row,
            epic,
            merged_ms: merged.get(&row.run).copied(),
            discarded_ms: discarded.get(&row.run).copied(),
        };
        steps.extend(
            crate::usage_query::steps(&run, &spans, &points)
                .into_iter()
                .filter(|step| step.at_ms >= since_ms),
        );
    }
    let now_ms = shared.clocks.read(Clock::Wall).nanos / 1_000_000;
    let limits = shared
        .store
        .agent_limits(i64::try_from(now_ms).unwrap_or(i64::MAX))
        .map_err(store_failed)?
        .into_iter()
        .map(|limit| UsageLimit {
            agent: limit.agent,
            window: limit.window,
            used: limit.used,
            resets_ms: limit.resets_ms.max(0) as u64,
            at_ms: limit.wall_ms.max(0) as u64,
        })
        .collect();
    Ok(serde_json::to_value(UsageQueryResult { steps, limits }).expect("a result is JSON"))
}

/// `run.list` (ts-0076-cw): the runs of the store, newest first, by board, task and scope, a page at a time. A run
/// that has no board (one `run.start_file` made) is in a list that names no board. A page's cursor is the number of its
/// last run's first event, and the next page is the runs opened before it. A board that was not opened is `NOT_FOUND`,
/// and a cursor that is not a number is `INVALID_PARAMS`.
fn run_list(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: RunListParams = read_params("run.list", params)?;
    if let Some(board) = &params.board {
        board_root(shared, board)?;
    }
    let before = params
        .cursor
        .as_deref()
        .map(|cursor| {
            cursor.parse::<u64>().map_err(|_| {
                RpcError::new(
                    code::INVALID_PARAMS,
                    format!("{cursor:?} is not a cursor run.list gave"),
                )
            })
        })
        .transpose()?;
    let limit = params.limit.unwrap_or(RUN_PAGE).clamp(1, RUN_PAGE_MAX);
    // One more than the page, to know whether there is a next one.
    let mut rows = shared
        .store
        .runs(&RunFilter {
            board: params.board.as_deref(),
            task: params.task.as_deref(),
            scope: params.scope,
            before,
            limit: limit + 1,
        })
        .map_err(store_failed)?;
    let more = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    let next_cursor = more
        .then(|| rows.last().map(|row| row.opened_seq.to_string()))
        .flatten();
    let runs = rows
        .iter()
        .map(|row| summary_of(shared, row).map(|(summary, _)| summary))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(serde_json::to_value(RunListResult { runs, next_cursor }).expect("a result is JSON"))
}

/// `run.get`: one run's summary and the phases' rounds. What `run.start` pins at launch (the snapshot, the fingerprint)
/// is not recorded yet, so those are empty; a prompt run's workspace is the built-in one, and that is all its
/// `implementations` say so far. A run the store has no row of is `NOT_FOUND`.
/// `run.calls`: a run's tool calls with their times, from the store ([`crate::tool_calls`]).
fn run_calls(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: RunCallsParams = read_params("run.calls", params)?;
    let run = &params.run;
    if shared.phases.settled_run_state(run).is_none()
        && shared.store.imported_session(run).map_err(store_failed)?.is_none()
    {
        return Err(RpcError::new(
            code::NOT_FOUND,
            format!("the daemon has no run {run:?}"),
        ));
    }
    let unreadable = |error: crate::store::StoreError| {
        RpcError::new(
            code::INTERNAL_ERROR,
            format!("the tool calls of run {run} could not be read: {error}"),
        )
    };
    let calls = shared.store.tool_calls(run).map_err(unreadable)?;
    let phases = shared.store.phase_spans(run).map_err(unreadable)?;
    let result = crate::tool_calls::answer(&params, calls, &phases);
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `run.optimize` (ts-0448-az): launches the board's Claude agent read-only to propose faster ways to run a step,
/// leaving both the repo and the store of runs unchanged. Completion arrives on `run.optimize_done`.
fn run_optimize(
    shared: &Shared,
    conn_id: u64,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunOptimizeParams = read_params("run.optimize", params)?;
    refuse_run_agent(session, "run Optimize")?;
    if session.defaults() {
        return Err(refused_in_defaults("run.optimize"));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let board_root = PathBuf::from(board_root(shared, &params.board)?);
    if shared.phases.settled_run_state(&params.run).is_none() {
        return Err(RpcError::new(
            code::NOT_FOUND,
            format!("the daemon has no run {:?}", params.run),
        ));
    }
    let board_ref = Some(BoardRef {
        id: &params.board,
        root: &board_root,
    });
    let ask_agent_id = match shared.config.get(
        &ConfigGetParams {
            board: Some(params.board.clone()),
            key: Some("ask.agent".to_string()),
            profile: None,
            with_problems: false,
        },
        board_ref,
        &tools_path(shared),
    ) {
        Ok(read) => read
            .entries
            .into_iter()
            .find(|e| e.key == "ask.agent")
            .and_then(|e| e.value)
            .and_then(|v| v.as_str().map(String::from))
            .unwrap_or_else(|| collide_core::settings::BUILTIN_AGENT_ID.to_string()),
        Err(GetError::NotFound(_)) => collide_core::settings::BUILTIN_AGENT_ID.to_string(),
        Err(GetError::Refused(message)) => return Err(RpcError::new(code::CONFLICT, message)),
    };
    let agent = ask_agent(shared, &params.board, &board_root, &ask_agent_id)?;
    if !matches!(agent.entry.kind, None | Some(AgentKind::ClaudeCode)) {
        return Err(RpcError::new(
            code::CONFLICT,
            format!(
                "Optimize requires a Claude Code agent entry (`{}` is `{}`)",
                agent.id,
                agent.entry.kind.map_or("unknown", AgentKind::as_str)
            ),
        ));
    }
    let unreadable = |error: crate::store::StoreError| {
        RpcError::new(
            code::INTERNAL_ERROR,
            format!("the tool calls of run {} could not be read: {error}", params.run),
        )
    };
    let calls = shared.store.tool_calls(&params.run).map_err(unreadable)?;
    let spans = shared.store.phase_spans(&params.run).map_err(unreadable)?;
    let (facts, prompt) = build_step_facts(
        &params.run,
        params.phase.as_deref(),
        &params.step,
        params.tool.as_deref(),
        &calls,
        &spans,
    );
    let (budget_usd, budget_from_repo) = resolve_optimize_budget(&agent, params.no_spend_cap);
    let timeout = resolve_optimize_timeout(&agent, params.no_time_limit);
    let model = agent
        .entry
        .model
        .clone()
        .unwrap_or_else(|| "haiku".to_string());
    let optimize_id = format!(
        "opt-{}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis()),
        shared.next_connection.fetch_add(1, Ordering::SeqCst)
    );
    let live = shared
        .optimizes
        .admit(&optimize_id, conn_id)
        .ok_or_else(|| RpcError::new(code::CONFLICT, "optimize id collision"))?;
    let host = OptimizeHost {
        secrets: shared.secrets.clone(),
        base: {
            let env = shared.env.clone();
            let wait = shared.capture.timeout + CAPTURE_WAIT_MARGIN;
            Arc::new(move || wait_for_environment(&env, wait))
        },
        home: shared.config.lines().home().map(Path::to_path_buf),
        optimizes_dir: optimizes_dir_beside(&shared.paths.runs_dir),
        log: {
            let log = shared.log.clone();
            Arc::new(move |text| log.line(text))
        },
    };
    let plan = OptimizePlan {
        optimize_id: optimize_id.clone(),
        board: params.board,
        board_root,
        run: params.run,
        phase: params.phase,
        step: params.step,
        facts: facts.clone(),
        prompt,
        agent: agent.clone(),
        no_spend_cap: params.no_spend_cap,
        no_time_limit: params.no_time_limit,
        web_search: params.web_search,
    };
    let hub = shared.hub.clone();
    let sink = Arc::new(move |outcome| {
        hub.publish_optimize(outcome);
    });
    spawn_optimize(host, shared.optimizes.clone(), live, plan, sink).map_err(|error| {
        RpcError::new(
            code::INTERNAL_ERROR,
            format!("the optimize worker was not started: {error}"),
        )
    })?;
    Ok(serde_json::to_value(RunOptimizeResult {
        optimize_id,
        agent: agent.id,
        model,
        budget_usd,
        budget_from_repo,
        timeout_s: timeout.map(|d| d.as_secs()),
        web_search: params.web_search,
        facts,
    })
    .expect("a result is JSON"))
}

/// `run.optimize_cancel` (ts-0448-az): cancels a running Optimize agent. Unknown or finished ids return `Ack`.
fn run_optimize_cancel(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunOptimizeCancelParams = read_params("run.optimize_cancel", params)?;
    refuse_run_agent(session, "cancel Optimize")?;
    if session.defaults() {
        return Err(refused_in_defaults("run.optimize_cancel"));
    }
    shared.optimizes.cancel(&params.optimize_id);
    Ok(serde_json::to_value(Ack {}).expect("an Ack is JSON"))
}

/// `run.output`: a page of the output of one phase of a run, from the shim's journal ([`crate::run_output`]). It reads
/// the same for a finished run.
fn run_output(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: RunOutputParams = read_params("run.output", params)?;
    if params.instance.is_some() {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            "no phase has more than one instance yet, so leave `instance` out",
        ));
    }
    let key = PhaseKey::new(&params.run, &params.phase)
        .map_err(|error| RpcError::new(code::INVALID_PARAMS, error.to_string()))?;
    let page = crate::run_output::page(
        &shared.phases.phase_dir(&key),
        params.from,
        params.before,
        params.limit,
    )
    .map_err(|message| RpcError::new(code::INTERNAL_ERROR, message))?;
    Ok(serde_json::to_value(page).expect("a result is JSON"))
}

fn run_get(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: RunGetParams = read_params("run.get", params)?;
    let row = shared
        .store
        .run(&params.run)
        .map_err(store_failed)?
        .ok_or_else(|| {
            RpcError::new(
                code::NOT_FOUND,
                format!("the daemon has no run {:?}", params.run),
            )
        })?;
    let (summary, rounds) = summary_of(shared, &row)?;
    let result = RunGetResult {
        summary,
        snapshot_commit: String::new(),
        launch: BTreeMap::new(),
        implementations: if shared.file_runs.is_prompt_run(&params.run) {
            BTreeMap::from([("workspace".to_string(), "builtin".to_string())])
        } else {
            BTreeMap::new()
        },
        rounds,
        fingerprint: BTreeMap::new(),
        annotations: Vec::new(),
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

fn resolve_caller_session(shared: &Shared, session: &Session) -> Result<String, RpcError> {
    match session.caller_session() {
        CallerSession::Desk { session } => Ok(session.clone()),
        CallerSession::Run { run } => match shared.file_runs.run_mode(run) {
            Some(collide_core::owner::RunMode::Interactive) => Ok(run.clone()),
            Some(collide_core::owner::RunMode::Headless) => Err(RpcError::new(
                code::NOT_PERMITTED,
                format!(
                    "run {run} is a workflow run, not an interactive session; only the Desk, a planning session, or a New session has a session queue"
                ),
            )),
            None => Err(RpcError::new(
                code::NOT_PERMITTED,
                format!(
                    "run {run} is not a live interactive session; only the Desk, a planning session, or a New session has a session queue"
                ),
            )),
        },
        CallerSession::UnknownDesk => Err(RpcError::new(
            code::NOT_PERMITTED,
            "the Desk session could not be identified from its process tree",
        )),
        CallerSession::None => Err(RpcError::new(
            code::NOT_PERMITTED,
            "session queue commands must run inside an interactive session (the Desk, a planning session, or a New session)",
        )),
    }
}

fn session_queue_rpc_error(error: crate::session_queue::SessionQueueError) -> RpcError {
    use crate::session_queue::SessionQueueError;
    let code = match error {
        SessionQueueError::Invalid(_) => code::INVALID_PARAMS,
        SessionQueueError::NotFound(_) => code::NOT_FOUND,
        SessionQueueError::Conflict(_) => code::CONFLICT,
        SessionQueueError::Store(_) => code::INTERNAL_ERROR,
    };
    RpcError::new(code, error.to_string())
}

fn session_queue_now_ms(shared: &Shared) -> u64 {
    shared.clocks.read(Clock::Wall).nanos / 1_000_000
}

fn session_queue_add(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: SessionQueueAddParams = read_params("session_queue.add", params)?;
    let owner = resolve_caller_session(shared, session)?;
    let queue = crate::session_queue::SessionQueue::new(shared.store.clone());
    let entry = queue
        .add(
            &owner,
            params.task.as_deref(),
            &params.text,
            session_queue_now_ms(shared),
        )
        .map_err(session_queue_rpc_error)?;
    Ok(serde_json::to_value(SessionQueueEntryResult { entry }).expect("a result is JSON"))
}

fn session_queue_next(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let _: SessionQueueNextParams = read_params("session_queue.next", params)?;
    let owner = resolve_caller_session(shared, session)?;
    let queue = crate::session_queue::SessionQueue::new(shared.store.clone());
    let entry = queue
        .next(&owner, session_queue_now_ms(shared))
        .map_err(session_queue_rpc_error)?;
    Ok(serde_json::to_value(SessionQueueNextResult { entry }).expect("a result is JSON"))
}

fn session_queue_done(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: SessionQueueDoneParams = read_params("session_queue.done", params)?;
    let owner = resolve_caller_session(shared, session)?;
    let queue = crate::session_queue::SessionQueue::new(shared.store.clone());
    let entry = queue
        .done(&owner, params.id.as_deref(), session_queue_now_ms(shared))
        .map_err(session_queue_rpc_error)?;
    Ok(serde_json::to_value(SessionQueueEntryResult { entry }).expect("a result is JSON"))
}

fn session_queue_list(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let _: SessionQueueListParams = read_params("session_queue.list", params)?;
    let owner = resolve_caller_session(shared, session)?;
    let queue = crate::session_queue::SessionQueue::new(shared.store.clone());
    let entries = queue.list(&owner).map_err(session_queue_rpc_error)?;
    Ok(serde_json::to_value(SessionQueueListResult {
        session: owner,
        entries,
    })
    .expect("a result is JSON"))
}

fn up_next_rpc_error(error: crate::up_next::UpNextError) -> RpcError {
    use crate::up_next::UpNextError;
    match error {
        UpNextError::Invalid(m) => RpcError::new(code::INVALID_PARAMS, m),
        UpNextError::NotFound(m) => RpcError::new(code::NOT_FOUND, m),
        UpNextError::Conflict(m) => RpcError::new(code::CONFLICT, m),
        UpNextError::Store(m) => RpcError::new(code::INTERNAL_ERROR, m),
    }
}

fn up_next_now_ms(shared: &Shared) -> u64 {
    shared.clocks.read(Clock::Wall).nanos / 1_000_000
}

fn up_next_paused_items(shared: &Shared, board: Option<&str>) -> Vec<QueueItem> {
    let svc = crate::up_next::UpNext::new(shared.store.clone());
    match svc.paused_queue_items(board) {
        Ok(items) => items,
        Err(err) => {
            shared
                .log
                .line(&format!("queue.list: failed to read paused Up next lists: {err}"));
            Vec::new()
        }
    }
}

fn up_next_queue_id(board: &str) -> String {
    format!("{}{board}", crate::up_next::QUEUE_ITEM_PREFIX)
}

fn queue_item_count(shared: &Shared) -> u32 {
    let count = shared.file_runs.queue_items(None).len()
        + source_check_items(shared, None).len()
        + status_check_items(shared, None).len()
        + questions_keep_items(shared, None).len()
        + up_next_paused_items(shared, None).len();
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn publish_queue_changed(shared: &Shared, added: Vec<String>, removed: Vec<String>) {
    shared.hub.publish_queue(QueueChanged {
        count: queue_item_count(shared),
        added,
        removed,
    });
}

fn pause_up_next(
    shared: &Shared,
    svc: &crate::up_next::UpNext,
    board: &str,
    seq: i64,
    reason: &str,
    run_id: Option<&str>,
    now_ms: u64,
    was_paused: bool,
) -> Result<(), RpcError> {
    svc.pause(board, seq, reason, run_id, now_ms)
        .map_err(up_next_rpc_error)?;
    if !was_paused {
        publish_queue_changed(shared, vec![up_next_queue_id(board)], Vec::new());
    }
    Ok(())
}

fn paused_entry_group_id(
    svc: &crate::up_next::UpNext,
    board: &str,
    target_id: Option<&str>,
) -> Option<String> {
    let list = svc.list(board).ok()?;
    let entry_id = target_id.or(list.paused_entry.as_deref())?;
    list.entries
        .iter()
        .find(|e| e.id == entry_id)
        .and_then(|e| e.group_id.clone())
}

fn reset_group_unmerged(shared: &Shared, group_id: &str) {
    let path = shared.paths.runs_dir.with_file_name("groups.json");
    let _guard = shared
        .persist_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut groups: Vec<PersistedGroup> = match load_json_or_err(&path) {
        Ok(g) => g,
        Err(err) => {
            shared
                .log
                .line(&format!("up_next.resume: failed to read groups.json: {err}"));
            return;
        }
    };
    let mut changed = false;
    if let Some(group) = groups.iter_mut().find(|g| g.id == group_id) {
        for st in group.state.states.values_mut() {
            if matches!(st, crate::group_run::GroupItemState::Unmerged { .. }) {
                *st = crate::group_run::GroupItemState::Pending;
                changed = true;
            }
        }
    }
    if changed && let Err(err) = atomic_write_json(&path, &groups) {
        shared
            .log
            .line(&format!("up_next.resume: failed to write groups.json: {err}"));
    }
}

fn remove_group_record(shared: &Shared, group_id: &str, context: &str) {
    let path = shared.paths.runs_dir.with_file_name("groups.json");
    let _guard = shared
        .persist_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut groups: Vec<PersistedGroup> = match load_json_or_err(&path) {
        Ok(g) => g,
        Err(err) => {
            shared
                .log
                .line(&format!("{context}: failed to read groups.json: {err}"));
            return;
        }
    };
    let before = groups.len();
    groups.retain(|g| g.id != group_id);
    if groups.len() != before
        && let Err(err) = atomic_write_json(&path, &groups)
    {
        shared
            .log
            .line(&format!("{context}: failed to write groups.json: {err}"));
    }
}

fn up_next_paused_answer(
    shared: &Shared,
    params: &QueueAnswerParams,
) -> Option<Result<serde_json::Value, RpcError>> {
    let board = crate::up_next::board_of_queue_item(&params.item)?;
    if !matches!(
        params.answer,
        QueueAnswer::Resume {} | QueueAnswer::Proceed {} | QueueAnswer::Discard {}
    ) {
        return Some(Err(RpcError::new(
            code::INVALID_PARAMS,
            "a paused Up next list takes Resume, Proceed (skip) or Discard (remove)",
        )));
    }
    let svc = crate::up_next::UpNext::new(shared.store.clone());
    let now_ms = up_next_now_ms(shared);
    let (was_paused, list_result) = {
        let _advance_guard = shared
            .group_advance_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let was_paused = svc.list(board).is_ok_and(|l| l.paused);
        let (resume_group_id, remove_group_id, outcome) = match &params.answer {
            QueueAnswer::Resume {} => (
                paused_entry_group_id(&svc, board, None),
                None,
                svc.resume(board, None, now_ms),
            ),
            QueueAnswer::Proceed {} => (
                None,
                paused_entry_group_id(&svc, board, None),
                svc.skip(board, None, now_ms),
            ),
            QueueAnswer::Discard {} => match svc.list(board) {
                Ok(list) => match list.paused_entry.as_deref() {
                    Some(entry_id) => (
                        None,
                        paused_entry_group_id(&svc, board, Some(entry_id)),
                        svc.remove(board, entry_id, now_ms),
                    ),
                    None => (None, None, svc.resume(board, None, now_ms)),
                },
                Err(err) => (None, None, Err(err)),
            },
            _ => unreachable!("checked above"),
        };
        if outcome.is_ok() {
            if let Some(group_id) = resume_group_id.as_deref() {
                reset_group_unmerged(shared, group_id);
            }
            if let Some(group_id) = remove_group_id.as_deref() {
                remove_group_record(shared, group_id, "queue.answer");
            }
        }
        (was_paused, outcome)
    };
    Some(
        list_result
            .map(|list| {
                if was_paused && !list.paused {
                    publish_queue_changed(shared, Vec::new(), vec![up_next_queue_id(board)]);
                }
                serde_json::to_value(QueueAnswerResult::Done {}).expect("a result is JSON")
            })
            .map_err(up_next_rpc_error),
    )
}

fn up_next_add(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("up_next.add"));
    }
    refuse_agent(session, "add to Up next")?;
    let params: UpNextAddParams = read_params("up_next.add", params)?;
    let svc = crate::up_next::UpNext::new(shared.store.clone());
    let entry = svc
        .add(crate::up_next::AddRequest {
            board: params.board,
            tasks: params.tasks,
            kind: params.kind,
            label: params.label,
            blocked_by: params.blocked_by,
            mode: params.mode,
            workflow: params.workflow,
            added_by: collide_core::owner::UpNextAddedBy::Person,
            now_ms: up_next_now_ms(shared),
        })
        .map_err(up_next_rpc_error)?;
    Ok(serde_json::to_value(UpNextEntryResult { entry }).expect("a result is JSON"))
}

fn up_next_list(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    refuse_agent(session, "list Up next")?;
    let params: UpNextListParams = read_params("up_next.list", params)?;
    let svc = crate::up_next::UpNext::new(shared.store.clone());
    let list = svc.list(&params.board).map_err(up_next_rpc_error)?;
    Ok(serde_json::to_value(UpNextListResult { list }).expect("a result is JSON"))
}

fn up_next_move(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("up_next.move"));
    }
    refuse_agent(session, "reorder Up next")?;
    let params: UpNextMoveParams = read_params("up_next.move", params)?;
    let svc = crate::up_next::UpNext::new(shared.store.clone());
    let list = svc
        .move_entry(&params.board, &params.id, params.position, up_next_now_ms(shared))
        .map_err(up_next_rpc_error)?;
    Ok(serde_json::to_value(UpNextListResult { list }).expect("a result is JSON"))
}

fn up_next_remove(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("up_next.remove"));
    }
    refuse_agent(session, "remove from Up next")?;
    let params: UpNextRemoveParams = read_params("up_next.remove", params)?;
    let svc = crate::up_next::UpNext::new(shared.store.clone());
    let (was_paused, list) = {
        let _advance_guard = shared
            .group_advance_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let was_paused = svc.list(&params.board).is_ok_and(|l| l.paused);
        let remove_group_id =
            paused_entry_group_id(&svc, &params.board, Some(&params.id));
        let list = svc
            .remove(&params.board, &params.id, up_next_now_ms(shared))
            .map_err(up_next_rpc_error)?;
        if let Some(group_id) = remove_group_id.as_deref() {
            remove_group_record(shared, group_id, "up_next.remove");
        }
        (was_paused, list)
    };
    if was_paused && !list.paused {
        publish_queue_changed(shared, Vec::new(), vec![up_next_queue_id(&params.board)]);
    }
    Ok(serde_json::to_value(UpNextListResult { list }).expect("a result is JSON"))
}

fn up_next_set_options(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("up_next.set_options"));
    }
    refuse_agent(session, "change Up next options")?;
    let params: UpNextSetOptionsParams = read_params("up_next.set_options", params)?;
    let svc = crate::up_next::UpNext::new(shared.store.clone());
    let list = svc
        .set_options(&params.board, params.overlap, params.cap, up_next_now_ms(shared))
        .map_err(up_next_rpc_error)?;
    Ok(serde_json::to_value(UpNextListResult { list }).expect("a result is JSON"))
}

fn up_next_resume(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("up_next.resume"));
    }
    refuse_agent(session, "resume Up next")?;
    let params: UpNextResumeParams = read_params("up_next.resume", params)?;
    let svc = crate::up_next::UpNext::new(shared.store.clone());
    let (was_paused, list) = {
        let _advance_guard = shared
            .group_advance_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let was_paused = svc.list(&params.board).is_ok_and(|l| l.paused);
        let resume_group_id =
            paused_entry_group_id(&svc, &params.board, params.id.as_deref());
        let list = svc
            .resume(&params.board, params.id.as_deref(), up_next_now_ms(shared))
            .map_err(up_next_rpc_error)?;
        if let Some(group_id) = resume_group_id.as_deref() {
            reset_group_unmerged(shared, group_id);
        }
        (was_paused, list)
    };
    if was_paused && !list.paused {
        publish_queue_changed(shared, Vec::new(), vec![up_next_queue_id(&params.board)]);
    }
    Ok(serde_json::to_value(UpNextListResult { list }).expect("a result is JSON"))
}

fn up_next_skip(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("up_next.skip"));
    }
    refuse_agent(session, "skip an Up next entry")?;
    let params: UpNextSkipParams = read_params("up_next.skip", params)?;
    let svc = crate::up_next::UpNext::new(shared.store.clone());
    let (was_paused, list) = {
        let _advance_guard = shared
            .group_advance_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let was_paused = svc.list(&params.board).is_ok_and(|l| l.paused);
        let remove_group_id =
            paused_entry_group_id(&svc, &params.board, params.id.as_deref());
        let list = svc
            .skip(&params.board, params.id.as_deref(), up_next_now_ms(shared))
            .map_err(up_next_rpc_error)?;
        if let Some(group_id) = remove_group_id.as_deref() {
            remove_group_record(shared, group_id, "up_next.skip");
        }
        (was_paused, list)
    };
    if was_paused && !list.paused {
        publish_queue_changed(shared, Vec::new(), vec![up_next_queue_id(&params.board)]);
    }
    Ok(serde_json::to_value(UpNextListResult { list }).expect("a result is JSON"))
}

fn is_commit_on_head(repo_root: &str, commit: &str) -> bool {
    std::process::Command::new("git")
        .args(["-C", repo_root, "merge-base", "--is-ancestor", commit, "HEAD"])
        .status()
        .is_ok_and(|s| s.success())
}

fn load_discarded_runs(shared: &Shared, context: &str) -> std::collections::HashMap<String, u64> {
    match shared.store.discarded_runs() {
        Ok(map) => map,
        Err(err) => {
            shared
                .log
                .line(&format!("{context}: failed to read discarded runs: {err}"));
            std::collections::HashMap::new()
        }
    }
}

fn probe_run_status(
    shared: &Shared,
    root: Option<&str>,
    discarded: &std::collections::HashMap<String, u64>,
    run_id: &str,
) -> crate::up_next::RunProbe {
    use crate::up_next::RunProbe;
    match shared.store.last_merge_commit(run_id) {
        Ok(Some(commit)) => {
            if root.is_some_and(|r| is_commit_on_head(r, &commit)) {
                return RunProbe::Merged {
                    commit: Some(commit),
                };
            }
        }
        Ok(None) => {}
        Err(err) => {
            shared.log.line(&format!(
                "up_next: failed to read merge commit for run {run_id}: {err}"
            ));
        }
    }
    if discarded.contains_key(run_id) {
        return RunProbe::Stopped {
            reason: "run discarded".to_string(),
        };
    }
    let state = shared.phases.settled_run_state(run_id).or_else(|| {
        match shared.store.run_state(run_id) {
            Ok(st) => st,
            Err(err) => {
                shared.log.line(&format!(
                    "up_next: failed to read state for run {run_id}: {err}"
                ));
                None
            }
        }
    });
    match state {
        Some(collide_core::state::RunState::Failed {}) => RunProbe::Failed {
            reason: "run failed".to_string(),
        },
        Some(collide_core::state::RunState::Stopped {}) => RunProbe::Stopped {
            reason: "run stopped".to_string(),
        },
        _ => RunProbe::Active,
    }
}

fn reconcile_group_running(
    shared: &Shared,
    root: Option<&str>,
    discarded: &std::collections::HashMap<String, u64>,
    group: &mut PersistedGroup,
) -> bool {
    let running_keys: Vec<(String, String)> = group
        .state
        .states
        .iter()
        .filter_map(|(k, st)| match st {
            crate::group_run::GroupItemState::Running { run } => Some((k.clone(), run.clone())),
            _ => None,
        })
        .collect();
    let mut changed = false;
    for (key, run_id) in running_keys {
        match probe_run_status(shared, root, discarded, &run_id) {
            crate::up_next::RunProbe::Merged {
                commit: Some(commit),
            } => {
                group.state.mark_merged(&key, commit);
                changed = true;
            }
            crate::up_next::RunProbe::Merged { commit: None } => {}
            crate::up_next::RunProbe::Failed { reason }
            | crate::up_next::RunProbe::Stopped { reason } => {
                group.state.mark_unmerged(&key, reason);
                changed = true;
            }
            crate::up_next::RunProbe::Active => {}
        }
    }
    changed
}

fn probe_group_state(
    shared: &Shared,
    root: Option<&str>,
    discarded: &std::collections::HashMap<String, u64>,
    group: &PersistedGroup,
) -> crate::up_next::RunProbe {
    use crate::up_next::RunProbe;
    let mut last_commit = None;
    let mut all_merged = !group.state.states.is_empty();
    for st in group.state.states.values() {
        match st {
            crate::group_run::GroupItemState::Merged { commit } => {
                if !root.is_some_and(|r| is_commit_on_head(r, commit)) {
                    all_merged = false;
                } else {
                    last_commit = Some(commit.clone());
                }
            }
            crate::group_run::GroupItemState::Unmerged { reason } => {
                return RunProbe::Failed {
                    reason: reason.clone(),
                };
            }
            crate::group_run::GroupItemState::Running { run } => {
                match probe_run_status(shared, root, discarded, run) {
                    RunProbe::Failed { reason } => return RunProbe::Failed { reason },
                    RunProbe::Stopped { reason } => return RunProbe::Stopped { reason },
                    RunProbe::Merged {
                        commit: Some(commit),
                    } => {
                        last_commit = Some(commit);
                    }
                    RunProbe::Merged { commit: None } | RunProbe::Active => {
                        all_merged = false;
                    }
                }
            }
            crate::group_run::GroupItemState::Pending => {
                all_merged = false;
            }
        }
    }
    if all_merged {
        RunProbe::Merged {
            commit: last_commit,
        }
    } else {
        RunProbe::Active
    }
}

fn probe_up_next_entry(
    shared: &Shared,
    root: Option<&str>,
    discarded: &std::collections::HashMap<String, u64>,
    groups: &[PersistedGroup],
    entry: &collide_core::owner::UpNextEntry,
) -> crate::up_next::RunProbe {
    use crate::up_next::RunProbe;
    if let Some(run_id) = entry.run_id.as_deref() {
        return probe_run_status(shared, root, discarded, run_id);
    }
    if let Some(group_id) = entry.group_id.as_deref()
        && let Some(group) = groups.iter().find(|g| g.id == group_id)
    {
        return probe_group_state(shared, root, discarded, group);
    }
    RunProbe::Active
}

/// Launches ready `Pending` tasks in an existing persisted group without holding `persist_lock`.
/// Returns `Ok(None)` on success, `Ok(Some(reason))` if a launch was refused (leaving that task `Pending`).
fn launch_existing_group_ready(
    shared: &Shared,
    path: &Path,
    group_id: &str,
    board: &str,
    root: &str,
    workflow: Option<&str>,
) -> Result<Option<String>, RpcError> {
    let to_launch: Vec<String> = {
        let _guard = shared
            .persist_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let groups: Vec<PersistedGroup> =
            load_json_or_err(path).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        let Some(group) = groups.iter().find(|g| g.id == group_id) else {
            return Ok(None);
        };
        group.state.next_to_start(|c| is_commit_on_head(root, c))
    };
    if to_launch.is_empty() {
        return Ok(None);
    }
    let mut started: Vec<(String, String)> = Vec::new();
    let mut refused: Option<String> = None;
    for key in to_launch {
        let start = RunStartParams {
            board: board.to_string(),
            tasks: vec![key.clone()],
            workflow: workflow.map(str::to_string),
            line: None,
            launch: BTreeMap::new(),
            profile: None,
            view: None,
            mode: Default::default(),
            budget_usd: None,
            guard_mode: None,
            presence: Default::default(),
            approved_external: Vec::new(),
        };
        match shared
            .file_runs
            .start_quick(&shared.phases, &start, root, false)
        {
            Ok(run_id) => started.push((key, run_id)),
            Err(problems) => {
                let reason = problems
                    .into_iter()
                    .map(|p| p.message)
                    .collect::<Vec<_>>()
                    .join("; ");
                refused = Some(format!("refused: {reason}"));
                break;
            }
        }
    }
    if !started.is_empty() {
        let _guard = shared
            .persist_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut groups: Vec<PersistedGroup> =
            load_json_or_err(path).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        if let Some(group) = groups.iter_mut().find(|g| g.id == group_id) {
            for (key, run_id) in started {
                group.state.mark_running(&key, run_id);
            }
        }
        atomic_write_json(path, &groups)
            .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    }
    Ok(refused)
}

fn up_next_advance(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("up_next.advance"));
    }
    refuse_agent(session, "advance Up next")?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let params: UpNextAdvanceParams = read_params("up_next.advance", params)?;
    let _advance_guard = shared
        .group_advance_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let svc = crate::up_next::UpNext::new(shared.store.clone());
    let now_ms = up_next_now_ms(shared);
    let root = board_root(shared, &params.board).ok();
    let groups_path = shared.paths.runs_dir.with_file_name("groups.json");
    let discarded = load_discarded_runs(shared, "up_next.advance");

    let current = svc.list(&params.board).map_err(up_next_rpc_error)?;
    let was_paused = current.paused;
    let active_group_ids: std::collections::BTreeSet<String> = current
        .entries
        .iter()
        .filter(|e| e.status == collide_core::owner::UpNextStatus::Running)
        .filter_map(|e| e.group_id.clone())
        .collect();

    let groups: Vec<PersistedGroup> = {
        let _guard = shared
            .persist_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut groups: Vec<PersistedGroup> = load_json_or_err(&groups_path)
            .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        let mut groups_changed = false;
        for group in &mut groups {
            if active_group_ids.contains(&group.id)
                && reconcile_group_running(shared, root.as_deref(), &discarded, group)
            {
                groups_changed = true;
            }
        }
        if groups_changed {
            atomic_write_json(&groups_path, &groups)
                .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        }
        groups
    };

    let reconciled = crate::up_next::reconcile_running(&current, |entry| {
        probe_up_next_entry(shared, root.as_deref(), &discarded, &groups, entry)
    });
    for (seq, commit) in reconciled.landed {
        svc.mark_landed(&params.board, seq, commit.as_deref(), now_ms)
            .map_err(up_next_rpc_error)?;
    }
    if let Some((seq, reason, run_id)) = reconciled.paused {
        pause_up_next(
            shared,
            &svc,
            &params.board,
            seq,
            &reason,
            run_id.as_deref(),
            now_ms,
            was_paused,
        )?;
        let list = svc.list(&params.board).map_err(up_next_rpc_error)?;
        return Ok(serde_json::to_value(UpNextListResult { list }).expect("a result is JSON"));
    }

    // Advance pending member tasks of still-running group entries up to their cap.
    let current = svc.list(&params.board).map_err(up_next_rpc_error)?;
    if !current.paused
        && let Some(r) = root.as_deref()
    {
        for entry in &current.entries {
            if entry.status != collide_core::owner::UpNextStatus::Running
                || entry.kind != collide_core::owner::UpNextKind::Group
            {
                continue;
            }
            let Some(group_id) = entry.group_id.as_deref() else {
                continue;
            };
            let Ok(seq) = crate::up_next::parse_entry_id(&entry.id) else {
                continue;
            };
            if let Some(reason) = launch_existing_group_ready(
                shared,
                &groups_path,
                group_id,
                &params.board,
                r,
                entry.workflow.as_deref(),
            )? {
                pause_up_next(
                    shared,
                    &svc,
                    &params.board,
                    seq,
                    &reason,
                    None,
                    now_ms,
                    was_paused,
                )?;
                let list = svc.list(&params.board).map_err(up_next_rpc_error)?;
                return Ok(
                    serde_json::to_value(UpNextListResult { list }).expect("a result is JSON")
                );
            }
        }
    }

    let current = svc.list(&params.board).map_err(up_next_rpc_error)?;
    let to_start = crate::up_next::next_to_start(&current);
    if to_start.is_empty() {
        return Ok(
            serde_json::to_value(UpNextListResult { list: current }).expect("a result is JSON")
        );
    }

    let root = match root {
        Some(r) => r,
        None => {
            if let Some(first_id) = to_start.first()
                && let Ok(seq) = crate::up_next::parse_entry_id(first_id)
            {
                pause_up_next(
                    shared,
                    &svc,
                    &params.board,
                    seq,
                    &format!("board {} is not available", params.board),
                    None,
                    now_ms,
                    was_paused,
                )?;
            }
            let list = svc.list(&params.board).map_err(up_next_rpc_error)?;
            return Ok(serde_json::to_value(UpNextListResult { list }).expect("a result is JSON"));
        }
    };

    for entry_id in to_start {
        let Some(entry) = current.entries.iter().find(|e| e.id == entry_id) else {
            continue;
        };
        let Ok(seq) = crate::up_next::parse_entry_id(&entry.id) else {
            continue;
        };
        match entry.kind {
            collide_core::owner::UpNextKind::Task => {
                let Some(task) = entry.tasks.first() else {
                    pause_up_next(
                        shared,
                        &svc,
                        &params.board,
                        seq,
                        "entry has no task",
                        None,
                        now_ms,
                        was_paused,
                    )?;
                    break;
                };
                let start = RunStartParams {
                    board: params.board.clone(),
                    tasks: vec![task.clone()],
                    workflow: entry.workflow.clone(),
                    line: None,
                    launch: BTreeMap::new(),
                    profile: None,
                    view: None,
                    mode: Default::default(),
                    budget_usd: None,
                    guard_mode: None,
                    presence: Default::default(),
                    approved_external: Vec::new(),
                };
                match shared
                    .file_runs
                    .start_quick(&shared.phases, &start, &root, false)
                {
                    Ok(run_id) => {
                        svc.mark_running(&params.board, &entry.id, Some(&run_id), None, now_ms)
                            .map_err(up_next_rpc_error)?;
                    }
                    Err(problems) => {
                        let reason = problems
                            .into_iter()
                            .map(|p| p.message)
                            .collect::<Vec<_>>()
                            .join("; ");
                        pause_up_next(
                            shared,
                            &svc,
                            &params.board,
                            seq,
                            &format!("refused: {reason}"),
                            None,
                            now_ms,
                            was_paused,
                        )?;
                        break;
                    }
                }
            }
            collide_core::owner::UpNextKind::Group => {
                // If this entry already has a persisted group (e.g. resumed after partial refusal or failure),
                // reconcile and continue that group instead of creating a duplicate group/run.
                if let Some(existing_gid) = entry.group_id.as_deref() {
                    let existing_probe: Option<crate::up_next::RunProbe> = {
                        let _guard = shared
                            .persist_lock
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        let mut groups: Vec<PersistedGroup> = load_json_or_err(&groups_path)
                            .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
                        if let Some(group) = groups.iter_mut().find(|g| g.id == existing_gid) {
                            let changed = reconcile_group_running(
                                shared,
                                Some(&root),
                                &discarded,
                                group,
                            );
                            let probe = probe_group_state(shared, Some(&root), &discarded, group);
                            if changed {
                                atomic_write_json(&groups_path, &groups)
                                    .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
                            }
                            Some(probe)
                        } else {
                            None
                        }
                    };
                    if let Some(probe) = existing_probe {
                        match probe {
                            crate::up_next::RunProbe::Merged { commit } => {
                                svc.mark_landed(&params.board, seq, commit.as_deref(), now_ms)
                                    .map_err(up_next_rpc_error)?;
                                continue;
                            }
                            crate::up_next::RunProbe::Failed { reason }
                            | crate::up_next::RunProbe::Stopped { reason } => {
                                svc.mark_running(
                                    &params.board,
                                    &entry.id,
                                    None,
                                    Some(existing_gid),
                                    now_ms,
                                )
                                .map_err(up_next_rpc_error)?;
                                pause_up_next(
                                    shared,
                                    &svc,
                                    &params.board,
                                    seq,
                                    &reason,
                                    None,
                                    now_ms,
                                    was_paused,
                                )?;
                                break;
                            }
                            crate::up_next::RunProbe::Active => {
                                let refused = launch_existing_group_ready(
                                    shared,
                                    &groups_path,
                                    existing_gid,
                                    &params.board,
                                    &root,
                                    entry.workflow.as_deref(),
                                )?;
                                svc.mark_running(
                                    &params.board,
                                    &entry.id,
                                    None,
                                    Some(existing_gid),
                                    now_ms,
                                )
                                .map_err(up_next_rpc_error)?;
                                if let Some(reason) = refused {
                                    pause_up_next(
                                        shared,
                                        &svc,
                                        &params.board,
                                        seq,
                                        &reason,
                                        None,
                                        now_ms,
                                        was_paused,
                                    )?;
                                    break;
                                }
                                continue;
                            }
                        }
                    }
                }

                let tasks: Vec<crate::group_run::GroupTask> = entry
                    .tasks
                    .iter()
                    .map(|key| crate::group_run::GroupTask {
                        key: key.clone(),
                        status: "ready".to_string(),
                        blocked_by: Vec::new(),
                    })
                    .collect();
                let cap = usize::try_from(current.cap.max(1)).unwrap_or(1);
                let mut state = match crate::group_run::GroupState::plan(tasks, cap) {
                    Ok(st) => st,
                    Err(err) => {
                        pause_up_next(
                            shared,
                            &svc,
                            &params.board,
                            seq,
                            &format!("refused: {err}"),
                            None,
                            now_ms,
                            was_paused,
                        )?;
                        break;
                    }
                };
                let group_id = unique_id("grp", now_ms);
                let mut refused: Option<String> = None;
                for key in state.next_to_start(|_| false) {
                    let start = RunStartParams {
                        board: params.board.clone(),
                        tasks: vec![key.clone()],
                        workflow: entry.workflow.clone(),
                        line: None,
                        launch: BTreeMap::new(),
                        profile: None,
                        view: None,
                        mode: Default::default(),
                        budget_usd: None,
                        guard_mode: None,
                        presence: Default::default(),
                        approved_external: Vec::new(),
                    };
                    match shared
                        .file_runs
                        .start_quick(&shared.phases, &start, &root, false)
                    {
                        Ok(run_id) => state.mark_running(&key, run_id),
                        Err(problems) => {
                            let reason = problems
                                .into_iter()
                                .map(|p| p.message)
                                .collect::<Vec<_>>()
                                .join("; ");
                            // Leave the refused task `Pending` so resuming retries only it.
                            refused = Some(format!("refused: {reason}"));
                            break;
                        }
                    }
                }
                let record = PersistedGroup {
                    id: group_id.clone(),
                    board: params.board.clone(),
                    state,
                    workflow: entry.workflow.clone(),
                    per_run_budget: None,
                    guard_mode: None,
                    presence: Default::default(),
                };
                {
                    let _guard = shared
                        .persist_lock
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let mut groups: Vec<PersistedGroup> = load_json_or_err(&groups_path)
                        .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
                    groups.push(record);
                    atomic_write_json(&groups_path, &groups)
                        .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
                }
                svc.mark_running(&params.board, &entry.id, None, Some(&group_id), now_ms)
                    .map_err(up_next_rpc_error)?;
                if let Some(reason) = refused {
                    pause_up_next(
                        shared,
                        &svc,
                        &params.board,
                        seq,
                        &reason,
                        None,
                        now_ms,
                        was_paused,
                    )?;
                    break;
                }
            }
        }
    }

    let list = svc.list(&params.board).map_err(up_next_rpc_error)?;
    Ok(serde_json::to_value(UpNextListResult { list }).expect("a result is JSON"))
}

/// `queue.list`: the Queue items the daemon holds, so far those of a paused file-task run, by run and kind.
fn queue_list(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: QueueListParams = serde_json::from_value(params.clone()).map_err(|e| {
        RpcError::new(
            code::INVALID_PARAMS,
            format!("the params of queue.list are not readable: {e}"),
        )
    })?;
    let mut items: Vec<QueueItem> = shared
        .file_runs
        .queue_items(params.run.as_deref())
        .into_iter()
        .filter(|item| params.kinds.is_empty() || params.kinds.contains(&item.kind))
        .collect();
    // The items of the sources that could not check belong to no run, so a list of one run's has none of them.
    if params.run.is_none() {
        let wants = |kind| params.kinds.is_empty() || params.kinds.contains(&kind);
        if wants(QueueKind::SourceCheck) {
            items.extend(source_check_items(shared, params.board.as_deref()));
        }
        if wants(QueueKind::StatusCheck) {
            items.extend(status_check_items(shared, params.board.as_deref()));
        }
        if wants(QueueKind::QuestionsKeep) {
            items.extend(questions_keep_items(shared, params.board.as_deref()));
        }
        if wants(QueueKind::UpNextPaused) {
            items.extend(up_next_paused_items(shared, params.board.as_deref()));
        }
        items.sort_by_key(|item| item.since_ms);
    }
    Ok(serde_json::to_value(QueueListResult { items }).expect("a result is JSON"))
}

/// The Queue items of the stale sources of `board`, or of every board the daemon serves a corpus for. Nothing is
/// stored: a source that is fresh has none. Looking costs a look at each board's stale marks and failing starts, in
/// memory, so a board with none costs the same as an empty list.
fn source_check_items(shared: &Shared, board: Option<&str>) -> Vec<QueueItem> {
    let Some(corpora) = shared.corpora.get() else {
        return Vec::new();
    };
    let services = match board {
        Some(board) => corpora
            .get(board)
            .map(|service| (board.to_string(), service))
            .into_iter()
            .collect(),
        None => corpora.started(),
    };
    let mut items = Vec::new();
    for (board, service) in services {
        for check in service.source_checks() {
            items.push(QueueItem {
                id: source_check_id(&board, &check.source),
                kind: QueueKind::SourceCheck,
                run: None,
                phase: None,
                task: None,
                since_ms: check.since_ms,
                title: source_check_title(check.cause, &check.source),
                permission: None,
                untrusted_input: false,
                host: None,
                cache: None,
                reset_ms: None,
                show: Vec::new(),
                tokens: Vec::new(),
                answers: vec![AnswerKind::Retry, AnswerKind::Dismiss],
                source: Some(check.source),
                detail: Some(check.reason),
                status: None,
            });
        }
    }
    items
}

/// The Queue items of the statuses no one mapped, of `board` or of every board the daemon serves a corpus for
/// (ts-0299-uk). Nothing is stored: a source that declares no unmapped status has none.
fn status_check_items(shared: &Shared, board: Option<&str>) -> Vec<QueueItem> {
    let Some(corpora) = shared.corpora.get() else {
        return Vec::new();
    };
    let services = match board {
        Some(board) => corpora
            .get(board)
            .map(|service| (board.to_string(), service))
            .into_iter()
            .collect(),
        None => corpora.started(),
    };
    let mut items = Vec::new();
    for (board, service) in services {
        for check in service.status_checks() {
            items.push(QueueItem {
                id: status_check_id(&board, &check.source, &check.status),
                kind: QueueKind::StatusCheck,
                run: None,
                phase: None,
                task: None,
                since_ms: check.since_ms,
                title: status_check_title(&check.source, &check.status),
                permission: None,
                untrusted_input: false,
                host: None,
                cache: None,
                reset_ms: None,
                show: Vec::new(),
                tokens: Vec::new(),
                answers: vec![AnswerKind::Dismiss],
                source: Some(check.source),
                detail: Some(status_check_detail(&check.status)),
                status: Some(check.status),
            });
        }
    }
    items
}

fn questions_caps(declared: &collide_core::provider::InitializeResult) -> QuestionsSourceCaps {
    let has_op = |name: &str| {
        declared.ops.iter().any(|op| op.name == name)
            || declared
                .kinds
                .iter()
                .any(|k| k.ops.iter().any(|op| op.name == name))
    };
    let notes = has_op("comment") || has_op("addNote");
    let has_question_kind = declared.kinds.iter().any(|k| k.name == "question");
    let has_create = declared.ops.iter().any(|op| op.name == "create");
    let has_resolve = declared.ops.iter().any(|op| op.name == "resolve")
        || declared
            .kinds
            .iter()
            .any(|k| k.name == "question" && k.ops.iter().any(|op| op.name == "resolve"));
    QuestionsSourceCaps {
        notes,
        items: has_question_kind && has_create && has_resolve,
    }
}

fn note_op_of(declared: &collide_core::provider::InitializeResult) -> Option<&'static str> {
    let has_op = |name: &str| {
        declared.ops.iter().any(|op| op.name == name)
            || declared
                .kinds
                .iter()
                .any(|k| k.ops.iter().any(|op| op.name == name))
    };
    if has_op("comment") {
        Some("comment")
    } else if has_op("addNote") {
        Some("addNote")
    } else {
        None
    }
}

fn format_question_note(q: &RunQuestion) -> String {
    let kind = match q.kind {
        RunQuestionKind::AskHuman => "ask_human",
        RunQuestionKind::HumanPhase => "human_phase",
        RunQuestionKind::FollowUp => "follow_up",
    };
    let phase = q.phase.as_deref().unwrap_or("-");
    let round = q.round.map(|r| format!(" (round {r})")).unwrap_or_default();
    let mut out = format!(
        "Question ({kind}, run {}, phase {phase}{round}):\n{}",
        q.run, q.text
    );
    match (&q.answer, &q.answered_by) {
        (Some(answer), Some(by)) => out.push_str(&format!("\nAnswer ({by}): {answer}")),
        (Some(answer), None) => out.push_str(&format!("\nAnswer: {answer}")),
        (None, _) => out.push_str("\nAnswer: (unanswered when the run ended)"),
    }
    out
}

fn question_title(q: &RunQuestion) -> String {
    let first = q
        .text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("Run question");
    let cleaned: String = first
        .chars()
        .filter(|c| !c.is_control())
        .take(180)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Run question".to_string()
    } else {
        trimmed.to_string()
    }
}

fn format_question_body(q: &RunQuestion) -> String {
    let kind = match q.kind {
        RunQuestionKind::AskHuman => "ask_human",
        RunQuestionKind::HumanPhase => "human_phase",
        RunQuestionKind::FollowUp => "follow_up",
    };
    let phase = q.phase.as_deref().unwrap_or("-");
    let round = q.round.map(|r| format!(" (round {r})")).unwrap_or_default();
    // Avoid leading `#` / `##` lines that `packs/plan` refuses in section text.
    let safe_text: String = q
        .text
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with('#') {
                format!("\\{line}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut out = format!("Kind: {kind}\nRun: {}\nPhase: {phase}{round}\n\n{safe_text}", q.run);
    if !q.tokens.is_empty() {
        out.push_str(&format!("\n\nOffered: {}", q.tokens.join(", ")));
    }
    out
}

const QUESTIONS_KEEP_PREFIX: &str = "questions-keep:";

fn questions_keep_id(board: &str, source: &str) -> String {
    format!("{QUESTIONS_KEEP_PREFIX}{board}:{source}")
}

fn questions_keep_items(shared: &Shared, board_filter: Option<&str>) -> Vec<QueueItem> {
    let boards = match shared.store.boards() {
        Ok(list) => list,
        Err(_) => return Vec::new(),
    };
    let tools = tools_path(shared);
    let mut items = Vec::new();
    for board in boards {
        if let Some(only) = board_filter
            && board.id != only
        {
            continue;
        }
        let Ok(root) = board_root(shared, &board.id) else {
            continue;
        };
        let board_ref = BoardRef {
            id: &board.id,
            root: Path::new(&root),
        };
        let Ok(entries) = shared.config.questions_keep_all(board_ref, &tools) else {
            continue;
        };
        for entry in entries {
            if !entry.ask_pending {
                continue;
            }
            let src = entry.source;
            items.push(QueueItem {
                id: questions_keep_id(&board.id, &src),
                kind: QueueKind::QuestionsKeep,
                run: None,
                phase: None,
                task: None,
                since_ms: 0,
                title: format!("Where should Collide keep run questions for {src}?"),
                permission: None,
                host: None,
                source: Some(src.clone()),
                detail: Some(format!(
                    "The `{src}` provider asks you to choose where questions and answers from runs on this board are kept. Until you choose, they stay local."
                )),
                status: None,
                untrusted_input: false,
                cache: None,
                reset_ms: None,
                show: Vec::new(),
                tokens: QuestionsKeep::WORDS.iter().map(|s| (*s).to_string()).collect(),
                answers: vec![AnswerKind::Text],
            });
        }
    }
    items
}

fn questions_keep_answer(
    shared: &Shared,
    params: &QueueAnswerParams,
) -> Option<Result<serde_json::Value, RpcError>> {
    let rest = params.item.strip_prefix(QUESTIONS_KEEP_PREFIX)?;
    let (board_id, source) = rest.split_once(':')?;
    let pending = questions_keep_items(shared, Some(board_id))
        .into_iter()
        .any(|item| item.id == params.item);
    if !pending {
        return Some(Err(RpcError::new(
            code::NOT_FOUND,
            format!("the Queue has no item {:?}", params.item),
        )));
    }
    let choice = match &params.answer {
        QueueAnswer::Text { text } => text.trim(),
        _ => {
            return Some(Err(RpcError::new(
                code::INVALID_PARAMS,
                "choose one of: notes, items, local, none",
            )));
        }
    };
    if QuestionsKeep::parse(choice).is_none() {
        return Some(Err(RpcError::new(
            code::INVALID_PARAMS,
            format!("`{choice}` must be one of: notes, items, local, none"),
        )));
    }
    let root = match board_root(shared, board_id) {
        Ok(root) => root,
        Err(error) => return Some(Err(error)),
    };
    let board_ref = BoardRef {
        id: board_id,
        root: Path::new(&root),
    };
    let set_params = ConfigSetParams {
        board: Some(board_id.to_string()),
        key: format!("questions.keep.{source}"),
        value: serde_json::json!(choice),
        layer: ConfigWriteLayer::User,
        secret: false,
    };
    let tools = tools_path(shared);
    if let Err(error) = shared.config.set(&set_params, Some(board_ref), &tools) {
        let message = match error {
            SetError::NotFound(m)
            | SetError::Invalid(m)
            | SetError::Refused(m)
            | SetError::Failed(m) => m,
        };
        return Some(Err(RpcError::new(code::CONFLICT, message)));
    }
    publish_queue_changed(shared, Vec::new(), vec![params.item.clone()]);
    Some(Ok(
        serde_json::to_value(QueueAnswerResult::Done {}).expect("a result is JSON"),
    ))
}

fn apply_questions_notices(
    shared: &Shared,
    board: BoardRef,
    result: &mut collide_core::owner::ConfigGetResult,
) {
    let root = board.root.display().to_string();
    let entries: Vec<(String, QuestionsDefault)> = result
        .entries
        .iter()
        .filter_map(|entry| {
            let source = entry.key.strip_prefix("questions.keep.")?;
            let value = entry.value.as_ref()?.as_str()?;
            let configured = QuestionsDefault::parse(value)?;
            Some((source.to_string(), configured))
        })
        .collect();
    for (source, configured) in entries {
        if configured == QuestionsDefault::Ask {
            let (_, notice) =
                effective_questions_keep(&source, configured, QuestionsSourceCaps::default());
            if let Some(notice) = notice
                && !result.notices.contains(&notice)
            {
                result.notices.push(notice);
            }
            continue;
        }
        if !matches!(
            configured,
            QuestionsDefault::Notes | QuestionsDefault::Items
        ) {
            continue;
        }
        let Ok(live_source) = source_of(shared, board.id, &root, &source) else {
            continue;
        };
        let Ok(declared) = live_source.declared() else {
            continue;
        };
        let caps = questions_caps(&declared);
        let (_, notice) = effective_questions_keep(&source, configured, caps);
        if let Some(notice) = notice
            && !result.notices.contains(&notice)
        {
            result.notices.push(notice);
        }
    }
}

/// The answer to the Queue item of a status no one mapped, or `None` when the id is not one of a status's. Dismiss
/// hides it until the source stops declaring the status unmapped; there is nothing else to answer, the fix is in
/// `board.yaml`.
fn status_check_answer(
    shared: &Shared,
    params: &QueueAnswerParams,
) -> Option<Result<serde_json::Value, RpcError>> {
    if !params.item.starts_with("status-check:") {
        return None;
    }
    let corpora = shared.corpora.get()?;
    let found = corpora.started().into_iter().find_map(|(board, service)| {
        service
            .status_checks()
            .into_iter()
            .find(|check| status_check_id(&board, &check.source, &check.status) == params.item)
            .map(|check| (service, check))
    });
    let Some((service, check)) = found else {
        return Some(Err(RpcError::new(
            code::NOT_FOUND,
            format!("the Queue has no item {:?}", params.item),
        )));
    };
    Some(match params.answer {
        QueueAnswer::Dismiss {} => {
            service.dismiss_status_check(&check.source, &check.status);
            Ok(serde_json::to_value(QueueAnswerResult::Done {}).expect("a result is JSON"))
        }
        _ => Err(RpcError::new(
            code::INVALID_PARAMS,
            "a status no one mapped takes Dismiss",
        )),
    })
}

/// The answer to the Queue item of a source that could not check (ts-0171-ds), or `None` when the id is not one of
/// a source's. Retry looks at the source now: it is gone from the Queue when the look made it fresh, and `queued`
/// says the item is still there. Dismiss hides it until the source is fresh and stale again. There is no Proceed
/// ("Continue anyway" is Stage 9's).
fn source_check_answer(
    shared: &Shared,
    params: &QueueAnswerParams,
) -> Option<Result<serde_json::Value, RpcError>> {
    if !params.item.starts_with("source-check:") {
        return None;
    }
    let corpora = shared.corpora.get()?;
    let found = corpora.started().into_iter().find_map(|(board, service)| {
        service
            .source_checks()
            .into_iter()
            .find(|check| source_check_id(&board, &check.source) == params.item)
            .map(|check| (service, check))
    });
    let Some((service, check)) = found else {
        return Some(Err(RpcError::new(
            code::NOT_FOUND,
            format!("the Queue has no item {:?}", params.item),
        )));
    };
    let result = match params.answer {
        QueueAnswer::Retry {} => {
            service.retry_source(&check.source);
            let again = service
                .source_checks()
                .iter()
                .any(|still| still.source == check.source);
            if again {
                QueueAnswerResult::Queued {
                    item: params.item.clone(),
                }
            } else {
                QueueAnswerResult::Done {}
            }
        }
        QueueAnswer::Dismiss {} => {
            service.dismiss_source_check(&check.source);
            QueueAnswerResult::Done {}
        }
        _ => {
            return Some(Err(RpcError::new(
                code::INVALID_PARAMS,
                "a source that could not check takes Retry or Dismiss",
            )));
        }
    };
    Some(Ok(serde_json::to_value(result).expect("a result is JSON")))
}

/// `queue.answer`: answers one Queue item (a permission request, a usage limit's Resume, a Stop, an accept). Only a
/// person does it: a run's agent that could answer its own permission request would make the request pointless.
fn queue_answer(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: QueueAnswerParams = serde_json::from_value(params.clone()).map_err(|e| {
        RpcError::new(
            code::INVALID_PARAMS,
            format!("the params of queue.answer are not readable: {e}"),
        )
    })?;
    refuse_agent(session, "answer the Queue")?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    if let Some(answered) = source_check_answer(shared, &params) {
        return answered;
    }
    if let Some(answered) = status_check_answer(shared, &params) {
        return answered;
    }
    if let Some(answered) = questions_keep_answer(shared, &params) {
        return answered;
    }
    if let Some(answered) = up_next_paused_answer(shared, &params) {
        return answered;
    }
    if shared.file_runs.is_accept_ask(&params.item) {
        return accept_ask_answer(shared, session, &params);
    }
    if shared.guard.is_confirmation(&params.item) {
        return confirmation_answer(shared, session, &params);
    }
    if shared.guard.is_queued_write(&params.item) || shared.guard.fate_of(&params.item).is_some() {
        return queued_write_answer(shared, &params);
    }
    let reviewed = shared
        .file_runs
        .queue_items(None)
        .into_iter()
        .find(|item| item.id == params.item && item.kind == QueueKind::Review)
        .and_then(|item| item.run);
    let answered_by = match session.actor().kind {
        ActorKind::Person => "person",
        ActorKind::Workflow => "workflow",
        ActorKind::Agent => "agent",
    };
    let answered = shared
        .file_runs
        .answer(&shared.phases, &params.item, &params.answer, answered_by);
    // The run was decided on its own review, so an accept that was asked for it has nothing left to confirm.
    if let (Some(run), Ok(result)) = (&reviewed, &answered)
        && !matches!(result, QueueAnswerResult::Refused { .. })
    {
        shared.file_runs.drop_accept_ask(run);
    }
    match answered {
        Ok(result) => Ok(serde_json::to_value(result).expect("a result is JSON")),
        Err(AnswerError::NotFound(message)) => Err(RpcError::new(code::NOT_FOUND, message)),
        Err(AnswerError::Invalid(message)) => Err(RpcError::new(code::INVALID_PARAMS, message)),
    }
}

fn atomic_write_json<T: serde::Serialize + ?Sized>(path: &Path, value: &T) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("{} has no UTF-8 file name", path.display()))?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    crate::atomic_write::write_atomically(parent, name, json.as_bytes(), 0o600, |f| f)
        .map_err(|e| e.to_string())
}

fn load_json_or_err<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("failed to parse {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("failed to read {}: {e}", path.display())),
    }
}

fn unique_id(prefix: &str, now_ms: u64) -> String {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let sub = crate::clock::SystemClocks
        .read(crate::clock::Clock::Wall)
        .nanos
        % 1_000_000;
    format!("{prefix}-{now_ms}-{}-{sub:06x}-{n}", std::process::id())
}

/// `event.post` (ts-0506-ev): appends a content-agnostic event to the board's Events feed. Collide sets the id,
/// timestamp, and poster.
fn event_post(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("event.post"));
    }
    let params: EventPostParams = read_params("event.post", params)?;
    let _ = board_root(shared, &params.board)?;
    let poster = match session.caller() {
        Caller::Desk => crate::events_feed::EventPoster::Desk,
        Caller::App | Caller::Cli => crate::events_feed::EventPoster::Person,
        Caller::RunAgent { run } => {
            crate::events_feed::authorize_poster(false, Some(run), false, false)
                .map_err(|err| RpcError::new(code::NOT_PERMITTED, err.to_string()))?
        }
    };
    let now_ms = crate::clock::SystemClocks
        .read(crate::clock::Clock::Wall)
        .nanos
        / 1_000_000;
    let id = unique_id("ev", now_ms);
    let event = crate::events_feed::build_event(
        id,
        crate::events_feed::PostBoardEventInput {
            board: params.board,
            title: params.title,
            body: params.body,
            label: params.label,
            icon: params.icon,
            parent_id: params.parent_id,
        },
        poster,
        now_ms,
        None,
    )
    .map_err(|err| RpcError::new(code::INVALID_PARAMS, err.to_string()))?;
    let path = shared.paths.runs_dir.with_file_name("events.jsonl");
    {
        let _guard = shared
            .persist_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::events_feed::append_event(&path, &event)
            .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err.to_string()))?;
    }
    let wire = event_to_wire(event);
    shared.hub.publish_board_event(wire.clone());
    Ok(serde_json::to_value(wire).expect("a result is JSON"))
}

/// `event.list` (ts-0506-ev): lists board events newest first.
fn event_list(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: EventListParams = read_params("event.list", params)?;
    let path = shared.paths.runs_dir.with_file_name("events.jsonl");
    let events = crate::events_feed::list_events(&path, params.board.as_deref())
        .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err.to_string()))?
        .into_iter()
        .map(event_to_wire)
        .collect();
    Ok(serde_json::to_value(EventListResult { events }).expect("a result is JSON"))
}

fn event_to_wire(event: crate::events_feed::BoardEvent) -> BoardEventWire {
    let poster = match event.poster {
        crate::events_feed::EventPoster::Desk => BoardEventPosterWire::Desk,
        crate::events_feed::EventPoster::Person => BoardEventPosterWire::Person,
        crate::events_feed::EventPoster::WorkflowRun { run } => {
            BoardEventPosterWire::WorkflowRun { run }
        }
    };
    BoardEventWire {
        id: event.id,
        board: event.board,
        title: event.title,
        body: event.body,
        label: event.label,
        icon: event.icon,
        parent_id: event.parent_id,
        confirmed_record: event.confirmed_record,
        posted_at_ms: event.posted_at_ms,
        poster,
    }
}

/// Persisted group record in `groups.json` (ts-0467-ym).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct PersistedGroup {
    id: String,
    board: String,
    state: crate::group_run::GroupState,
    #[serde(default)]
    workflow: Option<String>,
    #[serde(default)]
    per_run_budget: Option<f64>,
    #[serde(default)]
    guard_mode: Option<collide_core::guard_mode::GuardMode>,
    #[serde(default)]
    presence: collide_core::presence::Presence,
}

fn group_to_wire(group: &PersistedGroup) -> GroupSummaryWire {
    let states = group
        .state
        .states
        .iter()
        .map(|(key, value)| {
            let wire = match value {
                crate::group_run::GroupItemState::Pending => GroupItemStateWire::Pending,
                crate::group_run::GroupItemState::Running { run } => {
                    GroupItemStateWire::Running { run: run.clone() }
                }
                crate::group_run::GroupItemState::Merged { commit } => GroupItemStateWire::Merged {
                    commit: commit.clone(),
                },
                crate::group_run::GroupItemState::Unmerged { reason } => {
                    GroupItemStateWire::Unmerged {
                        reason: reason.clone(),
                    }
                }
            };
            (key.clone(), wire)
        })
        .collect();
    GroupSummaryWire {
        id: group.id.clone(),
        board: group.board.clone(),
        cap: group.state.cap,
        order: group.state.order.clone(),
        states,
    }
}

/// `group.start` (ts-0467-ym): validates readiness, cap, and acyclicity, persists the group, and starts up to `cap`
/// unblocked tasks.
fn group_start(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("group.start"));
    }
    if let Caller::RunAgent { run } = session.caller() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("the agent of run {run} may not start a group run"),
        ));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let params: GroupStartParams = read_params("group.start", params)?;
    let root = board_root(shared, &params.board)?;
    let task_count = params.tasks.len().max(1) as f64;
    let per_run_budget = params.budget_usd.map(|total| total / task_count);
    let tasks = params
        .tasks
        .into_iter()
        .map(|t| crate::group_run::GroupTask {
            key: t.key,
            status: t.status,
            blocked_by: t.blocked_by,
        })
        .collect();
    let mut state = crate::group_run::GroupState::plan(tasks, params.cap)
        .map_err(|err| RpcError::new(code::INVALID_PARAMS, err.to_string()))?;

    let now_ms = crate::clock::SystemClocks
        .read(crate::clock::Clock::Wall)
        .nanos
        / 1_000_000;
    let id = unique_id("grp", now_ms);
    let from_desk = matches!(session.caller(), Caller::Desk);
    let to_start = state.next_to_start(|_| false);
    for key in to_start {
        let start = RunStartParams {
            board: params.board.clone(),
            tasks: vec![key.clone()],
            workflow: params.workflow.clone(),
            line: None,
            launch: BTreeMap::new(),
            profile: None,
            view: None,
            mode: Default::default(),
            budget_usd: per_run_budget,
            guard_mode: params.guard_mode,
            presence: params.presence,
            approved_external: Vec::new(),
        };
        match shared
            .file_runs
            .start_quick(&shared.phases, &start, &root, from_desk)
        {
            Ok(run_id) => state.mark_running(&key, run_id),
            Err(problems) => {
                let reason = problems
                    .into_iter()
                    .map(|p| p.message)
                    .collect::<Vec<_>>()
                    .join("; ");
                state.mark_unmerged(&key, reason);
            }
        }
    }
    let record = PersistedGroup {
        id,
        board: params.board,
        state,
        workflow: params.workflow,
        per_run_budget,
        guard_mode: params.guard_mode,
        presence: params.presence,
    };
    let path = shared.paths.runs_dir.with_file_name("groups.json");
    {
        let _guard = shared
            .persist_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut groups: Vec<PersistedGroup> =
            load_json_or_err(&path).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        groups.push(record.clone());
        atomic_write_json(&path, &groups)
            .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    }
    Ok(serde_json::to_value(group_to_wire(&record)).expect("a result is JSON"))
}

/// `group.list` (ts-0467-ym): returns persisted group runs.
fn group_list(shared: &Shared) -> Result<serde_json::Value, RpcError> {
    let path = shared.paths.runs_dir.with_file_name("groups.json");
    let _guard = shared
        .persist_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let groups: Vec<PersistedGroup> =
        load_json_or_err(&path).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    let wire = groups.iter().map(group_to_wire).collect();
    Ok(serde_json::to_value(GroupListResult { groups: wire }).expect("a result is JSON"))
}

/// `group.advance` (ts-0467-ym): reconciles settled running tasks (leaving `Running`, `Paused`, and `Integrating`
/// active; marking ended-without-merge-commit/failed/stopped runs `Unmerged`) and starts newly unblocked pending tasks
/// up to `cap` using the group's persisted launch settings. Releases `persist_lock` around `start_quick`.
fn group_advance(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("group.advance"));
    }
    if let Caller::RunAgent { run } = session.caller() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("the agent of run {run} may not advance a group run"),
        ));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let _: GroupListParams = read_params("group.advance", params)?;
    // Serialize advances separately from `persist_lock` so reads/events remain unblocked while `start_quick` runs.
    let _advance_guard = shared
        .group_advance_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // Skip any group referenced by a paused Up next list (including other running groups on the same
    // paused board in overlap mode) or by a non-running Up next entry (e.g., a resumed `pending` entry
    // waiting for its turn, `paused`, or stale `skipped`/`landed`), so `group.advance` never launches
    // pending tasks out of order or while paused.
    let held_group_ids: std::collections::BTreeSet<String> = shared
        .store
        .up_next_held_group_ids()
        .map_err(|err| {
            RpcError::new(
                code::INTERNAL_ERROR,
                format!("loading held Up next group ids: {err}"),
            )
        })?;
    let path = shared.paths.runs_dir.with_file_name("groups.json");
    let from_desk = matches!(session.caller(), Caller::Desk);

    // Phase 1: lock briefly, reconcile settled runs, and collect launch candidates.
    struct Candidate {
        group_id: String,
        board: String,
        root: String,
        key: String,
        workflow: Option<String>,
        budget_usd: Option<f64>,
        guard_mode: Option<collide_core::guard_mode::GuardMode>,
        presence: collide_core::presence::Presence,
    }
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut initial_changed = false;
    let discarded = load_discarded_runs(shared, "group.advance");
    let snapshot: Vec<PersistedGroup> = {
        let _guard = shared
            .persist_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut groups: Vec<PersistedGroup> =
            load_json_or_err(&path).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        for group in &mut groups {
            if held_group_ids.contains(&group.id) {
                continue;
            }
            let root = board_root(shared, &group.board).ok();
            if reconcile_group_running(shared, root.as_deref(), &discarded, group) {
                initial_changed = true;
            }
            match board_root(shared, &group.board) {
                Ok(root) => {
                    for key in group.state.next_to_start(|c| is_commit_on_head(&root, c)) {
                        candidates.push(Candidate {
                            group_id: group.id.clone(),
                            board: group.board.clone(),
                            root: root.clone(),
                            key,
                            workflow: group.workflow.clone(),
                            budget_usd: group.per_run_budget,
                            guard_mode: group.guard_mode,
                            presence: group.presence,
                        });
                    }
                }
                Err(err) => {
                    shared.log.line(&format!(
                        "group.advance: board {} unavailable for group {}: {}",
                        group.board, group.id, err.message
                    ));
                }
            }
        }
        if initial_changed {
            atomic_write_json(&path, &groups)
                .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        }
        groups
    };

    if candidates.is_empty() {
        let wire = snapshot.iter().map(group_to_wire).collect();
        return Ok(
            serde_json::to_value(GroupListResult { groups: wire }).expect("a result is JSON")
        );
    }

    // Phase 2: launch candidates WITHOUT holding `persist_lock`.
    let mut outcomes: Vec<(String, String, Result<String, String>)> = Vec::new();
    for c in candidates {
        let start = RunStartParams {
            board: c.board,
            tasks: vec![c.key.clone()],
            workflow: c.workflow,
            line: None,
            launch: BTreeMap::new(),
            profile: None,
            view: None,
            mode: Default::default(),
            budget_usd: c.budget_usd,
            guard_mode: c.guard_mode,
            presence: c.presence,
            approved_external: Vec::new(),
        };
        let outcome = shared
            .file_runs
            .start_quick(&shared.phases, &start, &c.root, from_desk)
            .map_err(|problems| {
                problems
                    .into_iter()
                    .map(|p| p.message)
                    .collect::<Vec<_>>()
                    .join("; ")
            });
        outcomes.push((c.group_id, c.key, outcome));
    }

    // Phase 3: re-acquire `persist_lock`, re-read latest state, apply outcomes, write atomically.
    let updated: Vec<PersistedGroup> = {
        let _guard = shared
            .persist_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut groups: Vec<PersistedGroup> =
            load_json_or_err(&path).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        for (group_id, key, outcome) in outcomes {
            if let Some(group) = groups.iter_mut().find(|g| g.id == group_id) {
                match outcome {
                    Ok(run_id) => group.state.mark_running(&key, run_id),
                    Err(reason) => {
                        if matches!(
                            group.state.states.get(&key),
                            Some(crate::group_run::GroupItemState::Pending)
                        ) {
                            group.state.mark_unmerged(&key, reason);
                        }
                    }
                }
            }
        }
        atomic_write_json(&path, &groups)
            .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        groups
    };
    let wire = updated.iter().map(group_to_wire).collect();
    Ok(serde_json::to_value(GroupListResult { groups: wire }).expect("a result is JSON"))
}

fn server_known_model_aliases(
    shared: &Shared,
) -> Result<std::collections::BTreeSet<String>, String> {
    let lines = shared.config.lines();
    let home = lines.home().and_then(|p| p.to_str());
    let models = crate::models::load_user_models(home).map_err(|e| e.to_string())?;
    let mut aliases = std::collections::BTreeSet::new();
    for tool_map in models.tools.values() {
        for alias in tool_map.keys() {
            aliases.insert(alias.clone());
        }
    }
    Ok(aliases)
}

/// `workflow.save_template` (ts-0499-dk, ts-0505-rw): validates against forbidden limit-loosening keys and
/// server-configured model aliases, strips ephemeral grants, and persists atomically in `workflow_templates.json`.
fn workflow_save_template(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("workflow.save_template"));
    }
    if session.caller().agent().is_some() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            "an agent may not save or overwrite workflow templates",
        ));
    }
    let params: WorkflowSaveTemplateParams = read_params("workflow.save_template", params)?;
    let wf = crate::workflow_request::RequestWorkflow {
        name: params.name.clone(),
        steps: params
            .steps
            .into_iter()
            .map(|s| crate::workflow_request::RequestStep {
                name: s.name,
                model_alias: s.model_alias,
                instruction: s.instruction,
                extra: s.extra,
            })
            .collect(),
        params: params.params,
        last_outcome: params.last_outcome,
        grants: params.grants,
    };
    let known = server_known_model_aliases(shared)
        .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    if let Err(errors) = crate::workflow_request::validate_request_workflow(&wf, &known) {
        return Err(RpcError::new(code::INVALID_PARAMS, errors.join("; ")));
    }
    let saved = crate::workflow_request::to_saved_template(&wf, &params.name);
    let slug = crate::workflow_request::slugify_template_name(&saved.name)
        .map_err(|err| RpcError::new(code::INVALID_PARAMS, err))?;
    crate::workflow_request::check_slug_free(&slug)
        .map_err(|err| RpcError::new(code::INVALID_PARAMS, err))?;
    let files = crate::workflow_request::to_pack_files(&saved, &slug)
        .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    // The pack's folder, as the folder it must stay under and the steps down from it.
    let (base, steps) = match params.scope.as_deref().unwrap_or("personal") {
        "personal" => (
            shared.paths.runs_dir.with_file_name("packs"),
            vec![slug.clone()],
        ),
        "repo" => {
            let board_id = params.board.as_deref().ok_or_else(|| {
                RpcError::new(
                    code::INVALID_PARAMS,
                    "`board` is required when saving a workflow to the repository",
                )
            })?;
            let root = std::path::PathBuf::from(board_root(shared, board_id)?);
            let collide_dir = crate::pack_manage::collide_dir_on_disk(&root);
            let steps = crate::workflow_request::repo_pack_steps(&collide_dir, &slug)
                .map_err(|err| RpcError::new(code::INVALID_PARAMS, err))?;
            (root, steps)
        }
        other => {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                format!("unknown scope `{other}`; expected `personal` or `repo`"),
            ));
        }
    };
    let path = shared
        .paths
        .runs_dir
        .with_file_name("workflow_templates.json");
    // Held across the slug check and both writes, so no other save can slip between them.
    let _guard = shared
        .persist_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut templates: Vec<WorkflowTemplateWire> =
        load_json_or_err(&path).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    if let Some(other) = crate::workflow_request::slug_conflict(
        templates.iter().map(|t| t.name.as_str()),
        &saved.name,
    ) {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            format!(
                "`{}` would overwrite the pack of the saved workflow `{other}`; choose another name",
                saved.name
            ),
        ));
    }
    if !params.replace && templates.iter().any(|t| t.name == saved.name) {
        return Err(RpcError::new(
            code::CONFLICT,
            format!(
                "`{}` is already saved; save it with `replace` to replace it",
                saved.name
            ),
        ));
    }
    crate::workflow_request::write_saved_pack(&base, &steps, &files, params.replace)?;
    let wire = WorkflowTemplateWire {
        name: saved.name,
        steps: saved
            .steps
            .into_iter()
            .map(|s| WorkflowStepWire {
                name: s.name,
                model_alias: s.model_alias,
                instruction: s.instruction,
                extra: s.extra,
            })
            .collect(),
        params: saved.params,
        last_outcome: saved.last_outcome,
    };
    templates.retain(|t| t.name != wire.name);
    templates.push(wire.clone());
    atomic_write_json(&path, &templates).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    Ok(serde_json::to_value(wire).expect("a result is JSON"))
}

/// `workflow.list_templates` (ts-0505-rw): returns saved reusable workflow templates.
fn workflow_list_templates(shared: &Shared) -> Result<serde_json::Value, RpcError> {
    let path = shared
        .paths
        .runs_dir
        .with_file_name("workflow_templates.json");
    let _guard = shared
        .persist_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let templates: Vec<WorkflowTemplateWire> =
        load_json_or_err(&path).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    Ok(serde_json::to_value(WorkflowListTemplatesResult { templates }).expect("a result is JSON"))
}

/// `workflow.check_request` (ts-0499-dk): validates a YAML workflow proposed for a single request using
/// `collide_core::workflow_check::check_request` with the known agent roles and server model aliases.
fn workflow_check_request(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: WorkflowCheckRequestParams = read_params("workflow.check_request", params)?;
    let roles = std::collections::BTreeSet::from([
        "builder".to_string(),
        "reviewer".to_string(),
        "adjudicator".to_string(),
        "fixer".to_string(),
        "acceptance".to_string(),
    ]);
    let models = server_known_model_aliases(shared)
        .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    let result = match crate::workflow_request::check_yaml_request(
        &params.yaml,
        &params.prompts,
        &roles,
        &models,
    ) {
        Ok(()) => WorkflowCheckRequestResult {
            ok: true,
            errors: Vec::new(),
        },
        Err(errors) => WorkflowCheckRequestResult { ok: false, errors },
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `workflow.set_phase_model` (ts-0563-sp): persists the chosen model for a phase on future runs.
fn workflow_set_phase_model(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("workflow.set_phase_model"));
    }
    if session.caller().agent().is_some() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            "an agent may not change the preferred phase model",
        ));
    }
    let params: PhaseModelSetParams = read_params("workflow.set_phase_model", params)?;
    let phase = params.phase.trim().to_ascii_lowercase();
    let model = params.model.trim().to_string();
    if phase.is_empty() || model.is_empty() {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            "phase and model cannot be empty",
        ));
    }
    let known = server_known_model_aliases(shared)
        .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    // Compare models names a model as its agent did, so a model the person's runs used is taken too.
    let recorded = || {
        check_model_name(&model, &model, None).is_ok()
            && shared.store.model_recorded(&model).unwrap_or(false)
    };
    if !known.contains(&model) && !recorded() {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            format!(
                "`{model}` is not an alias in models.yaml, and no run has used a model of that name"
            ),
        ));
    }
    let path = shared.paths.runs_dir.with_file_name("phase_models.json");
    let models = {
        let _guard = shared
            .persist_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut models: BTreeMap<String, String> =
            load_json_or_err(&path).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        models.insert(phase, model);
        atomic_write_json(&path, &models)
            .map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
        models
    };
    Ok(serde_json::to_value(PhaseModelPrefsResult { models }).expect("a result is JSON"))
}

/// `workflow.get_phase_models` (ts-0563-sp): returns preferred models per phase for future runs.
fn workflow_get_phase_models(shared: &Shared) -> Result<serde_json::Value, RpcError> {
    let path = shared.paths.runs_dir.with_file_name("phase_models.json");
    let _guard = shared
        .persist_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let models: BTreeMap<String, String> =
        load_json_or_err(&path).map_err(|err| RpcError::new(code::INTERNAL_ERROR, err))?;
    Ok(serde_json::to_value(PhaseModelPrefsResult { models }).expect("a result is JSON"))
}

fn effect_from_wire(effect: ExternalEffectWire) -> crate::external_grants::ExternalEffect {
    match effect {
        ExternalEffectWire::Push => crate::external_grants::ExternalEffect::Push,
        ExternalEffectWire::ApiWrite => crate::external_grants::ExternalEffect::ApiWrite,
        ExternalEffectWire::Message => crate::external_grants::ExternalEffect::Message,
    }
}

fn effect_to_wire(effect: crate::external_grants::ExternalEffect) -> ExternalEffectWire {
    match effect {
        crate::external_grants::ExternalEffect::Push => ExternalEffectWire::Push,
        crate::external_grants::ExternalEffect::ApiWrite => ExternalEffectWire::ApiWrite,
        crate::external_grants::ExternalEffect::Message => ExternalEffectWire::Message,
    }
}

/// Binds the list approved with Start to its run (ts-0504-sg). Nothing else adds a grant.
fn register_grants(
    shared: &Shared,
    run: &str,
    approved: &[collide_core::owner::ExternalGrantWire],
) {
    let grants = approved
        .iter()
        .map(|g| crate::external_grants::ExternalGrant {
            host: g.host.clone(),
            target: g.target.clone(),
            effect: effect_from_wire(g.effect),
            sign_in: g.sign_in.clone(),
            branches: g.branches.clone(),
        })
        .collect();
    shared
        .grants
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            run.to_string(),
            crate::external_grants::GrantSet::new(run.to_string(), grants),
        );
}

/// `grant.authorize` (ts-0504-sg): checks an external side effect against a launch's immutable grants.
/// Run agents may only query their own `launch_id`.
fn grant_authorize(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: GrantAuthorizeParams = read_params("grant.authorize", params)?;
    match session.caller() {
        Caller::Desk => {
            return Err(RpcError::new(
                code::NOT_PERMITTED,
                "the Desk may not authorize external launch grants",
            ));
        }
        Caller::RunAgent { run } if params.launch_id != *run => {
            return Err(RpcError::new(
                code::NOT_PERMITTED,
                format!(
                    "the agent of run {run} may not authorize grants for launch `{}`",
                    params.launch_id
                ),
            ));
        }
        _ => {}
    }
    // A grant ends with its launch. Read before the table is locked.
    let over = !matches!(
        shared.phases.settled_run_state(&params.launch_id),
        Some(
            collide_core::state::RunState::Running {}
                | collide_core::state::RunState::Paused { .. }
                | collide_core::state::RunState::Integrating {}
        )
    );
    let mut table = shared.grants.lock().unwrap_or_else(|e| e.into_inner());
    let Some(set) = table.get_mut(&params.launch_id) else {
        return Ok(serde_json::to_value(GrantAuthorizeResult {
            permitted: false,
            sign_in: None,
            reason: format!("no grants registered for launch `{}`", params.launch_id),
        })
        .expect("a result is JSON"));
    };
    if over {
        set.close();
    }
    let result = match set.authorize(
        &params.host,
        &params.target,
        effect_from_wire(params.effect),
        params.branch.as_deref(),
        params.force,
    ) {
        Ok(grant) => GrantAuthorizeResult {
            permitted: true,
            sign_in: Some(grant.sign_in.clone()),
            reason: "matched launch grant".to_string(),
        },
        Err(reason) => GrantAuthorizeResult {
            permitted: false,
            sign_in: None,
            reason,
        },
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `grant.close` (ts-0504-sg): expires all grants for a launch.
fn grant_close(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("grant.close"));
    }
    if session.caller().agent().is_some() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            "an agent may not close launch grants",
        ));
    }
    let params: GrantLaunchParams = read_params("grant.close", params)?;
    let mut table = shared.grants.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(set) = table.get_mut(&params.launch_id) {
        set.close();
    }
    Ok(serde_json::to_value(Ack {}).expect("a result is JSON"))
}

/// `grant.records` (ts-0504-sg): lists authorization check records for a launch.
/// Run agents may only read their own `launch_id`.
fn grant_records(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: GrantLaunchParams = read_params("grant.records", params)?;
    match session.caller() {
        Caller::Desk => {
            return Err(RpcError::new(
                code::NOT_PERMITTED,
                "the Desk may not read external launch grant records",
            ));
        }
        Caller::RunAgent { run } if params.launch_id != *run => {
            return Err(RpcError::new(
                code::NOT_PERMITTED,
                format!(
                    "the agent of run {run} may not read grant records for launch `{}`",
                    params.launch_id
                ),
            ));
        }
        _ => {}
    }
    let table = shared.grants.lock().unwrap_or_else(|e| e.into_inner());
    let records = table
        .get(&params.launch_id)
        .map(|set| {
            set.records()
                .iter()
                .map(|r| GrantCheckRecordWire {
                    host: r.host.clone(),
                    target: r.target.clone(),
                    effect: effect_to_wire(r.effect),
                    branch: r.branch.clone(),
                    permitted: r.permitted,
                    reason: r.reason.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(serde_json::to_value(GrantRecordsResult {
        launch_id: params.launch_id,
        records,
    })
    .expect("a result is JSON"))
}

/// `run.seen_set` (revision 29; ts-0407-vs): stores the turn a person has seen; last write wins.
fn run_seen_set(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    if session.defaults() {
        return Err(refused_in_defaults("run.seen_set"));
    }
    let params: RunSeenSetParams = read_params("run.seen_set", params)?;
    shared
        .store
        .set_session_seen(&params.run, params.seen_turn)
        .map_err(|error| RpcError::new(code::INTERNAL_ERROR, error.to_string()))?;
    shared.hub.publish_seen(RunSeenChanged {
        run: params.run.clone(),
        seen_turn: params.seen_turn,
    });
    Ok(serde_json::to_value(RunSeenResult {
        run: params.run,
        seen_turn: params.seen_turn,
    })
    .expect("a result is JSON"))
}

/// `run.seen_get` (revision 29; ts-0407-vs): reads the turn a person has seen for a session (0 when unset).
fn run_seen_get(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunSeenGetParams = read_params("run.seen_get", params)?;
    let seen_turn = shared
        .store
        .session_seen(&params.run)
        .map_err(|error| RpcError::new(code::INTERNAL_ERROR, error.to_string()))?
        .unwrap_or(0);
    Ok(serde_json::to_value(RunSeenResult {
        run: params.run,
        seen_turn,
    })
    .expect("a result is JSON"))
}

/// `run.ask_accept` (ts-0461-sr): what `collide accept` calls, from the Desk or a terminal. It always waits for the
/// person's click, whoever asks: a terminal may be another agent's.
fn run_ask_accept(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunAskAcceptParams = read_params("run.ask_accept", params)?;
    let by = match session.caller() {
        Caller::RunAgent { run } => {
            return Err(RpcError::new(
                code::NOT_PERMITTED,
                format!("the agent of run {run} may not accept a run"),
            ));
        }
        Caller::Desk => "The Desk",
        Caller::Cli => "A terminal",
        Caller::App => "The app",
    };
    let item = shared
        .file_runs
        .ask_accept(&params.run, by)
        .map_err(|message| RpcError::new(code::CONFLICT, message))?;
    Ok(serde_json::to_value(RunAskAcceptResult { item }).expect("a result is JSON"))
}

/// The answer to an accept that was asked for ([`run_ask_accept`]). Only the app may say Accept.
fn accept_ask_answer(
    shared: &Shared,
    session: &Session,
    params: &QueueAnswerParams,
) -> Result<serde_json::Value, RpcError> {
    let result = match &params.answer {
        QueueAnswer::Dismiss {} => {
            shared.guard.dismiss(&params.item);
            QueueAnswerResult::Done {}
        }
        QueueAnswer::Accept {} if matches!(session.caller(), Caller::App) => {
            shared.file_runs.accept_asked(&shared.phases, &params.item)
        }
        QueueAnswer::Accept {} => {
            return Err(RpcError::new(
                code::NOT_PERMITTED,
                "only a person in the app accepts a confirmation",
            ));
        }
        _ => {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                "a confirmation takes Accept or Dismiss",
            ));
        }
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `run.rewind` (ts-0399-wn). Only a person may: a run's agent is refused. A run that is not paused, and a commit that
/// is no checkpoint of it, are `refused` with a message.
fn run_rewind(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunRewindParams = read_params("run.rewind", params)?;
    if let Caller::RunAgent { run } = session.caller() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("the agent of run {run} may not rewind a run"),
        ));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let result = shared
        .file_runs
        .rewind(&shared.phases, &params.run, &params.commit);
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `run.intervene` (ts-0555-ot): a person's message to the agent of a running phase. Only a person may: a run's agent
/// is refused, for its own run too. It is never an answer to a permission. Files and pictures (`ts-0548-at`) are
/// validated before any is staged, and copied into the run's private attachments folder when outside the project.
fn run_intervene(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunIntervenParams = read_params("run.intervene", params)?;
    if let Caller::RunAgent { run } = session.caller() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("the agent of run {run} may not message a run's agent"),
        ));
    }
    if params.note.trim().is_empty() && params.attachments.is_empty() {
        return Err(RpcError::new(code::INVALID_PARAMS, "the message is empty"));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let key = PhaseKey::new(&params.run, &params.phase)
        .map_err(|error| RpcError::new(code::INVALID_PARAMS, error.to_string()))?;
    let run_dir = shared.paths.runs_dir.join(&key.run);
    let (note, message_id, staged) = if params.attachments.is_empty() {
        (params.note, None, Vec::new())
    } else {
        let worktree = shared.file_runs.workspace_path(&key.run);
        let message_id = crate::file_run::new_uuid().map_err(|error| {
            RpcError::new(code::INTERNAL_ERROR, format!("making an attachment id: {error}"))
        })?;
        let staged = crate::attachments::stage_inputs(
            &run_dir,
            worktree.as_deref(),
            &message_id,
            &params.attachments,
        )
        .map_err(|message| RpcError::new(code::INVALID_PARAMS, message))?;
        let note = crate::attachments::format_note_with_attachments(&params.note, &staged);
        (note, Some(message_id), staged)
    };
    if let Err(message) = shared.phases.send_note(&key, &note) {
        if let Some(id) = message_id.as_deref() {
            crate::attachments::remove_staged(&run_dir, id, &staged);
        }
        return Err(RpcError::new(code::UNAVAILABLE, message));
    }
    Ok(serde_json::to_value(Ack {}).expect("a result is JSON"))
}

/// `run.pause` and `run.resume` (ts-0556-pz): a person holds a run, or carries it on. A run's agent is refused.
fn run_pause(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
    pause: bool,
) -> Result<serde_json::Value, RpcError> {
    let run = if pause {
        read_params::<RunPauseParams>("run.pause", params)?.run
    } else {
        read_params::<RunResumeParams>("run.resume", params)?.run
    };
    if let Caller::RunAgent { run: caller } = session.caller() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("the agent of run {caller} may not pause or resume a run"),
        ));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let done = if pause {
        shared.file_runs.pause(&shared.phases, &run)
    } else {
        shared.file_runs.resume(&shared.phases, &run)
    };
    done.map_err(|message| RpcError::new(code::UNAVAILABLE, message))?;
    Ok(serde_json::to_value(Ack {}).expect("a result is JSON"))
}

/// `run.revoke_host` (ts-0253-et): ends a held allow of one host in a run. Only a person may: a run's agent is refused,
/// as it is for an answer. A host the run holds no allow for, and a run that has ended, are `refused` with a message.
fn run_revoke_host(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunRevokeHostParams = read_params("run.revoke_host", params)?;
    if let Caller::RunAgent { run } = session.caller() {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("the agent of run {run} may not revoke a host"),
        ));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let result = match shared.phases.revoke_host(&params.run, &params.host) {
        Ok(()) => RunRevokeHostResult::Revoked {},
        Err(message) => RunRevokeHostResult::Refused { message },
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// The answer to the Queue item of a queued write (ts-0114-hr). Retry looks again now: the write is applied when the
/// checkout is free, and the item stays, with its reason, when it is not. Dismiss drops the write.
///
/// A Retry also says what became of a write that left the Queue (ts-0142-ua), once the drain that took it has ended:
/// `done` when it was applied, `refused` with the reason when it was taken and could not be. A write that a person
/// dismissed, or one the daemon has no record of (the record is kept in memory and for the last few writes only), is
/// not found, and the command that asks does not take that for applied.
fn queued_write_answer(
    shared: &Shared,
    params: &QueueAnswerParams,
) -> Result<serde_json::Value, RpcError> {
    let result = match &params.answer {
        QueueAnswer::Dismiss {} => {
            shared.guard.dismiss(&params.item);
            QueueAnswerResult::Done {}
        }
        QueueAnswer::Retry {} => {
            if let Some(checkout) = shared.guard.checkout_of(&params.item) {
                shared
                    .guard
                    .hold(&checkout, || drain_checkout(shared, &checkout));
            }
            if shared.guard.is_queued_write(&params.item) {
                QueueAnswerResult::Queued {
                    item: params.item.clone(),
                }
            } else {
                match shared.guard.settled_fate(&params.item) {
                    Some(Fate::Applied) => QueueAnswerResult::Done {},
                    Some(Fate::NotApplied(message)) => QueueAnswerResult::Refused { message },
                    Some(Fate::InFlight(_)) | None => {
                        return Err(RpcError::new(
                            code::NOT_FOUND,
                            format!("the Queue has no item {:?}", params.item),
                        ));
                    }
                }
            }
        }
        _ => {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                "a queued write takes Retry or Dismiss",
            ));
        }
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// The answer to the Queue item of a confirmation (ts-0128-bb; 0.10, Planning sources): a person-only write the CLI
/// asked for. Accept writes it as a person, once, and only the app may say it: the CLI that asked is not the person.
/// If the checkout is busy the write is queued like any other and the answer says so. A write the source then refuses,
/// or finds changed, is not written and a `Conflict` item says why. Dismiss drops the write.
fn confirmation_answer(
    shared: &Shared,
    session: &Session,
    params: &QueueAnswerParams,
) -> Result<serde_json::Value, RpcError> {
    let result = match &params.answer {
        QueueAnswer::Dismiss {} => {
            shared.guard.dismiss(&params.item);
            QueueAnswerResult::Done {}
        }
        QueueAnswer::Accept {} => {
            if !matches!(session.caller(), Caller::App) {
                return Err(RpcError::new(
                    code::NOT_PERMITTED,
                    "only a person in the app accepts a confirmation",
                ));
            }
            let Some(write) = shared.guard.take_confirmation(&params.item) else {
                return Err(RpcError::new(
                    code::NOT_FOUND,
                    format!("the daemon has no confirmation {:?}", params.item),
                ));
            };
            accept_confirmed(shared, &write)
        }
        _ => {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                "a confirmation takes Accept or Dismiss",
            ));
        }
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// Writes a confirmed write as a person, through the one path every write takes ([`write`]).
fn accept_confirmed(shared: &Shared, confirmed: &QueuedWrite) -> QueueAnswerResult {
    let done = board_root(shared, &confirmed.board).and_then(|root| {
        let source =
            source_of(shared, &confirmed.board, &root, &confirmed.source).map_err(source_failed)?;
        write(
            shared,
            Caller::App.actor(),
            &confirmed.board,
            &root,
            &source,
            &confirmed.apply,
        )
    });
    match done {
        Ok(Written::Applied(result)) => {
            if let Applied::Problem(message) = settled(&result) {
                shared.guard.give_up(confirmed, &message);
            }
            QueueAnswerResult::Done {}
        }
        Ok(Written::Queued(queued)) => QueueAnswerResult::Queued { item: queued.item },
        Err(error) => {
            shared.guard.give_up(confirmed, &error.message);
            QueueAnswerResult::Done {}
        }
    }
}

/// Reads a request's params as `T`, or says which method they were not readable for.
fn read_params<T: serde::de::DeserializeOwned>(
    method: &str,
    params: &serde_json::Value,
) -> Result<T, RpcError> {
    serde_json::from_value(params.clone()).map_err(|e| {
        RpcError::new(
            code::INVALID_PARAMS,
            format!("the params of {method} are not readable: {e}"),
        )
    })
}

/// A store that failed, as the error of a request.
fn store_failed(error: StoreError) -> RpcError {
    RpcError::new(code::INTERNAL_ERROR, error.to_string())
}

/// The root of the board a request names, or `NOT_FOUND` naming the board.
fn board_root(shared: &Shared, board: &str) -> Result<String, RpcError> {
    shared
        .store
        .board_root(board)
        .map_err(store_failed)?
        .ok_or_else(|| no_such_board(board))
}

/// The error of a request that names a board the store does not have.
fn no_such_board(board: &str) -> RpcError {
    RpcError::new(
        code::NOT_FOUND,
        format!("the daemon has no board {board:?}; open its folder with board.open first"),
    )
}

/// `config.get` (ts-0098-nx): the settings of a board (the user's layers alone with no board), each with the layer it
/// came from. A problem in a file or a pack is a `CONFLICT` whose message has one line for each, and a key, a profile
/// or a board that is not there is `NOT_FOUND` ([`crate::config_get`]).
fn config_get(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: ConfigGetParams = read_params("config.get", params)?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let root = board_root_of(shared, params.board.as_deref())?;
    let board = params
        .board
        .as_deref()
        .zip(root.as_deref())
        .map(|(id, root)| BoardRef { id, root });
    let tools = tools_path(shared);
    let answer = if session.defaults() {
        shared.config.get_defaults(&params, board, &tools)
    } else {
        shared.config.get(&params, board, &tools)
    };
    match answer {
        Ok(mut result) => {
            if !session.defaults()
                && let Some(board) = board
            {
                apply_questions_notices(shared, board, &mut result);
            }
            Ok(serde_json::to_value(result).expect("a result is JSON"))
        }
        Err(GetError::NotFound(message)) => Err(RpcError::new(code::NOT_FOUND, message)),
        Err(GetError::Refused(message)) => Err(RpcError::new(code::CONFLICT, message)),
    }
}

/// `config.hosts` (ts-0486-hk): `run.hosts` from both user files separately, the board's extra git remote hosts,
/// and the hosts runs on this board asked for that are not already on either file's list.
fn config_hosts(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: ConfigHostsParams = read_params("config.hosts", params)?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let root = board_root(shared, &params.board)?;
    let board = BoardRef {
        id: &params.board,
        root: Path::new(&root),
    };
    let files = shared.config.host_files(board).map_err(|error| match error {
        GetError::NotFound(message) => RpcError::new(code::NOT_FOUND, message),
        GetError::Refused(message) => RpcError::new(code::CONFLICT, message),
    })?;
    let git_hosts =
        crate::run_hosts::remote_hosts(&shared.git_env, Path::new(&root)).unwrap_or_default();
    let listed: HashSet<String> = files
        .iter()
        .flat_map(|file| file.hosts.iter().map(|host| host.to_lowercase()))
        .collect();
    let mut asked = shared
        .store
        .asked_hosts(&params.board)
        .map_err(store_failed)?;
    asked.retain(|item| !listed.contains(&item.host));
    for item in &mut asked {
        item.git = collide_core::run_hosts::is_git_host(&item.host, &git_hosts);
    }
    Ok(serde_json::to_value(ConfigHostsResult {
        files,
        git_hosts,
        asked,
    })
    .expect("a result is JSON"))
}

/// `config.pack_update` (ts-0100-pu): `collide pack update`. The board is required: a pack is updated for one. A fetch
/// may take as long as its timeout, so this answers when it is done and no other request waits on it.
fn config_pack_update(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: ConfigPackUpdateParams = read_params("config.pack_update", params)?;
    refuse_agent(session, "move a pack")?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let root = std::path::PathBuf::from(board_root(shared, &params.board)?);
    let board = BoardRef {
        id: &params.board,
        root: &root,
    };
    match shared
        .config
        .pack_update(&params, board, &tools_path(shared))
    {
        Ok(result) => Ok(serde_json::to_value(result).expect("a result is JSON")),
        Err(PackError::NotFound(message)) => Err(RpcError::new(code::NOT_FOUND, message)),
        Err(PackError::Refused(message)) => Err(RpcError::new(code::CONFLICT, message)),
        Err(PackError::Failed(message)) => Err(RpcError::new(code::INTERNAL_ERROR, message)),
    }
}

/// How a pack request that failed is answered: not found, refused (a conflict with what is there) or broken.
fn pack_error(error: PackError) -> RpcError {
    match error {
        PackError::NotFound(message) => RpcError::new(code::NOT_FOUND, message),
        PackError::Refused(message) => RpcError::new(code::CONFLICT, message),
        PackError::Failed(message) => RpcError::new(code::INTERNAL_ERROR, message),
    }
}

/// The checkout of the board a `config.pack_*` request names, or why the daemon cannot answer.
fn pack_board(shared: &Shared, id: &str) -> Result<std::path::PathBuf, RpcError> {
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    Ok(std::path::PathBuf::from(board_root(shared, id)?))
}

/// `config.pack_list` (ts-0101-bd): `collide pack list`.
fn config_pack_list(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: ConfigPackListParams = read_params("config.pack_list", params)?;
    let root = pack_board(shared, &params.board)?;
    let board = BoardRef {
        id: &params.board,
        root: &root,
    };
    let packs = if session.defaults() {
        shared.config.pack_list_defaults(&tools_path(shared))
    } else {
        shared.config.pack_list(board, &tools_path(shared))
    }
    .map_err(pack_error)?;
    Ok(serde_json::to_value(ConfigPackListResult { packs }).expect("a result is JSON"))
}

/// `config.reset` (ts-0215-gt): the person's `config.yaml`, `packs.yaml` and `packs.lock`, and the folder of the board
/// it names, moved into a new folder of `~/.config/collide/set-aside/` ([`crate::set_aside`]). Nothing is deleted, and
/// the repo, the trust record, other boards' folders and the keychain are not touched. A defaults connection may call
/// it: it is how a window leaves a mode it cannot write in.
fn config_reset(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: ConfigResetParams = read_params("config.reset", params)?;
    refuse_agent(session, "move the user's files aside")?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    if let Some(board) = &params.board {
        board_root(shared, board)?;
    }
    let lines = shared.config.lines();
    let home = lines.home().ok_or_else(|| {
        RpcError::new(
            code::UNAVAILABLE,
            "the daemon knows no home directory, so the user's files cannot be found",
        )
    })?;
    let wall = shared.clocks.read(Clock::Wall).nanos;
    let offset = shared
        .utc_offset_secs
        .unwrap_or_else(|| local_utc_offset(wall));
    let _held = shared.config.hold_writes();
    let done = set_aside::reset(
        &user_config_dir(home),
        params.board.as_deref(),
        &set_aside::stamp(wall, offset),
    )
    .map_err(|message| RpcError::new(code::INTERNAL_ERROR, message))?;
    shared.log.line(&format!(
        "the user's files were set aside in {}",
        done.folder.display()
    ));
    let result = ConfigResetResult {
        folder: done.folder.display().to_string(),
        moved: done.moved,
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `config.pack_add` (ts-0101-bd): `collide pack add`. No board: a user pack is the user's on every board. A fetch
/// may take as long as its timeout.
fn config_pack_add(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: ConfigPackAddParams = read_params("config.pack_add", params)?;
    refuse_agent(session, "add a pack")?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let result = shared
        .config
        .pack_add(&params, &tools_path(shared))
        .map_err(pack_error)?;
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `config.pack_link` (ts-0101-bd): `collide pack link`.
fn config_pack_link(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: ConfigPackLinkParams = read_params("config.pack_link", params)?;
    refuse_agent(session, "link a pack")?;
    let root = pack_board(shared, &params.board)?;
    let board = BoardRef {
        id: &params.board,
        root: &root,
    };
    let result = shared
        .config
        .pack_link(&params, board, &tools_path(shared))
        .map_err(pack_error)?;
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `config.pack_enable` (ts-0101-bd): `collide pack enable` and `disable`.
fn config_pack_enable(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: ConfigPackEnableParams = read_params("config.pack_enable", params)?;
    refuse_agent(session, "switch a pack on or off")?;
    let root = pack_board(shared, &params.board)?;
    let board = BoardRef {
        id: &params.board,
        root: &root,
    };
    let result = shared
        .config
        .pack_enable(&params, board, &tools_path(shared))
        .map_err(pack_error)?;
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `config.set` (ts-0099-bw): a secret to the keychain, or a plain value to the user's file ([`crate::config_get`]).
/// The request's `value` may be a secret, so nothing here reads it into a message: the params that cannot be read are
/// answered without the serde error (which can quote a value), no line is logged for the call, and the answer holds no
/// value.
fn config_set(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: ConfigSetParams = serde_json::from_value(params.clone()).map_err(|_| {
        RpcError::new(
            code::INVALID_PARAMS,
            "the params of config.set are not readable: they need `key`, `value` and `layer`, and may have `board` \
             and `secret`",
        )
    })?;
    refuse_agent(session, "change the person's settings")?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let root = board_root_of(shared, params.board.as_deref())?;
    let board = params
        .board
        .as_deref()
        .zip(root.as_deref())
        .map(|(id, root)| BoardRef { id, root });
    match shared.config.set(&params, board, &tools_path(shared)) {
        Ok(result) => {
            // A provider reads its settings and secrets when it starts: the next call starts it with the new ones
            // (ts-0113-ck). A user key stops the pack's providers on every board, a repo key on its board's.
            let only = match params.layer {
                ConfigWriteLayer::User => None,
                ConfigWriteLayer::Repo => params.board.as_deref(),
            };
            shared.sources.stop_pack(only, &params.key);
            Ok(serde_json::to_value(result).expect("a result is JSON"))
        }
        Err(SetError::NotFound(message)) => Err(RpcError::new(code::NOT_FOUND, message)),
        Err(SetError::Invalid(message)) => Err(RpcError::new(code::INVALID_PARAMS, message)),
        Err(SetError::Refused(message)) => Err(RpcError::new(code::CONFLICT, message)),
        Err(SetError::Failed(message)) => Err(RpcError::new(code::INTERNAL_ERROR, message)),
    }
}

/// The root of the board a request names, or `None` for a request with no board.
fn board_root_of(
    shared: &Shared,
    board: Option<&str>,
) -> Result<Option<std::path::PathBuf>, RpcError> {
    board
        .map(|id| board_root(shared, id).map(std::path::PathBuf::from))
        .transpose()
}

/// The `PATH` the tools a pack needs are looked for on: where the user's login shell finds them, once it has been
/// captured.
fn tools_path(shared: &Shared) -> std::ffi::OsString {
    captured_path(&shared.env)
}

/// The `PATH` of the captured environment, or the process's own before there is one.
fn captured_path(env: &Mutex<Option<BaseEnvironment>>) -> std::ffi::OsString {
    env.lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|env| env.vars.get("PATH").cloned())
        .map(std::ffi::OsString::from)
        .or_else(|| std::env::var_os("PATH"))
        .unwrap_or_default()
}

/// `board.open` (ts-0075-hj): any folder in a git checkout becomes the board of that checkout's repository, and the
/// same board each time. A folder that is not in a checkout answers no board and a failed `git_repo` check. With
/// `init_git` the daemon runs `git init` there first (Make it one, ts-0192-es), and opens the new repository as any
/// other; in a checkout `init_git` does nothing more. The answer also carries the checks for `claude`
/// ([`claude_checks`]) and, for a checkout with GitHub to read, the one for `gh` ([`gh_check`]): they name a fix and
/// never stop the board.
///
/// The board is rooted at the repository's main checkout (ts-0191-nv): a folder inside a linked worktree opens the
/// board of its repository with the worktree as a line of it, and the main checkout opens the same board.
fn board_open(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: BoardOpenParams = read_params("board.open", params)?;
    if params.init_git {
        refuse_agent(session, "make a folder a git repository")?;
        if session.defaults() {
            return Err(refused_in_defaults("board.open` with `init_git"));
        }
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let folder = absolute_root(&params.root)?;
    if params.init_git {
        make_repository(shared, folder)?;
    }
    let git = boards_checkouts(shared, folder);
    let claude = claude_first_run_checks(shared);
    let result = match git {
        Err(message) => BoardOpenResult {
            board: None,
            checks: first_run_checks(boards::git_repo_failed(message), claude, None),
        },
        Ok((checkout, line)) => {
            let root = checkout.root.display().to_string();
            let id = shared
                .store
                .open_board(&root, &|name| shared.board_name_taken(name))
                .map_err(store_failed)?;
            // Opening marks nothing: the command line opens boards too, and must not move the board a window opens
            // on. A window says what it opened or picked with `board.pick`.
            let opened_at = shared
                .store
                .boards()
                .map_err(store_failed)?
                .into_iter()
                .find(|board| board.id == id)
                .and_then(|board| board.last_opened_ms);
            shared.note_root_commits(&id, &checkout.root);
            let checkouts: Vec<boards::Checkout> =
                std::iter::once(checkout.clone()).chain(line).collect();
            let lines = shared.config.lines();
            let summary = if session.defaults() {
                lines.summary_defaults(&id, &root, &checkouts)
            } else {
                with_role_problems(
                    shared,
                    lines.summary(&id, &root, &checkouts, &tools_path(shared)),
                )
            };
            // One read of the checkout's `origin`: the summary names its repository, and the `gh` check asks for it.
            let origin = origin_of(&checkout.root, &shared.git_env);
            let gh = gh_first_run_check(shared, &checkout.root, origin.as_deref());
            BoardOpenResult {
                board: Some(BoardSummary {
                    last_opened_ms: opened_at,
                    github_origin: origin,
                    ..summary
                }),
                checks: first_run_checks(boards::git_repo_ok(&checkout), claude, gh),
            }
        }
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `board.pick` (ts-0218-sc; 0.11, Line selector): the person picked `board` in the board menu, so it is the board the
/// next window opens on. A window sends it for a board it picks or opens; `board.open` itself marks nothing, so the
/// command line's opens do not move the window. The method is not one a defaults connection is
/// served ([`defaults_serves`]): that mode saves nothing, so a pick there is refused and not recorded.
fn board_pick(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: BoardPickParams = read_params("board.pick", params)?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    if mark_board_opened(shared, &params.board)?.is_none() {
        return Err(no_such_board(&params.board));
    }
    Ok(serde_json::to_value(Ack {}).expect("a result is JSON"))
}

/// `board.ecosystems` (ts-0623-ec): read-only. The repo's top-level names and the PATH of the base environment.
fn board_ecosystems(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let BoardEcosystemsParams { board } = read_params("board.ecosystems", params)?;
    ecosystems_of(shared, &board)
}

/// `board.set_ecosystems` (ts-0623-ec): records the caches the person turned on. Runs started after it get them.
fn board_set_ecosystems(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let BoardSetEcosystemsParams { board, enabled } = read_params("board.set_ecosystems", params)?;
    refuse_agent(session, "turn build caches on")?;
    if shared
        .store
        .board_root(&board)
        .map_err(store_failed)?
        .is_none()
    {
        return Err(no_such_board(&board));
    }
    ecosystems::write(data_dir(shared)?, &board, &enabled)
        .map_err(|error| RpcError::new(code::INTERNAL_ERROR, error.to_string()))?;
    ecosystems_of(shared, &board)
}

fn ecosystems_of(shared: &Shared, board: &str) -> Result<serde_json::Value, RpcError> {
    let failed = |error: std::io::Error| RpcError::new(code::INTERNAL_ERROR, error.to_string());
    let Some(root) = shared.store.board_root(board).map_err(store_failed)? else {
        return Err(no_such_board(board));
    };
    let names = ecosystems::top_level(Path::new(&root)).map_err(failed)?;
    let found = collide_core::ecosystems::detect(&names);
    let base = wait_for_environment(&shared.env, shared.capture.timeout + CAPTURE_WAIT_MARGIN);
    let path = base
        .as_ref()
        .and_then(|base| base.vars.get("PATH"))
        .map(String::as_str);
    let caches = collide_core::ecosystems::CACHES
        .iter()
        .filter(|kind| found.contains(&kind.ecosystem))
        .map(|kind| EcosystemCache {
            id: kind.id.to_string(),
            title: kind.title.to_string(),
            detail: kind.detail.to_string(),
            unavailable: match kind.tool {
                Some(tool) if find_on_path(tool, path).is_none() => Some(format!(
                    "{tool} is not on your PATH. Collide does not install it."
                )),
                _ => kind.unsupported.map(str::to_string),
            },
        })
        .collect();
    let result = BoardEcosystemsResult {
        ecosystems: found.iter().map(|name| name.to_string()).collect(),
        caches,
        enabled: ecosystems::read(data_dir(shared)?, board).map_err(failed)?,
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

fn board_imports_folder(shared: &Shared, board: &str) -> Result<Option<PathBuf>, RpcError> {
    let Some(root) = shared.store.board_root(board).map_err(store_failed)? else {
        return Err(no_such_board(board));
    };
    let lines = shared.config.lines();
    Ok(crate::session_import::sessions_folder(
        lines.home(),
        Path::new(&root),
    ))
}

/// `board.imports` (0.13, ts-0447-mw): read-only status and exact `~/.claude/projects/<repo key>` folder path.
fn board_imports(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let BoardImportsParams { board } = read_params("board.imports", params)?;
    let folder = board_imports_folder(shared, &board)?;
    let result = crate::session_import::status(&shared.store, &board, folder.as_deref())
        .map_err(store_failed)?;
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `board.import_sessions` (0.13, ts-0447-mw): opt-in import of figures only from the repo's past Claude transcripts.
fn board_import_sessions(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let BoardImportSessionsParams { board } = read_params("board.import_sessions", params)?;
    refuse_agent(session, "import past Claude sessions")?;
    let folder = board_imports_folder(shared, &board)?;
    if let Some(path) = folder.as_deref()
        && path.is_dir()
    {
        let now_ms = shared.clocks.read(Clock::Wall).nanos / 1_000_000;
        crate::session_import::import_folder(&shared.store, &board, path, now_ms)
            .map_err(store_failed)?;
    }
    let result = crate::session_import::status(&shared.store, &board, folder.as_deref())
        .map_err(store_failed)?;
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `board.remove_imports` (0.13, ts-0447-mw): remove all imported past Claude sessions for `board` whole.
fn board_remove_imports(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let BoardRemoveImportsParams { board } = read_params("board.remove_imports", params)?;
    refuse_agent(session, "remove imported Claude sessions")?;
    let folder = board_imports_folder(shared, &board)?;
    crate::session_import::remove_board_imports(&shared.store, &board).map_err(store_failed)?;
    let result = crate::session_import::status(&shared.store, &board, folder.as_deref())
        .map_err(store_failed)?;
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `board.remove` (ts-0222-gx; 0.2, Boards and lines): takes a board out of Collide. It hides the board: the board
/// leaves `board.list`, its providers and corpus stop, its corpus cache is dropped and its private toolchain cache is
/// deleted (ts-0257-gs; a folder of clones that opening the board again makes anew, deleted by its exact path), and
/// everything else of it is kept (its scratch tasks, its runs, the person's files for it and what was trusted).
/// `board.open` of its folder brings it back as the same board. A run in progress on the board refuses it, and the run
/// is not stopped. Every subscribed window is told with `board.changed`. The method is not one a defaults connection
/// is served ([`defaults_serves`]).
fn board_remove(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: BoardRemoveParams = read_params("board.remove", params)?;
    refuse_agent(session, "remove a board")?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let board = &params.board;
    if shared
        .store
        .board_root(board)
        .map_err(store_failed)?
        .is_none()
    {
        return Err(
            if shared.store.is_board_removed(board).map_err(store_failed)? {
                RpcError::new(
                    code::NOT_FOUND,
                    format!(
                        "the board {board} was already removed; open its folder with board.open to bring it back"
                    ),
                )
            } else {
                no_such_board(board)
            },
        );
    }
    let live = shared
        .store
        .runs(&RunFilter {
            board: Some(board),
            task: None,
            scope: RunScope::Live,
            before: None,
            limit: 1,
        })
        .map_err(store_failed)?;
    if let Some(run) = live.first() {
        return Err(RpcError::new(
            code::CONFLICT,
            format!(
                "run {} is in progress on the board {board}, so it was not removed. Stop the run or wait for it to \
                 end, then remove the board",
                run.run
            ),
        ));
    }
    // The clone would put the cache back after it was deleted, and deleting under it would fail it.
    if shared.file_runs.cache_is_being_made(board) {
        return Err(RpcError::new(
            code::CONFLICT,
            format!(
                "the board {board} was not removed: its toolchain cache is being made. Remove the board when it is \
                 done"
            ),
        ));
    }
    // Before the board is hidden, so a cache that cannot be deleted leaves the board listed and the call can be made
    // again.
    if let Some(data_dir) = shared.paths.runs_dir.parent() {
        match toolchain_cache::remove(data_dir, board) {
            Ok(true) => shared
                .log
                .line(&format!("board {board}: its toolchain cache was deleted")),
            Ok(false) => {}
            Err(message) => {
                return Err(RpcError::new(
                    code::INTERNAL_ERROR,
                    format!("the board {board} was not removed: {message}"),
                ));
            }
        }
    }
    let now_ms = shared.clocks.read(Clock::Wall).nanos / 1_000_000;
    match shared
        .store
        .remove_board(board, now_ms)
        .map_err(store_failed)?
    {
        Removal::Removed => {}
        Removal::AlreadyRemoved | Removal::Unknown => return Err(no_such_board(board)),
    }
    // The providers and the corpus stop as on a move; the cache is a copy, so it is dropped.
    shared.sources.stop_board(board);
    if let Some(corpora) = shared.corpora.get() {
        corpora.remove(board).map_err(store_failed)?;
    }
    shared.hub.publish_board(BoardChanged {
        removed: vec![board.clone()],
    });
    Ok(serde_json::to_value(Ack {}).expect("a result is JSON"))
}

/// The data folder, which holds the toolchain caches.
fn data_dir(shared: &Shared) -> Result<&Path, RpcError> {
    shared
        .paths
        .runs_dir
        .parent()
        .ok_or_else(|| RpcError::new(code::INTERNAL_ERROR, "the runs folder has no parent"))
}

/// Why the cache of `board` cannot be cleared now.
fn cache_blocked(shared: &Shared, board: &str) -> Result<Option<String>, RpcError> {
    let live = shared
        .store
        .runs(&RunFilter {
            board: Some(board),
            task: None,
            scope: RunScope::Live,
            before: None,
            limit: 1,
        })
        .map_err(store_failed)?;
    Ok(match live.first() {
        Some(run) => Some(format!(
            "run {} is in progress on this board and writes the cache. Stop it or wait for it to end",
            run.run
        )),
        None if shared.file_runs.cache_is_being_made(board) => {
            Some("the cache is being made. Clear it when that is done".to_string())
        }
        None => None,
    })
}

/// The runs whose work was merged or thrown away.
fn settled_runs(shared: &Shared) -> Result<HashSet<String>, RpcError> {
    let mut settled: HashSet<String> = shared
        .store
        .merged_runs()
        .map_err(store_failed)?
        .into_keys()
        .collect();
    settled.extend(
        shared
            .store
            .discarded_runs()
            .map_err(store_failed)?
            .into_keys(),
    );
    Ok(settled)
}

/// `workspace.disk` (ts-0560-cc): the sizes of a board's toolchain cache and of the folders of its runs that are over,
/// each with why it cannot be cleared when it cannot.
fn workspace_disk(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let WorkspaceDiskParams { board } = read_params("workspace.disk", params)?;
    if shared
        .store
        .board_root(&board)
        .map_err(store_failed)?
        .is_none()
    {
        return Err(no_such_board(&board));
    }
    let stats = toolchain_cache::inspect(data_dir(shared)?, &board)
        .map_err(|message| RpcError::new(code::INTERNAL_ERROR, message))?;
    let cache = if stats.total_bytes == 0 {
        None
    } else {
        Some(DiskCache {
            bytes: stats.total_bytes,
            blocked: cache_blocked(shared, &board)?,
        })
    };
    let rows = shared
        .store
        .runs(&RunFilter {
            board: Some(&board),
            task: None,
            scope: RunScope::Finished,
            before: None,
            limit: u32::MAX,
        })
        .map_err(store_failed)?;
    let settled = settled_runs(shared)?;
    let runs = rows
        .into_iter()
        .filter_map(|row| {
            let folders = shared.file_runs.run_folders(&row.run, &settled);
            (folders.bytes > 0).then_some(DiskRun {
                run: row.run,
                workflow: row.workflow,
                bytes: folders.bytes,
                ended_ms: row.ended_ms,
                blocked: folders.blocked,
            })
        })
        .collect();
    Ok(serde_json::to_value(WorkspaceDiskResult { cache, runs }).expect("a result is JSON"))
}

/// `workspace.clear` (ts-0560-cc): deletes a board's toolchain cache, which the next run makes again, or the folders
/// of one run that is over and whose work is merged or thrown away.
fn workspace_clear(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let WorkspaceClearParams { board, run } = read_params("workspace.clear", params)?;
    refuse_agent(session, "clear a board's folders")?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    if shared
        .store
        .board_root(&board)
        .map_err(store_failed)?
        .is_none()
    {
        return Err(no_such_board(&board));
    }
    let cleared = match &run {
        None => match cache_blocked(shared, &board)? {
            Some(why) => Err(why),
            // Looked at again under the hold: a run may have started since. The first look keeps a refused clear
            // from holding back the next phase of a run that was already going.
            None => match shared.file_runs.hold_cache(&board) {
                None => Err("the cache is already being cleared".to_string()),
                Some(_held) => match cache_blocked(shared, &board)? {
                    Some(why) => Err(why),
                    None => toolchain_cache::clear(data_dir(shared)?, &board, false).map(|_| ()),
                },
            },
        },
        Some(run) => {
            let row = shared
                .store
                .run(run)
                .map_err(store_failed)?
                .filter(|row| row.board.as_deref() == Some(board.as_str()))
                .ok_or_else(|| {
                    RpcError::new(
                        code::NOT_FOUND,
                        format!("the board {board} has no run {run}"),
                    )
                })?;
            if crate::run_store::is_live(&row.state) {
                Err(format!(
                    "run {run} is in progress. Stop it or wait for it to end"
                ))
            } else {
                shared
                    .file_runs
                    .clear_run_folders(&shared.phases, run, &settled_runs(shared)?)
            }
        }
    };
    let what = run.as_deref().unwrap_or("toolchain cache");
    let result = match cleared {
        Ok(()) => {
            shared.log.line(&format!("board {board}: cleared {what}"));
            WorkspaceClearResult::Cleared {}
        }
        Err(message) => WorkspaceClearResult::Refused { message },
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// Marks `board` as opened or picked now, and gives the time it was marked with. `None` when the store has no such
/// board.
fn mark_board_opened(shared: &Shared, board: &str) -> Result<Option<u64>, RpcError> {
    let now_ms = shared.clocks.read(Clock::Wall).nanos / 1_000_000;
    shared
        .store
        .mark_board_opened(board, now_ms)
        .map_err(store_failed)
}

/// `board.checks` (ts-0192-es): the checks `board.open` answers for a folder, and nothing else, for the page's Check
/// again. It opens no board and writes nothing: no store row, no folder, no trust entry, and never `git init`.
fn board_checks(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: BoardChecksParams = read_params("board.checks", params)?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let folder = absolute_root(&params.root)?;
    let (git, gh) = match boards_checkouts(shared, folder) {
        Ok((checkout, _)) => {
            let origin = origin_of(&checkout.root, &shared.git_env);
            (
                boards::git_repo_ok(&checkout),
                gh_first_run_check(shared, &checkout.root, origin.as_deref()),
            )
        }
        Err(message) => (boards::git_repo_failed(message), None),
    };
    let checks = first_run_checks(git, claude_first_run_checks(shared), gh);
    Ok(serde_json::to_value(BoardChecksResult { checks }).expect("a result is JSON"))
}

/// `root` as a path, which must be absolute.
fn absolute_root(root: &str) -> Result<&Path, RpcError> {
    let folder = Path::new(root);
    if folder.is_absolute() {
        return Ok(folder);
    }
    Err(RpcError::new(
        code::INVALID_PARAMS,
        format!("`root` must be an absolute path, and `{root}` is not"),
    ))
}

/// Runs `git init` in `folder` when it is a folder that is in no checkout. A folder in a checkout is left as it is, and
/// so is one that is gone: `board.open` then answers what it finds, as it does without `init_git`.
fn make_repository(shared: &Shared, folder: &Path) -> Result<(), RpcError> {
    let in_checkout = match boards::in_checkout(folder, &shared.git_env) {
        Ok(in_checkout) => in_checkout,
        Err(_) => return Ok(()),
    };
    if in_checkout {
        return Ok(());
    }
    boards::init_repository(folder, &shared.git_env)
        .map_err(|message| RpcError::new(code::INTERNAL_ERROR, message))?;
    shared
        .log
        .line(&format!("made `{}` a git repository", folder.display()));
    Ok(())
}

/// The checks for `claude`, in the base environment: it waits for the first capture, which always ends within its own
/// timeout, and then for at most [`CHECK_TIMEOUT`] on `claude` itself (the two reads side by side).
fn claude_first_run_checks(shared: &Shared) -> Vec<FirstRunCheck> {
    let env = first_run_environment(shared);
    claude_checks(
        env.as_ref(),
        &ClaudeProbes {
            versions: &shared.claude,
            login: shared.claude_login.as_ref(),
            timeout: shared.claude_check_timeout,
        },
    )
}

/// The environment the first-run checks run `claude` and `gh` in: the base environment, waited for as above. Not
/// scrubbed (ts-0247-vb): the checks are Collide's own calls to `claude` (its version and its sign-in) and to `gh` (its
/// sign-in), and a sign-in check needs the person's own credentials to tell whether the program can run.
fn first_run_environment(shared: &Shared) -> Option<BTreeMap<String, String>> {
    let base = wait_for_environment(&shared.env, shared.capture.timeout + CAPTURE_WAIT_MARGIN);
    base.map(|base| base.for_child(&env_strip(), &BTreeMap::new()))
}

/// The `gh_logged_in` check (ts-0289-fe) for the checkout at `root`, whose `origin` is `origin` ([`origin_of`]), when
/// it has GitHub to read: an `origin` on github.com, or repos in its `board.yaml` ([`github_to_read`]). `None` for any
/// other checkout, and then no `gh` runs.
fn gh_first_run_check(shared: &Shared, root: &Path, origin: Option<&str>) -> Option<FirstRunCheck> {
    let repos = github_to_read(root, &shared.git_env, origin);
    if repos.is_empty() {
        return None;
    }
    let env = first_run_environment(shared);
    Some(gh_check(
        env.as_ref(),
        &repos,
        shared.gh_login.as_ref(),
        shared.claude_check_timeout,
    ))
}

/// The `git_repo` check first, as the page lists them, then the checks for `claude`, then the one for `gh` when the
/// folder has GitHub to read.
fn first_run_checks(
    git: FirstRunCheck,
    claude: Vec<FirstRunCheck>,
    gh: Option<FirstRunCheck>,
) -> Vec<FirstRunCheck> {
    std::iter::once(git).chain(claude).chain(gh).collect()
}

/// The board's own checkout for `folder`, and the checkout of `folder` when it is a linked worktree of it: `board.open`
/// and `board.locate` root a board at the main checkout. `Err` is Collide's message for why the folder is not a
/// checkout, or its repository's main checkout cannot be read.
fn boards_checkouts(
    shared: &Shared,
    folder: &Path,
) -> Result<(boards::Checkout, Option<boards::Checkout>), String> {
    let opened = boards::checkout_of(folder, &shared.git_env)?;
    let root = boards::board_checkout(&opened, &shared.git_env)?;
    let line = (opened.root != root.root).then_some(opened);
    Ok((root, line))
}

/// `board.locate` (ts-0191-nv; 0.2, Boards and lines): points a board whose folder moved at the folder it is in now.
/// The folder must be the same repository: it shares a root commit with what the board recorded. The board keeps its
/// name, so its scratch tasks, views and pack data stay, and its trust entry is carried to the new root. Nothing is
/// deleted.
fn board_locate(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: BoardLocateParams = read_params("board.locate", params)?;
    refuse_agent(session, "move a board")?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let old_root = board_root(shared, &params.board)?;
    let folder = Path::new(&params.path);
    if !folder.is_absolute() {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            format!(
                "`path` must be an absolute path, and `{}` is not",
                params.path
            ),
        ));
    }
    let (checkout, _) = boards_checkouts(shared, folder)
        .map_err(|message| RpcError::new(code::INVALID_PARAMS, message))?;
    let root = checkout.root.display().to_string();
    let stored = shared.store.boards().map_err(store_failed)?;
    if let Some(other) = stored
        .iter()
        .find(|other| other.root == root && other.id != params.board)
    {
        return Err(RpcError::new(
            code::CONFLICT,
            format!(
                "`{root}` is already the board {}: only one board has a folder. Open that board, or choose \
                 another folder",
                other.id
            ),
        ));
    }
    if let Some(removed) = shared.store.removed_board_at(&root).map_err(store_failed)? {
        return Err(RpcError::new(
            code::CONFLICT,
            format!(
                "`{root}` belongs to the board {removed}, which was removed from Collide. Open that folder to bring \
                 {removed} back, or choose another folder"
            ),
        ));
    }
    let recorded = stored
        .iter()
        .find(|board| board.id == params.board)
        .and_then(|board| board.root_commits.clone());
    let found = boards::root_commits(&checkout.root, &shared.git_env)
        .map_err(|message| RpcError::new(code::INTERNAL_ERROR, message))?;
    let checked = boards::same_repository(recorded.as_deref(), &found, &checkout.root)
        .map_err(|reason| RpcError::new(code::CONFLICT, reason))?;
    if root != old_root {
        shared
            .store
            .move_board(&params.board, &root)
            .map_err(store_failed)?;
        shared
            .config
            .lines()
            .move_trust(&old_root, &root)
            .map_err(|error| {
                RpcError::new(
                    code::INTERNAL_ERROR,
                    format!(
                        "the board moved to `{root}`, but what you trusted could not be carried over \
                         ({error:?}); review and trust its line again"
                    ),
                )
            })?;
        // The providers and the corpus began at the old root; the next look starts them at the new one.
        shared.sources.stop_board(&params.board);
        if let Some(corpora) = shared.corpora.get() {
            corpora.restart(&params.board, &checkout.root);
        }
    }
    shared.note_root_commits(&params.board, &checkout.root);
    let summary = with_role_problems(
        shared,
        shared.config.lines().summary(
            &params.board,
            &root,
            std::slice::from_ref(&checkout),
            &tools_path(shared),
        ),
    );
    let note = (!checked).then(|| {
        "Collide had no record of the old repository, so it could not check that this folder is the same one. \
         The board now points here."
            .to_string()
    });
    Ok(serde_json::to_value(BoardLocateResult {
        board: summary,
        note,
    })
    .expect("a result is JSON"))
}

/// A run's agent may not change what the person trusts, what the repo holds or the person's settings (0.9: trust is
/// the person's act, and adding a user pack or linking a folder trusts it). So `board.init`, `board.trust`,
/// `config.set` and the `config.pack_*` writes are refused to it ([`refuse_agent`]); the reads are not.
fn refuse_run_agent(session: &Session, what: &str) -> Result<(), RpcError> {
    match session.caller() {
        Caller::RunAgent { run } => Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("the agent of run {run} may not {what}"),
        )),
        _ => Ok(()),
    }
}

/// As [`refuse_run_agent`], and the Desk is refused too. The Desk does what a person could do from a terminal, but not
/// what decides what an agent may do: it would then widen its own limits.
fn refuse_agent(session: &Session, what: &str) -> Result<(), RpcError> {
    match session.caller().agent() {
        Some(agent) => Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("{agent} may not {what}"),
        )),
        None => Ok(()),
    }
}

/// `board.stack_presets`: reads the top-level names of the folder's repository, resolved as `board.checks` does, or of
/// the folder itself when it is in no checkout.
fn board_stack_presets(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: BoardStackPresetsParams = read_params("board.stack_presets", params)?;
    let folder = absolute_root(&params.root)?;
    let root = boards_checkouts(shared, folder)
        .map_or_else(|_| folder.to_path_buf(), |(checkout, _)| checkout.root);
    // A folder that cannot be read shows no preset: `board.checks` is what says why it cannot be opened.
    let presets = crate::stack_presets::detect_repo_presets(&root).unwrap_or_default();
    Ok(serde_json::to_value(BoardStackPresetsResult { presets }).expect("a result is JSON"))
}

/// `board.promote_ruling` (ts-0331-jy): a person's alone, since the file steers every later run.
fn board_promote_ruling(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: BoardPromoteRulingParams = read_params("board.promote_ruling", params)?;
    refuse_agent(session, "add to a repo's instructions")?;
    let repo_root = pack_board(shared, &params.board)?;
    let target_rel_path = params.file.clone();
    let _watch_guard = shared.desk_mutation_gate.enter(&repo_root);
    let written = promote_to_instructions(&PromoteRequest {
        repo_root: repo_root.clone(),
        target_rel_path: params.file,
        rule_text: params.rule,
        source_label: params.source,
        actor: ActorKind::Person,
        record_commit: params.commit,
    })
    .map_err(|error| {
        if let PromoteError::RecordFailed {
            written_rel_path: Some(rel),
            ..
        } = &error
        {
            shared.note_own_write(&repo_root, std::slice::from_ref(rel));
        }
        let code = match &error {
            PromoteError::EmptyRule
            | PromoteError::BadTargetPath { .. }
            | PromoteError::SymlinkRefused(_) => code::INVALID_PARAMS,
            PromoteError::NotPerson => code::NOT_PERMITTED,
            PromoteError::RecordFailed { .. } => code::CONFLICT,
            PromoteError::Io(_) => code::INTERNAL_ERROR,
        };
        RpcError::new(code, error.to_string())
    })?;
    if let Some(sha) = &written.commit {
        shared.note_own_commit(&repo_root, sha);
    } else if written.added {
        let rel = written
            .file_path
            .strip_prefix(&repo_root)
            .ok()
            .and_then(|p| p.to_str())
            .unwrap_or(&target_rel_path);
        shared.note_own_write(&repo_root, &[rel.to_string()]);
    }
    drop(_watch_guard);
    Ok(serde_json::to_value(BoardPromoteRulingResult {
        bullet: written.bullet,
        added: written.added,
        commit: written.commit,
    })
    .expect("a result is JSON"))
}

/// `board.init` (ts-0102-vu, ts-0194-qp): `collide init`, the starter `.collide/board.yaml` of a board and a copy of
/// the person's saved views of it ([`crate::board_init`]). A write is then recorded as trusted for this line of this
/// board, so the person's own commit of it asks nothing.
fn board_init(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: BoardInitParams = read_params("board.init", params)?;
    refuse_agent(session, "write a board's files")?;
    let root = pack_board(shared, &params.board)?;
    let lines = shared.config.lines();
    let views = match lines.home() {
        Some(home) => Some(
            personal_dir(home, &params.board)
                .map_err(|message| RpcError::new(code::CONFLICT, message))?,
        ),
        None => None,
    };
    let written =
        crate::board_init::init(&root, views.as_deref(), params.dry_run).map_err(|error| {
            match error {
                crate::board_init::InitError::Exists(message) => {
                    RpcError::new(code::CONFLICT, message)
                }
                crate::board_init::InitError::Failed(message) => {
                    RpcError::new(code::INTERNAL_ERROR, message)
                }
            }
        })?;
    let trusted = written.written
        && lines
            .trust_written(
                BoardRef {
                    id: &params.board,
                    root: &root,
                },
                &tools_path(shared),
                &written.inputs(),
            )
            .unwrap_or_else(|error| {
                // The files are written; the person is asked to trust them as a teammate would be.
                shared.log.line(&format!(
                    "board {}: recording what Share wrote as trusted failed: {}",
                    params.board,
                    line_error(error).message
                ));
                false
            });
    Ok(serde_json::to_value(written.result(trusted)).expect("a result is JSON"))
}

fn line_error(error: LineError) -> RpcError {
    match error {
        LineError::NotFound(message) => RpcError::new(code::NOT_FOUND, message),
        LineError::Refused(message) => RpcError::new(code::CONFLICT, message),
        LineError::Invalid(message) => RpcError::new(code::INVALID_PARAMS, message),
        LineError::Failed(message) => RpcError::new(code::INTERNAL_ERROR, message),
    }
}

/// `board.trust` (ts-0102-vu): `collide trust`, the line's hash recorded outside the repo ([`crate::board_lines`]).
fn board_trust(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: BoardTrustParams = read_params("board.trust", params)?;
    refuse_agent(session, "trust a line's packs")?;
    let root = pack_board(shared, &params.board)?;
    let board = BoardRef {
        id: &params.board,
        root: &root,
    };
    let result = shared
        .config
        .lines()
        .trust(board, &params, &tools_path(shared))
        .map_err(line_error)?;
    // The corpus lists the packs that were refused until now at its next look; this makes that look now.
    if let Some(service) = shared
        .corpora
        .get()
        .and_then(|corpora| corpora.get(&params.board))
    {
        service.wake();
    }
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `board.trust_review` (ts-0102-vu): what a person sees before they trust a line. It writes nothing.
fn board_trust_review(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: BoardTrustReviewParams = read_params("board.trust_review", params)?;
    let root = pack_board(shared, &params.board)?;
    let board = BoardRef {
        id: &params.board,
        root: &root,
    };
    if session.defaults() {
        let nothing = shared.config.lines().review_defaults();
        return Ok(serde_json::to_value(nothing).expect("a result is JSON"));
    }
    let result = shared
        .config
        .lines()
        .review(board, &params.line, &tools_path(shared))
        .map_err(line_error)?;
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `summary` with the problems the board's `roles` setting has against the planning source's kinds (ts-0135-cx),
/// added to its line. They are known once the source has started, which is at the first look at the board's tasks.
fn with_role_problems(shared: &Shared, mut summary: BoardSummary) -> BoardSummary {
    let problems = shared.sources.role_problems(&summary.id);
    if let Some(line) = summary.lines.first_mut() {
        for problem in problems {
            if !line.problems.contains(&problem) {
                line.problems.push(problem);
            }
        }
    }
    summary
}

/// What `board.list` finds at a board's folder (ts-0221-pp): its checkout, and why the board is missing when it is.
/// A folder that is gone, or that `git` says is in no checkout, or whose checkout has root commits none of which the
/// board recorded, makes the board missing, and a missing board has no checkout, so no line. Any other failure (`git`
/// not found, a checkout that cannot be read) keeps the board as it was: no checkout and not missing. A board with no
/// record of its commits is never another repository, and a checkout with no commit cannot be told.
fn board_folder(
    shared: &Shared,
    board: &StoredBoard,
) -> (Option<boards::Checkout>, Option<MissingReason>) {
    let checkout = match boards::checkout_or_why(Path::new(&board.root), &shared.git_env) {
        Ok(checkout) => checkout,
        Err(NotACheckout::Gone(_)) => return (None, Some(MissingReason::Gone)),
        Err(NotACheckout::NotInOne(_)) => return (None, Some(MissingReason::NotACheckout)),
        Err(NotACheckout::Unknown(_)) => return (None, None),
    };
    // A board's root is the top of its checkout (`board.open` and `board.locate` keep that). A folder whose top is
    // elsewhere is inside another checkout: it is no longer the board's, and that checkout's commits are not the
    // board's to record.
    if checkout.root != Path::new(&board.root) {
        return (None, Some(MissingReason::NotACheckout));
    }
    // A board with its folder is read for its root commits once, so a board from before they were recorded gets them
    // at its next list (ts-0191-nv).
    let Some(recorded) = &board.root_commits else {
        shared.note_root_commits(&board.id, &checkout.root);
        return (Some(checkout), None);
    };
    match boards::root_commits(&checkout.root, &shared.git_env) {
        Ok(found) if boards::is_other_repository(recorded, &found) => {
            (None, Some(MissingReason::OtherRepository))
        }
        _ => (Some(checkout), None),
    }
}

/// `board.list`: the boards opened before, from the store. A board's line is the branch its checkout is on now, read
/// from git; a board whose folder is gone or is no longer a checkout is listed with no line, and with the reason the
/// corpus gives for not reading its sources.
fn board_list(shared: &Shared, session: &Session) -> Result<serde_json::Value, RpcError> {
    let lines = shared.config.lines();
    let tools = tools_path(shared);
    let boards = shared
        .store
        .boards()
        .map_err(store_failed)?
        .into_iter()
        .map(|board| {
            let (checkout, missing_reason) = board_folder(shared, &board);
            let defaults = session.defaults();
            let summary = if defaults {
                lines.summary_defaults(&board.id, &board.root, checkout.as_slice())
            } else {
                with_role_problems(
                    shared,
                    lines.summary(&board.id, &board.root, checkout.as_slice(), &tools),
                )
            };
            BoardSummary {
                missing: missing_reason.is_some(),
                missing_reason,
                last_opened_ms: board.last_opened_ms,
                // The sources the person's files could not give are not a defaults connection's to see.
                sources_unread: shared
                    .corpora
                    .get()
                    .and_then(|corpora| corpora.get(&board.id))
                    .and_then(|service| service.sources_unread())
                    .filter(|_| !defaults),
                // What a source of the board last read, with no `git` per board; `board.open` reads it itself.
                github_origin: shared
                    .corpora
                    .get()
                    .and_then(|corpora| corpora.get(&board.id))
                    .and_then(|service| service.github_origin()),
                ..summary
            }
        })
        .collect();
    Ok(serde_json::to_value(BoardListResult { boards }).expect("a result is JSON"))
}

/// The source `name` of `board`, started if need be ([`Sources::source`]).
fn source_of(shared: &Shared, board: &str, root: &str, name: &str) -> Result<Source, SourceError> {
    let board = BoardRef {
        id: board,
        root: Path::new(root),
    };
    shared.sources.source(board, name, &tools_path(shared))
}

/// A source's failure as the error of a request.
fn source_failed(error: SourceError) -> RpcError {
    match error {
        SourceError::Refused(message) => RpcError::new(code::CONFLICT, message),
        SourceError::NoSource(message) | SourceError::Unsupported(message) => {
            RpcError::new(code::INVALID_PARAMS, message)
        }
        SourceError::Unavailable(message) => RpcError::new(code::UNAVAILABLE, message),
        SourceError::Failed(message) => RpcError::new(code::INTERNAL_ERROR, message),
    }
}

/// `task.list` (ts-0116-wh, ts-0119-tj): the board's corpus, through a view when the request names or gives one. It
/// starts the board's corpus if it has not, and answers at once with the cached tasks (`refreshing`) while the first
/// listing runs. A named view is one of [`task_views`], by its full name or by its bare one ([`find_view`],
/// ts-0135-cx): a name no view has is `NOT_FOUND`, a bare name several views have is `INVALID_PARAMS` that lists them,
/// and a view that has an error lists no task and carries the error in `view`. An inline view is checked as a saved one
/// is, and a bad one is `INVALID_PARAMS` with the reason. `ready`, `kind` and `checkout` narrow what the view gives,
/// `limit` and `cursor` page it, and the board-wide lists come with the first page.
fn task_list(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskListParams = read_params("task.list", params)?;
    let defaults = session.defaults();
    let root = board_root(shared, &params.board)?;
    let service = corpus_of(shared, &params.board, &root)?;
    if let Some(kind) = &params.kind {
        let declared = service.read(|corpus| corpus.declared_kinds());
        if !declared.is_empty() && !declared.contains(kind) {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                format!(
                    "unknown kind `{kind}`; the board's sources declare: {}",
                    declared.join(", ")
                ),
            )
            .with_data(serde_json::json!({ "unknown_kind": kind, "declared": declared })));
        }
    }
    let through: Option<Through> = match &params.view {
        None => None,
        Some(ViewRef::Inline { view }) => {
            let tasks = service.read(|corpus| corpus.rows().len());
            let compiled = shared
                .views
                .compile(view, tasks)
                .map_err(|failure| RpcError::new(code::INVALID_PARAMS, failure.to_string()))?;
            let result = evaluated(shared, &params.board, &service, &compiled)
                .map_err(|failure| RpcError::new(code::INVALID_PARAMS, failure.to_string()))?;
            Some((view_report(&view.name, &result), result.members.clone()))
        }
        Some(ViewRef::Named { name }) => {
            let BoardViews {
                loaded, supplying, ..
            } = loaded_views(shared, &params.board, &root, &service, defaults)?;
            let found = find_view(&loaded, name, &supplying).map_err(|lookup| {
                let kind = match lookup {
                    Lookup::Missing { .. } => code::NOT_FOUND,
                    Lookup::Ambiguous { .. } => code::INVALID_PARAMS,
                };
                RpcError::new(kind, lookup.message())
            })?;
            // The report names the view found, so a bare name and the full one are answered alike.
            let name = &found.view.name;
            Some(match viewed(shared, &params.board, &service, found) {
                Ok(result) => (view_report(name, &result), result.members.clone()),
                Err(reason) => (ViewReport::failed(name, &reason), Vec::new()),
            })
        }
    };
    let through = match &params.filter {
        None => through,
        Some(text) => Some(narrowed(shared, &params.board, &service, text, through)?),
    };
    // The tasks come in the order of the view's members, which a rule (`bottlenecks`) may give an order of its own.
    let only: Option<BTreeSet<String>> = through
        .as_ref()
        .map(|(_, members)| members.iter().cloned().collect());
    let only = if defaults {
        Some(defaults_only(&service, only))
    } else {
        only
    };
    let mut result = service.list(
        &ListFilter {
            ready: params.ready,
            kind: params.kind.as_deref(),
            checkout: params.checkout.as_deref(),
            only: only.as_ref(),
            order: through.as_ref().map(|(_, members)| members.as_slice()),
        },
        &Page {
            limit: params.limit.map(|limit| limit as usize),
            cursor: params.cursor.as_deref(),
        },
    );
    result.view = through.map(|(report, _)| report);
    // The run whose workspace a divergent copy's checkout is: only the workspace owner knows.
    for entry in &mut result.divergence {
        for copy in &mut entry.copies {
            copy.run = shared.file_runs.run_of_workspace(Path::new(&copy.checkout));
        }
    }
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// Whether a defaults connection may see the tasks of `source`: the scratch source, which lives in Collide's own
/// store, and a source of a built-in pack. The packs of the person and of the repo are not loaded in defaults mode, so
/// their tasks are not shown. `packs` is the pack of each source, as the board's corpus read its line.
fn defaults_allows(packs: &BTreeMap<String, String>, source: &str) -> bool {
    source == scratch::SOURCE
        || packs
            .get(source)
            .is_some_and(|pack| BuiltinPacks::names().contains(&pack.as_str()))
}

/// The keys a defaults connection may list: `only` (everything when there is none) cut to the sources it may see.
fn defaults_only(
    service: &crate::corpus_service::BoardCorpus,
    only: Option<BTreeSet<String>>,
) -> BTreeSet<String> {
    let packs = service.packs();
    let shown: BTreeSet<String> = service.read(|corpus| {
        corpus
            .rows()
            .iter()
            .filter(|row| {
                let source = row
                    .task
                    .key
                    .split_once(':')
                    .map_or("", |(source, _)| source);
                defaults_allows(&packs, source)
            })
            .map(|row| row.task.key.clone())
            .collect()
    });
    match only {
        Some(only) => only.intersection(&shown).cloned().collect(),
        None => shown,
    }
}

/// A view's report and members, as `task.list` holds them before it pages.
type Through = (ViewReport, Vec<String>);

/// The members of `through` (the whole corpus when there is none) that the `filter` of `task.list` matches, in the
/// order they had. The filter is a view's `where` and is checked, compiled and budgeted as one is, so a bad one is
/// `INVALID_PARAMS` with the reason, whatever the view is. It is applied to the members, not joined to the view's own
/// `where`: a rule (`ready`, `bottlenecks`) has none, and `include` and `closure` add members a `where` never sees.
/// The report is the view's, with the filter's own counts added and `members` and `steps` cut to what is left. With no
/// view the report is the filter's, named `filter`.
fn narrowed(
    shared: &Shared,
    board: &str,
    service: &crate::corpus_service::BoardCorpus,
    text: &str,
    through: Option<Through>,
) -> Result<Through, RpcError> {
    let refused = |failure: collide_core::view_eval::ViewFailure| {
        RpcError::new(code::INVALID_PARAMS, format!("filter: {failure}"))
    };
    let view = collide_core::view::View {
        name: "filter".to_string(),
        where_: Some(text.to_string()),
        include: Vec::new(),
        exclude: Vec::new(),
        closure: None,
        workflow: None,
        profile: None,
        layout: None,
        queue: false,
        filter: None,
        over: None,
        description: None,
    };
    let tasks = service.read(|corpus| corpus.rows().len());
    let compiled = shared.views.compile(&view, tasks).map_err(refused)?;
    let result = evaluated(shared, board, service, &compiled).map_err(refused)?;
    let Some((mut report, members)) = through else {
        return Ok((view_report(&view.name, &result), result.members.clone()));
    };
    let keep: BTreeSet<&String> = result.members.iter().collect();
    let members: Vec<String> = members
        .into_iter()
        .filter(|key| keep.contains(key))
        .collect();
    report.members = u32::try_from(members.len()).unwrap_or(u32::MAX);
    let counts = &result.counts;
    for (reason, tasks) in &counts.errors {
        *report.errors.entry(reason.clone()).or_default() += tasks;
    }
    report.over_task_budget += counts.over_task_budget;
    report.pass_budget_exhausted |= counts.pass_budget_exhausted;
    report.not_reached += u32::try_from(counts.not_reached).unwrap_or(u32::MAX);
    let kept: BTreeSet<&String> = members.iter().collect();
    for step in &mut report.steps {
        step.retain(|key| kept.contains(key));
    }
    report.steps.retain(|step| !step.is_empty());
    Ok((report, members))
}

/// `task.views` (ts-0119-tj): the board's views with their counts, for the Tasks page's view menu: the person's, the
/// repo's and the packs' ([`crate::views`]). One view's error is on that view and hides no other. A line that does not
/// load is `CONFLICT` with its problems.
fn task_views(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskViewsParams = read_params("task.views", params)?;
    let root = board_root(shared, &params.board)?;
    let service = corpus_of(shared, &params.board, &root)?;
    let found = loaded_views(shared, &params.board, &root, &service, session.defaults())?;
    let views = found
        .loaded
        .iter()
        .map(|loaded| view_entry(shared, &params.board, &service, loaded))
        .collect();
    let result = TaskViewsResult {
        views,
        shared: found.shared,
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// The board's views in the order of precedence, compiled, and the packs that supply a source of its line.
struct BoardViews {
    loaded: Vec<Loaded>,
    supplying: Vec<String>,
    /// The line has a Collide folder, so a view can be saved in it.
    shared: bool,
}

/// The board's views, `ready` first, then the person's, the repo's and the packs' ([`crate::views`]).
fn loaded_views(
    shared: &Shared,
    board: &str,
    root: &str,
    service: &crate::corpus_service::BoardCorpus,
    defaults: bool,
) -> Result<BoardViews, RpcError> {
    let lines = shared.config.lines();
    // A defaults connection reads the built-in packs alone: no personal view, no repo view, no repo or user pack.
    let line = if defaults {
        lines.for_defaults(&tools_path(shared))
    } else {
        lines.for_sources(
            BoardRef {
                id: board,
                root: Path::new(root),
            },
            &tools_path(shared),
        )
    }
    .map_err(line_error)?;
    let mut candidates = builtin_candidates();
    if let (Some(home), false) = (lines.home(), defaults) {
        candidates.extend(
            personal_candidates(home, board)
                .map_err(|message| RpcError::new(code::CONFLICT, message))?,
        );
    }
    candidates.extend(repo_candidates(&line));
    candidates.extend(pack_candidates(&line));
    let tasks = service.read(|corpus| corpus.rows().len());
    Ok(BoardViews {
        loaded: shared.views.assemble(candidates, tasks),
        shared: line.line.collide_dir.is_some(),
        supplying: plan(&line.line)
            .sources
            .into_iter()
            .map(|planned| planned.pack)
            .collect(),
    })
}

fn evaluated(
    shared: &Shared,
    board: &str,
    service: &crate::corpus_service::BoardCorpus,
    compiled: &collide_core::view_eval::CompiledView,
) -> Result<std::sync::Arc<collide_core::view_eval::ViewResult>, collide_core::view_eval::ViewFailure>
{
    let stamp = service.read(|corpus| corpus.stamp());
    shared.views.evaluate(board, compiled, stamp, || {
        // The copy has the counts of `unblocks` when the corpus has them, so each view of a version shares one pass.
        service.read(|corpus| {
            corpus.unblocks();
            corpus.clone()
        })
    })
}

/// The members of a loaded view, or the reason it has none.
fn viewed(
    shared: &Shared,
    board: &str,
    service: &crate::corpus_service::BoardCorpus,
    loaded: &Loaded,
) -> Result<std::sync::Arc<collide_core::view_eval::ViewResult>, String> {
    if let Some(error) = &loaded.error {
        return Err(error.clone());
    }
    let compiled = loaded.compiled().expect("a view with no error is compiled");
    evaluated(shared, board, service, compiled).map_err(|failure| failure.to_string())
}

/// One view of `task.views`: its counts come from the last evaluation, which is made again when the corpus changed.
/// `error_count` is the board's invalid items, which no view can match, and the tasks whose `where` raised an error or
/// ran out of steps. `problem_count` is the problems in the parts of the view's members, which are no error.
fn view_entry(
    shared: &Shared,
    board: &str,
    service: &crate::corpus_service::BoardCorpus,
    loaded: &Loaded,
) -> ViewEntry {
    let mut entry = ViewEntry {
        view: loaded.view.clone(),
        source: loaded.source.clone(),
        task_count: 0,
        error_count: 0,
        problem_count: 0,
        error: None,
    };
    match viewed(shared, board, service, loaded) {
        Ok(result) => {
            let counts = &result.counts;
            let errors =
                counts.invalid_items as u64 + counts.error_count() + counts.over_task_budget;
            entry.task_count = u32::try_from(result.members.len()).unwrap_or(u32::MAX);
            entry.error_count = u32::try_from(errors).unwrap_or(u32::MAX);
            entry.problem_count = u32::try_from(counts.part_problems).unwrap_or(u32::MAX);
        }
        Err(reason) => entry.error = Some(reason),
    }
    entry
}

/// `task.save_view` (ts-0119-tj, ts-0217-dy): Save as View. The view is checked as a load checks it. Its name is the
/// words typed ([`check_view_name`]) and its file name is made from them. The repo's file goes below the line's Collide
/// folder, in the working tree, and the personal one in the board's folder of the user's settings. A view of the same
/// name is refused unless `overwrite`. Nothing is committed. A run's agent may not save one.
fn task_save_view(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    refuse_run_agent(session, "save a view")?;
    let params: TaskSaveViewParams = read_params("task.save_view", params)?;
    let root = board_root(shared, &params.board)?;
    let service = corpus_of(shared, &params.board, &root)?;
    // The name first, so its refusal says what to change before any other check speaks.
    check_view_name(&params.view.name)
        .map_err(|message| RpcError::new(code::INVALID_PARAMS, message))?;
    let tasks = service.read(|corpus| corpus.rows().len());
    shared
        .views
        .compile(&params.view, tasks)
        .map_err(|failure| RpcError::new(code::INVALID_PARAMS, failure.to_string()))?;
    let lines = shared.config.lines();
    let (base, folder, mode) = match params.target {
        ViewTarget::Personal => {
            let home = lines.home().ok_or_else(|| {
                RpcError::new(code::INTERNAL_ERROR, "the daemon knows no home directory")
            })?;
            let folder = personal_dir(home, &params.board)
                .map_err(|message| RpcError::new(code::CONFLICT, message))?;
            let base = folder
                .parent()
                .expect("a views folder has a parent")
                .to_path_buf();
            (base, folder, 0o600)
        }
        ViewTarget::Repo => {
            // Not queued (0.5, Root busy): a save is the person's own act, so a busy root says so and they retry.
            let busy = root_busy(&shared.git_env, Path::new(&root)).map_err(|error| {
                RpcError::new(
                    code::INTERNAL_ERROR,
                    format!("git could not say whether {root} is busy, so the view was not saved: {error}"),
                )
            })?;
            if let Some(what) = busy {
                return Err(RpcError::new(
                    code::CONFLICT,
                    format!(
                        "{what} is in progress in {root}, so the view was not saved there: save it as a personal \
                         view, or try again when it is done"
                    ),
                ));
            }
            let line = lines
                .for_sources(
                    BoardRef {
                        id: &params.board,
                        root: Path::new(&root),
                    },
                    &tools_path(shared),
                )
                .map_err(line_error)?;
            let dir = line.line.collide_dir.ok_or_else(|| {
                RpcError::new(
                    code::CONFLICT,
                    "the board's line has no Collide folder to keep a view in",
                )
            })?;
            let folder = repo_dir(Path::new(&root), &dir)
                .map_err(|message| RpcError::new(code::CONFLICT, message))?;
            (PathBuf::from(&root), folder, 0o644)
        }
    };
    let path = save_view(&params.view, &base, &folder, params.overwrite, mode).map_err(
        |error| match error {
            SaveError::Invalid(message) => RpcError::new(code::INVALID_PARAMS, message),
            SaveError::Exists(message) | SaveError::Blocked(message) => {
                RpcError::new(code::CONFLICT, message)
            }
            SaveError::Failed(message) => RpcError::new(code::INTERNAL_ERROR, message),
        },
    )?;
    let result = TaskSaveViewResult {
        path: path.display().to_string(),
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// The error a snapshot call answers with: a refusal of what was sent, a snapshot that is not there, a file in the
/// way, or a read or write that failed. The words are the host's own, so a client can show them.
fn snapshot_failed(error: SnapshotError) -> RpcError {
    match error {
        SnapshotError::Invalid(message) => RpcError::new(code::INVALID_PARAMS, message),
        SnapshotError::NotFound(message) => RpcError::new(code::NOT_FOUND, message),
        SnapshotError::Exists(message) | SnapshotError::Blocked(message) => {
            RpcError::new(code::CONFLICT, message)
        }
        SnapshotError::Failed(message) => RpcError::new(code::INTERNAL_ERROR, message),
    }
}

/// The person's home, where their snapshots are kept, or why there is none.
fn snapshot_home(shared: &Shared) -> Result<PathBuf, RpcError> {
    shared
        .config
        .lines()
        .home()
        .map(Path::to_path_buf)
        .ok_or_else(|| RpcError::new(code::INTERNAL_ERROR, "the daemon knows no home directory"))
}

/// `task.save_snapshot` (ts-0204-ea): Save snapshot on a lens's chip. The lens is kept as the person's own file in
/// the board's folder of their settings, beside their views and never in a repo. The name and the lens are checked
/// first ([`check_snapshot_name`], [`check_lens`]), and the daemon stamps the time. A snapshot of the same name is
/// refused unless `overwrite`. A run's agent may not save one.
fn task_save_snapshot(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    refuse_run_agent(session, "save a snapshot")?;
    let params: TaskSaveSnapshotParams = read_params("task.save_snapshot", params)?;
    board_root(shared, &params.board)?;
    let home = snapshot_home(shared)?;
    let saved_at_ms = shared.clocks.read(Clock::Wall).nanos / 1_000_000;
    let path = save_snapshot(
        &home,
        &params.board,
        &params.name,
        &params.lens,
        saved_at_ms,
        params.overwrite,
    )
    .map_err(snapshot_failed)?;
    let result = TaskSaveSnapshotResult {
        path: path.display().to_string(),
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `task.snapshots`: the person's snapshots of a board, newest first.
fn task_snapshots(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskSnapshotsParams = read_params("task.snapshots", params)?;
    board_root(shared, &params.board)?;
    let (snapshots, problems) =
        list_snapshots(&snapshot_home(shared)?, &params.board).map_err(snapshot_failed)?;
    let result = TaskSnapshotsResult {
        snapshots,
        problems,
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `task.snapshot`: one snapshot, as it was saved.
fn task_snapshot(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskSnapshotParams = read_params("task.snapshot", params)?;
    board_root(shared, &params.board)?;
    let (name, saved_at_ms, lens) =
        read_snapshot(&snapshot_home(shared)?, &params.board, &params.name)
            .map_err(snapshot_failed)?;
    let result = TaskSnapshotResult {
        name,
        saved_at_ms,
        lens,
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `task.delete_snapshot`: deletes the person's snapshot. A run's agent may not.
fn task_delete_snapshot(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    refuse_run_agent(session, "delete a snapshot")?;
    let params: TaskDeleteSnapshotParams = read_params("task.delete_snapshot", params)?;
    board_root(shared, &params.board)?;
    delete_snapshot(&snapshot_home(shared)?, &params.board, &params.name)
        .map_err(snapshot_failed)?;
    Ok(serde_json::json!({}))
}

/// The board's corpus, started if it has not been.
fn corpus_of(
    shared: &Shared,
    board: &str,
    root: &str,
) -> Result<Arc<crate::corpus_service::BoardCorpus>, RpcError> {
    shared
        .corpora
        .get()
        .and_then(|corpora| corpora.ensure(board, Path::new(root)))
        .ok_or_else(|| RpcError::new(code::UNAVAILABLE, "the daemon is shutting down"))
}

/// The sources one request has started. Starting a source loads the board's line (the commit its ref names, the
/// user's files and trust), which costs far more than the provider's own answer, so a request that reads many tasks
/// starts each source once (ts-0230-yq). A failure is kept too, and given again.
struct StartedSources<'a> {
    shared: &'a Shared,
    board: &'a str,
    root: &'a str,
    started: BTreeMap<String, Result<Source, SourceError>>,
}

impl<'a> StartedSources<'a> {
    fn new(shared: &'a Shared, board: &'a str, root: &'a str) -> StartedSources<'a> {
        StartedSources {
            shared,
            board,
            root,
            started: BTreeMap::new(),
        }
    }

    fn get(&mut self, name: &str) -> &Result<Source, SourceError> {
        self.started
            .entry(name.to_string())
            .or_insert_with(|| source_of(self.shared, self.board, self.root, name))
    }
}

/// The part of `task.get` that finds the task: the corpus's entry for `id` (with its copies and collisions), the task
/// as its source gives it, whole, in place of the corpus's, and the task's former keys. See [`task_get`] for what each
/// answer means.
fn read_task(
    shared: &Shared,
    session: &Session,
    sources: &mut StartedSources,
    id: &str,
    checkout: Option<&str>,
) -> Result<(TaskGetResult, Vec<String>), RpcError> {
    let (board, root) = (sources.board, sources.root);
    let (prefix, bare) = scratch::split_id(id);
    if session.defaults()
        && let Some(source) = prefix
    {
        let packs = corpus_of(shared, board, root)?.packs();
        if !defaults_allows(&packs, source) {
            return Err(RpcError::new(
                code::NOT_FOUND,
                format!(
                    "this window started with defaults, so the source `{source}` is not read: only the scratch \
                     source and the built-in packs are"
                ),
            ));
        }
    }
    let known = match prefix {
        Some(_) => corpus_of(shared, board, root)?.read(|corpus| {
            let found = corpus.get(id);
            let former = found
                .task
                .as_ref()
                .map(|task| corpus.former_keys(&task.key))
                .unwrap_or_default();
            (found, former)
        }),
        None => (empty_get(), Vec::new()),
    };
    let (mut result, former) = known;
    if result.task.is_some() {
        // What the corpus shows has no body: the source gives the whole task.
        let shown = result.task.clone().expect("checked");
        let (name, short) = shown
            .key
            .split_once(':')
            .unwrap_or((scratch::SOURCE, &shown.key));
        let checkout = checkout
            .map(str::to_string)
            .or_else(|| shown.checkout.clone());
        match sources.get(name) {
            Ok(source) => {
                let got = source
                    .get(&GetParams {
                        id: short.to_string(),
                        checkout,
                    })
                    .map_err(source_failed)?;
                if let Some(task) = got.task {
                    result.task = Some(task);
                }
            }
            Err(SourceError::NoSource(_)) => {}
            Err(error) => return Err(source_failed(error.clone())),
        }
    } else if result.ambiguous.is_empty() {
        let source = prefix.unwrap_or(scratch::SOURCE);
        result.task = match sources.get(source) {
            Ok(source) => {
                source
                    .get(&GetParams {
                        id: bare.to_string(),
                        checkout: checkout.map(str::to_string),
                    })
                    .map_err(source_failed)?
                    .task
            }
            Err(SourceError::NoSource(_)) => None,
            Err(error) => return Err(source_failed(error.clone())),
        };
    }
    Ok((result, former))
}

/// `task.get` (ts-0075-hj, ts-0113-ck, ts-0116-wh): the task with its whole prompt or body, or no task when the board's
/// source has none with that id. An id with no source in front of it is a scratch task. A source the board's line does
/// not have answers no task. A source that cannot answer (an untrusted line, a provider that is gone) is an error that
/// says so. An id the corpus knows (a key, an old key, a short id) also brings the task's copies, the collision of a
/// key held at two paths, the keys a short id fits, its runs newest first (those of its old keys too) and its latest
/// finished run.
fn task_get(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskGetParams = read_params("task.get", params)?;
    let root = board_root(shared, &params.board)?;
    let mut sources = StartedSources::new(shared, &params.board, &root);
    let (mut result, former) = read_task(
        shared,
        session,
        &mut sources,
        &params.id,
        params.checkout.as_deref(),
    )?;
    let defaults = session.defaults();
    if let Some(task) = &mut result.task {
        // Core's count, as `task.list` gives it: whatever the source sent is replaced.
        let counts = corpus_of(shared, &params.board, &root)?.read(|corpus| corpus.unblocks());
        task.unblocks = counts.get(&task.key).copied();
    }
    if let Some(task) = &result.task {
        let mut keys = vec![task.key.clone()];
        keys.extend(former);
        result.questions = shared.file_runs.task_questions(&params.board, &keys);
        let rows = runs_of(shared, &params.board, &keys)?;
        result.latest_run = rows.iter().find_map(latest_of);
        result.runs = rows.into_iter().map(|row| row.run).collect();
        result.ops = ops_of(shared, &params.board, &root, task);
        result.global = is_global_task(shared, &params.board, &root, task);
        let key = task.key.clone();
        result.views = views_holding(shared, &params.board, &root, &key, defaults)?;
    }
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `task.bodies` (ts-0230-yq): the whole body of each task `ids` names, as `task.get` gives it, in the order asked.
/// Each id is read as `task.get` reads it, but the sources are started once for all of them, so the board's line is
/// loaded once and not once for each id. The runs, ops and views of `task.get` are not read: a caller that wants a
/// body wants no more.
fn task_bodies(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskBodiesParams = read_params("task.bodies", params)?;
    if params.ids.len() > TASK_BODIES_MAX {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            format!(
                "task.bodies takes at most {TASK_BODIES_MAX} ids; it was given {}",
                params.ids.len()
            ),
        ));
    }
    let root = board_root(shared, &params.board)?;
    let mut sources = StartedSources::new(shared, &params.board, &root);
    let mut bodies = Vec::with_capacity(params.ids.len());
    for id in params.ids {
        let (found, _) = read_task(shared, session, &mut sources, &id, None)?;
        bodies.push(TaskBody {
            body: found.task.and_then(|task| task.body),
            id,
        });
    }
    Ok(serde_json::to_value(TaskBodiesResult { bodies }).expect("a result is JSON"))
}

/// The names of the board's views that hold the task `key`, in the order `task.views` lists them. Each view is
/// evaluated as `task.list` evaluates it, so it has the same budgets and the same cache; a view that failed to load or
/// to run holds nothing. A line that does not load has no views to name, and does not fail the task's own answer.
fn views_holding(
    shared: &Shared,
    board: &str,
    root: &str,
    key: &str,
    defaults: bool,
) -> Result<Vec<String>, RpcError> {
    let service = corpus_of(shared, board, root)?;
    let Ok(BoardViews { loaded, .. }) = loaded_views(shared, board, root, &service, defaults)
    else {
        return Ok(Vec::new());
    };
    Ok(loaded
        .iter()
        .filter(|one| {
            viewed(shared, board, &service, one)
                .is_ok_and(|result| result.members.iter().any(|member| member == key))
        })
        .map(|one| one.view.name.clone())
        .collect())
}

/// The ops the task's source declares for its kind, or none when the source cannot say (a source that is gone is the
/// write's own error to give).
fn ops_of(
    shared: &Shared,
    board: &str,
    root: &str,
    task: &collide_core::provider::Task,
) -> Vec<collide_core::item::OpDecl> {
    let name = task
        .key
        .split_once(':')
        .map_or(scratch::SOURCE, |(name, _)| name);
    match source_of(shared, board, root, name).and_then(|source| source.declared()) {
        Ok(init) => crate::task_args::declared_ops(&init, task.kind.as_deref()),
        Err(_) => Vec::new(),
    }
}

/// Whether the task's source declared `scope: global` (ts-0175-gz): the CLI refuses `--checkout` and `--commit` for it.
fn is_global_task(
    shared: &Shared,
    board: &str,
    root: &str,
    task: &collide_core::provider::Task,
) -> bool {
    task.key
        .split_once(':')
        .and_then(|(name, _)| source_of(shared, board, root, name).ok())
        .is_some_and(|source| source.is_global())
}

fn empty_get() -> TaskGetResult {
    TaskGetResult {
        task: None,
        ambiguous: Vec::new(),
        copies: Vec::new(),
        collisions: Vec::new(),
        runs: Vec::new(),
        latest_run: None,
        links: Vec::new(),
        ops: Vec::new(),
        link_types: Vec::new(),
        views: Vec::new(),
        questions: Vec::new(),
        global: false,
    }
}

/// The runs of a task under any of `keys`, newest first.
fn runs_of(
    shared: &Shared,
    board: &str,
    keys: &[String],
) -> Result<Vec<crate::run_store::RunRow>, RpcError> {
    let mut rows = Vec::new();
    for key in keys {
        rows.extend(
            shared
                .store
                .runs(&RunFilter {
                    board: Some(board),
                    task: Some(key),
                    scope: RunScope::All,
                    before: None,
                    limit: RUN_PAGE_MAX,
                })
                .map_err(store_failed)?,
        );
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.opened_seq));
    rows.dedup_by(|a, b| a.run == b.run);
    Ok(rows)
}

/// A run that reached a final state, as the task's `latest_run` (0.5, `latestRun`): its outcome, with no state.
fn latest_of(row: &crate::run_store::RunRow) -> Option<collide_core::change::LatestRun> {
    use collide_core::state::RunState;
    let outcome = match &row.state {
        RunState::Ended { outcome } => outcome.as_str().to_string(),
        RunState::Failed {} => "failed".to_string(),
        RunState::Stopped {} => "stopped".to_string(),
        RunState::Running {} | RunState::Paused { .. } | RunState::Integrating {} => return None,
    };
    Some(collide_core::change::LatestRun {
        id: row.run.clone(),
        workflow: row.workflow.clone(),
        outcome,
        state: Default::default(),
    })
}

/// The source a write or a preview names, and the call it makes: `source` or the id's own prefix (which must agree),
/// and the id without it.
fn named_source(source: Option<&str>, apply: &mut ApplyParams) -> Result<String, RpcError> {
    let (from_id, bare_id) = match apply.id.as_deref().map(scratch::split_id) {
        Some((source, bare)) => (source, Some(bare.to_string())),
        None => (None, None),
    };
    let named = match (source, from_id) {
        (Some(named), Some(in_id)) if named != in_id => {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                format!("`source` is `{named}`, and the id names the source `{in_id}`"),
            ));
        }
        (Some(source), _) | (None, Some(source)) => source,
        (None, None) => {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                "name the source: an op that makes a task has no id to name it, so give `source`",
            ));
        }
    };
    let named = named.to_string();
    apply.id = bare_id;
    Ok(named)
}

/// `task.apply` on any source (ts-0075-hj, ts-0113-ck): the source's own `ok`, `conflict` or `refused` is the answer. A
/// source the line does not have, an untrusted line or a source that is gone is an error. With no `checkout` a
/// ref-scoped source writes the line's root, which the provider was told at `initialize`. `commit` is refused here:
/// a scratch task is never committed, and the CLI commits a write it made through the daemon, by its own `--commit`.
fn task_apply(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskApplyParams = read_params("task.apply", params)?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let root = board_root(shared, &params.board)?;
    let mut apply = params.apply;
    // Who asked is the connection's, never the request's (0.10): whatever a client sent is dropped.
    apply.actor = None;
    let name = named_source(params.source.as_deref(), &mut apply)?;
    if params.commit {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            if name == scratch::SOURCE {
                "a scratch task is never committed: it lives in Collide's store, not in the repository".to_string()
            } else {
                "the daemon does not commit a write: `collide task <key> <op> --commit` commits the files it reported"
                    .to_string()
            },
        ));
    }
    let source = source_of(shared, &params.board, &root, &name).map_err(source_failed)?;
    let answer = judged_write(shared, session, &params.board, &root, &source, apply)?;
    Ok(serde_json::to_value(answer).expect("a result is JSON"))
}

/// The write `apply` asks of `source`, as the connection may make it: applied, queued while its checkout is busy, or
/// kept as a confirmation for a person ([`judge_write`]). Every method that writes an item goes through here.
fn judged_write(
    shared: &Shared,
    session: &Session,
    board: &str,
    root: &str,
    source: &Source,
    mut apply: ApplyParams,
) -> Result<TaskApplyResult, RpcError> {
    shape_run_agent_create(shared, session, source, &mut apply)?;
    let (mut result, mut queued, mut confirmation) = (None, None, None);
    match judge_write(shared, session, board, root, source, &apply) {
        Verdict::Allow => match write(shared, session.actor(), board, root, source, &apply)? {
            Written::Applied(done) => {
                record_follow_up_question_write(shared, session, board, source, &apply, &done);
                result = Some(*done);
            }
            Written::Queued(waiting) => queued = Some(waiting),
        },
        Verdict::Refuse(error) => return Err(error),
        Verdict::Confirm(asked) => {
            let write = QueuedWrite {
                commit: None,
                board: board.to_string(),
                source: source.name().to_string(),
                apply: apply.clone(),
                checkout: write_guard::canonical(Path::new(
                    apply.checkout.as_deref().unwrap_or(root),
                )),
                actor: Caller::App.actor(),
            };
            confirmation = Some(
                shared
                    .guard
                    .confirm(&write, &asked)
                    .map_err(|message| RpcError::new(code::INTERNAL_ERROR, message))?,
            );
        }
    }
    Ok(TaskApplyResult {
        result,
        queued,
        confirmation,
        commit: None,
    })
}

/// Records a follow-up question in `run_questions` when a run's agent creates a `question` item, and updates/exports
/// it when a person resolves that `question` item (0.8; ts-0392-wd).
fn record_follow_up_question_write(
    shared: &Shared,
    session: &Session,
    board: &str,
    source: &Source,
    apply: &ApplyParams,
    done: &ApplyResult,
) {
    let ApplyResult::Ok { task: created, .. } = done else {
        return;
    };
    if apply.op == "create"
        && apply.args.get("kind").and_then(serde_json::Value::as_str) == Some("question")
        && let Caller::RunAgent { run } = session.caller()
    {
        let Ok(Some(run_row)) = shared.store.run(run) else {
            return;
        };
        let Some(task_key) = run_row.tasks.first().map(|t| t.key.clone()) else {
            return;
        };
        let body = apply
            .args
            .get("question")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(&created.title);
        let tokens: Vec<String> = apply
            .args
            .get("options")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let now_ms = shared.clocks.read(Clock::Wall).nanos / 1_000_000;
        let q = RunQuestion {
            id: format!("follow-up:{}:{}", source.name(), created.id),
            kind: RunQuestionKind::FollowUp,
            task: task_key.clone(),
            run: run.clone(),
            phase: None,
            round: None,
            asked_ms: now_ms,
            text: format!("{}\n\n{body}", created.title),
            tokens,
            answer: None,
            answered_by: None,
            answered_ms: None,
        };
        if let Ok(seq) = shared.store.record_question_asked(&q, Some(board)) {
            let Ok(root) = board_root(shared, board) else {
                return;
            };
            let Some((task_source, _)) = task_key.split_once(':') else {
                return;
            };
            if task_source == crate::scratch::SOURCE {
                return;
            }
            let board_ref = BoardRef {
                id: board,
                root: Path::new(&root),
            };
            let configured = shared
                .config
                .questions_keep_for(board_ref, task_source, &tools_path(shared))
                .map(|entry| entry.value)
                .unwrap_or(QuestionsDefault::Notes);
            let caps = source_of(shared, board, &root, task_source)
                .and_then(|s| s.declared())
                .map(|d| questions_caps(&d))
                .unwrap_or_default();
            // For `items`, the agent already created the linked `qu-` item; mark it kept so run end does not create
            // a duplicate. For `notes`, wait until answered or run end. For `none`, run end deletes it.
            if effective_questions_keep(task_source, configured, caps).0 == QuestionsKeep::Items {
                let _ = shared.store.mark_question_kept(seq, now_ms);
            }
        }
    } else if apply.op == "resolve"
        && let Some(item_id) = &apply.id
    {
        let q_id = format!("follow-up:{}:{item_id}", source.name());
        let Ok(Some(seq)) = shared.store.open_question_seq(&q_id) else {
            return;
        };
        let answer = apply
            .args
            .get("choice")
            .or_else(|| apply.args.get("text"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if answer.is_empty() {
            return;
        }
        let answered_by = match session.actor().kind {
            ActorKind::Person => "person",
            ActorKind::Workflow => "workflow",
            ActorKind::Agent => "agent",
        };
        let now_ms = shared.clocks.read(Clock::Wall).nanos / 1_000_000;
        if shared
            .store
            .record_question_answered_seq(seq, answer, answered_by, now_ms)
            .is_ok()
        {
            shared.file_runs.export_question_seq(&shared.phases, seq);
        }
    }
}

/// The create rule for a run's agent (ts-0139-wq; 0.10, Follow-ups): a `create` on the planning source by the agent of
/// a run is made private, from the main checkout, in the epic of the run's task, with `raised-by` to that task and the
/// run id in `run` ([`shape_create`]). The run's task is the first task the run's launch recorded, when it is an item
/// of the planning source. A run that has none, or whose task is not found, gets only the run id. Nothing else is
/// shaped: a person's create goes where it asks. An item that does not say what it is about is refused
/// ([`missing_text`]).
fn shape_run_agent_create(
    shared: &Shared,
    session: &Session,
    source: &Source,
    apply: &mut ApplyParams,
) -> Result<(), RpcError> {
    let Caller::RunAgent { run } = session.caller() else {
        return Ok(());
    };
    if apply.op != "create" || source.name() != PLANNING_SOURCE {
        return Ok(());
    }
    let declared = declared_create(source);
    let declares = |name: &str| {
        declared
            .as_ref()
            .and_then(|op| op.args.as_ref()?.get("properties")?.get(name))
            .is_some()
    };
    if let Some(message) = missing_text(apply, declares) {
        return Err(RpcError::new(code::INVALID_PARAMS, message));
    }
    let task = run_task_of(shared, source, run);
    shape_create(apply, run, task.as_ref());
    Ok(())
}

/// What `source` declares of its `create`, or `None` when it has none or cannot be asked.
fn declared_create(source: &Source) -> Option<collide_core::item::OpDecl> {
    let init = source.declared().ok()?;
    crate::task_args::declared_ops(&init, None)
        .into_iter()
        .find(|op| op.name == "create")
}

/// The planning-source task the run `run` works on, with its epic, or `None`.
fn run_task_of(shared: &Shared, source: &Source, run: &str) -> Option<RunTask> {
    let row = shared.store.run(run).ok().flatten()?;
    let key = &row.tasks.first()?.key;
    let (name, id) = key.split_once(':')?;
    if name != PLANNING_SOURCE {
        return None;
    }
    let found = source
        .get(&GetParams {
            id: id.to_string(),
            checkout: None,
        })
        .ok()?
        .task?;
    Some(RunTask {
        id: found.id.clone(),
        epic: found.epic().map(str::to_string),
    })
}

/// `task.create` (ts-0136-rr): the planning source's `create`, with the title, kind and epic the request names. It is a
/// write like `task.apply`'s: queued while the checkout is busy, and refused or answered by the provider in its own
/// words.
fn task_create(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskCreateParams = read_params("task.create", params)?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let root = board_root(shared, &params.board)?;
    let mut args = BTreeMap::from([("title".to_string(), serde_json::json!(params.title))]);
    for (name, value) in [
        ("kind", params.kind.map(serde_json::Value::from)),
        ("epic", params.epic.map(serde_json::Value::from)),
        ("seed", params.seed.map(serde_json::Value::from)),
        ("root", params.root.map(serde_json::Value::from)),
    ] {
        if let Some(value) = value {
            args.insert(name.to_string(), value);
        }
    }
    let source = source_of(shared, &params.board, &root, PLANNING_SOURCE).map_err(source_failed)?;
    let declared = declared_create(&source);
    crate::task_args::admit_create_args(declared.as_ref(), &mut args, params.args).map_err(
        |refused| {
            RpcError::new(code::INVALID_PARAMS, refused.message)
                .with_data(serde_json::json!({ "bad_argument": refused.name }))
        },
    )?;
    let apply = ApplyParams {
        actor: None,
        op: "create".to_string(),
        id: None,
        args,
        version: None,
        checkout: params.checkout,
    };
    let answer = judged_write(shared, session, &params.board, &root, &source, apply)?;
    Ok(serde_json::to_value(answer).expect("a result is JSON"))
}

/// `task.reid` (ts-0136-rr): the planning source's `reid` of the item `id` names (a key, or an id of the planning
/// source), with no version: the provider reads every file it rewrites under its lock. The renamed item is the
/// answer's `task`; `rewritten` names the other items it changed. Nothing is committed.
fn task_reid(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskReidParams = read_params("task.reid", params)?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let root = board_root(shared, &params.board)?;
    let (named, bare) = scratch::split_id(&params.id);
    let name = named.unwrap_or(PLANNING_SOURCE);
    let from = format!("{name}:{bare}");
    let args = params
        .seed
        .map(|seed| BTreeMap::from([("seed".to_string(), serde_json::json!(seed))]))
        .unwrap_or_default();
    let apply = ApplyParams {
        actor: None,
        op: "reid".to_string(),
        id: Some(bare.to_string()),
        args,
        version: None,
        checkout: params.checkout,
    };
    let source = source_of(shared, &params.board, &root, name).map_err(source_failed)?;
    let answer = judged_write(shared, session, &params.board, &root, &source, apply)?;
    let rewritten = match &answer.result {
        Some(ApplyResult::Ok { task, items, .. }) => items
            .iter()
            .map(|effect| effect.key.clone())
            .filter(|key| *key != task.key)
            .collect(),
        _ => Vec::new(),
    };
    Ok(serde_json::to_value(TaskReidResult {
        from,
        result: answer.result,
        queued: answer.queued,
        rewritten,
    })
    .expect("a result is JSON"))
}

/// `task.sections` (ts-0136-rr): the sections in use over the features of the proposals the board's corpus holds that
/// are not dropped (not rejected or superseded), and the near-duplicate groups among them ([`section_uses`]). A
/// proposal is the corpus's shown copy of its key, so a proposal that exists in several checkouts counts once.
fn task_sections(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskSectionsParams = read_params("task.sections", params)?;
    let root = board_root(shared, &params.board)?;
    let service = corpus_of(shared, &params.board, &root)?;
    let sections = service.read(|corpus| {
        let rows = corpus.rows();
        let proposals: Vec<ProposalFeatures<'_>> = rows
            .iter()
            .filter(|row| {
                let source = row
                    .task
                    .key
                    .split_once(':')
                    .map_or("", |(source, _)| source);
                corpus.kind_of(source, row.task) == "proposal"
                    && row.task.state.category != Category::Dropped
            })
            .map(|row| ProposalFeatures {
                proposal: &row.task.id,
                features: &row.task.features,
            })
            .collect();
        section_uses(&proposals)
    });
    Ok(serde_json::to_value(sections).expect("a result is JSON"))
}

/// `task.changes` (ts-0188-kb): for each run of the task, the files from where its first phase began to where its last
/// one ended (to the working tree while a phase is active), then the commits on the board's line that name the task,
/// outside every run's span. A task of the scratch source has no commits to find: its ids are short numbers.
fn task_changes(
    shared: &Shared,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskChangesParams = read_params("task.changes", params)?;
    let root = board_root(shared, &params.board)?;
    let root = Path::new(&root);
    let rows = task_runs(shared, &params.board, root, &params.task)?;
    let git = Git::with_env(shared.git_env.clone());
    let mut runs = Vec::new();
    let mut in_runs = HashSet::new();
    for row in &rows {
        let heads = shared.store.phase_heads(&row.run).map_err(store_failed)?;
        let tree = shared.file_runs.worktree_of(&row.run);
        let input = task_changes::RunInput {
            run: &row.run,
            state: &row.state,
            heads: &heads,
            workspace: tree
                .as_ref()
                .map(|(path, git_dir)| task_changes::WorktreeRef { path, git_dir }),
            place: ChangesPlace::Worktree,
        };
        if let Some(found) = task_changes::run_span(&input, root) {
            in_runs.extend(commits_of_span(shared, &git, &found, &row.run));
        }
        runs.push(task_changes::changes_of_run(&git, root, &input));
    }
    let (commits, commits_words) =
        task_commits(shared, &git, root, &params.task, &in_runs, runs.len())?;
    let result = TaskChangesResult {
        runs,
        commits,
        commits_words,
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// The commits a run's span holds. A span git cannot read is logged and holds none: the list of commits is then a
/// little longer, which is the better mistake.
fn commits_of_span(
    shared: &Shared,
    git: &Git,
    found: &task_changes::RunSpan,
    run: &str,
) -> HashSet<String> {
    let (base, head) = match &found.span {
        task_changes::Span::Between { base, head } => (base, head.as_str()),
        task_changes::Span::WorkingTree { base } => (base, "HEAD"),
        task_changes::Span::Commit { .. } => return HashSet::new(),
    };
    task_changes::commits_in(&found.git(git), &found.cwd, base, head).unwrap_or_else(|error| {
        shared
            .log
            .line(&format!("run {run}: its commits were not listed: {error}"));
        HashSet::new()
    })
}

/// The commits that name `task` on the board's line, outside `in_runs`, and the words that say where they are.
fn task_commits(
    shared: &Shared,
    git: &Git,
    root: &Path,
    task: &str,
    in_runs: &HashSet<String>,
    runs: usize,
) -> Result<(Vec<CommitChanges>, ChangeWords), RpcError> {
    let (source, id) = task.split_once(':').unwrap_or((scratch::SOURCE, task));
    let line = boards::checkout_of(root, &shared.git_env)
        .map(|checkout| checkout.line_branch().to_string())
        .ok();
    let (Some(line), true) = (line, source != scratch::SOURCE) else {
        let line = "none";
        return Ok((Vec::new(), task_changes::commit_words(line, id, &[], runs)));
    };
    let found = task_changes::naming(git, root, &line, id).map_err(diff_failed)?;
    let found: Vec<_> = found
        .into_iter()
        .filter(|commit| !in_runs.contains(&commit.id))
        .collect();
    let mut commits = Vec::new();
    for commit in &found {
        let span = task_changes::Span::Commit {
            id: commit.id.clone(),
        };
        let files = task_changes::list(git, root, &span).map_err(diff_failed)?;
        commits.push(CommitChanges {
            id: commit.id.clone(),
            subject: commit.subject.clone(),
            date_ms: commit.date_ms,
            files: files.files,
            collapsed: files.collapsed,
            more: files.more,
        });
    }
    let words = task_changes::commit_words(&line, id, &found, runs);
    Ok((commits, words))
}

fn diff_failed(error: DiffError) -> RpcError {
    match error {
        DiffError::NoChange(_) | DiffError::BranchGone(_) => {
            RpcError::new(code::NOT_FOUND, error.to_string())
        }
        DiffError::Git(message) => RpcError::new(code::INTERNAL_ERROR, message),
    }
}

/// The runs of `task` under its key and the keys it had before, newest first.
fn task_runs(
    shared: &Shared,
    board: &str,
    root: &Path,
    task: &str,
) -> Result<Vec<RunRow>, RpcError> {
    let mut keys = vec![task.to_string()];
    if task.contains(':')
        && let Ok(corpus) = corpus_of(shared, board, &root.to_string_lossy())
    {
        keys.extend(corpus.read(|corpus| corpus.former_keys(task)));
    }
    runs_of(shared, board, &keys)
}

/// `task.diff` (ts-0188-kb): one file of a run's changes, or of a commit's, as git's patch or as the whole file after
/// the changes with each line numbered and marked. The patch is cut at the cap `run.diff`'s is.
fn task_diff(shared: &Shared, params: &serde_json::Value) -> Result<serde_json::Value, RpcError> {
    let params: TaskDiffParams = read_params("task.diff", params)?;
    let root = board_root(shared, &params.board)?;
    let root = Path::new(&root);
    let base_git = Git::with_env(shared.git_env.clone());
    let (span, cwd, git) = match (&params.run, &params.commit) {
        (Some(run), None) => {
            let rows = task_runs(shared, &params.board, root, &params.task)?;
            let row = rows.iter().find(|row| &row.run == run).ok_or_else(|| {
                RpcError::new(
                    code::NOT_FOUND,
                    format!("{} has no run {run:?}", params.task),
                )
            })?;
            let heads = shared.store.phase_heads(run).map_err(store_failed)?;
            let tree = shared.file_runs.worktree_of(run);
            let input = task_changes::RunInput {
                run,
                state: &row.state,
                heads: &heads,
                workspace: tree
                    .as_ref()
                    .map(|(path, git_dir)| task_changes::WorktreeRef { path, git_dir }),
                place: ChangesPlace::Worktree,
            };
            let found = task_changes::run_span(&input, root)
                .ok_or_else(|| RpcError::new(code::NOT_FOUND, task_changes::NO_CHANGES_RECORDED))?;
            let git = found.git(&base_git);
            (found.span, found.cwd, git)
        }
        (None, Some(commit)) => {
            if commit.is_empty() || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(RpcError::new(
                    code::INVALID_PARAMS,
                    format!("{commit:?} is not a commit id"),
                ));
            }
            (
                task_changes::Span::Commit { id: commit.clone() },
                root.to_path_buf(),
                base_git,
            )
        }
        _ => {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                "task.diff takes a run or a commit, one of the two",
            ));
        }
    };
    let result = if params.whole {
        let (whole, note) =
            task_changes::whole(&git, &cwd, &span, &params.path).map_err(diff_failed)?;
        TaskDiffResult {
            path: params.path,
            patch: None,
            whole: Some(whole),
            note,
        }
    } else {
        let patch = task_changes::patch(&git, &cwd, &span, &params.path).map_err(diff_failed)?;
        let note = patch.truncated.then(|| {
            format!(
                "the patch is {} bytes and is cut at {}",
                patch.bytes,
                crate::run_diff::MAX_PATCH_BYTES
            )
        });
        TaskDiffResult {
            path: params.path,
            patch: Some(patch),
            whole: None,
            note,
        }
    };
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// The source whose tasks a run's agent may not write: a GitHub issue is the owner's and other people's, outside any
/// checkout, so only a person writes it (ts-0175-gz). One place to widen the rule to another source or narrow it.
const PERSON_ONLY_SOURCES: &[&str] = &["github"];

/// The refusal of a write by an agent, a run's or the Desk, to a source in `PERSON_ONLY_SOURCES`, whatever the op, and
/// whether or not it names a task (a create names none); `None` for every other caller and source. The app and the CLI
/// write directly. The fake API of a test sees no request at all. The owner chose it (2026-12-07): an agent does not
/// write to GitHub, where a write is public and under the owner's account, until Stage 9 decides otherwise.
fn agent_on_issue(caller: &Caller, source: &Source, apply: &ApplyParams) -> Option<RpcError> {
    let agent = caller.agent()?;
    if !PERSON_ONLY_SOURCES.contains(&source.name()) {
        return None;
    }
    let what = match apply.id.as_deref() {
        Some(id) => format!("{}:{id}", source.name()),
        None => format!("to {}", source.name()),
    };
    Some(
        RpcError::new(
            code::NOT_PERMITTED,
            format!("{agent} may not write {what}: only a person does that, in the app or the CLI"),
        )
        .with_data(
            serde_json::json!({"run": caller.actor().run, "op": apply.op, "item": apply.id}),
        ),
    )
}

/// Whether the write is one only a person makes (0.10, Planning sources), and what the connection may do about it.
/// The item's kind and status are the corpus's; an item it does not know yet is asked of the source, so a write is not
/// let through for the corpus being late. The kind is judged by its name (`proposal`, `question`). A write that names
/// no item (a create), a scratch task and every other kind are allowed to anyone.
fn judge_write(
    shared: &Shared,
    session: &Session,
    board: &str,
    root: &str,
    source: &Source,
    apply: &ApplyParams,
) -> Verdict {
    if let Some(refusal) = agent_on_issue(session.caller(), source, apply) {
        return Verdict::Refuse(refusal);
    }
    // Enforce person-only planning operations (`accept`, `accepted`, and `resolve`) against `Caller::RunAgent` only
    // (preserving `Caller::Desk`'s Queue-confirmation flow; ts-0433-fz, ts-0434-fh).
    if source.name() != scratch::SOURCE && matches!(session.caller(), Caller::RunAgent { .. }) {
        let plan_op = if apply.op == "resolve" {
            Some("resolve")
        } else if apply.op == "accept"
            || (apply.op == "setStatus"
                && apply
                    .args
                    .get("status")
                    .or_else(|| apply.args.get("to"))
                    .and_then(|v| v.as_str())
                    == Some("accepted"))
        {
            Some("accept")
        } else {
            None
        };
        if let Some(op) = plan_op
            && let Err(reason) = crate::plan_session::check_plan_op_allowed(op, true)
        {
            return Verdict::Refuse(RpcError::new(code::NOT_PERMITTED, reason));
        }
    }
    let Some(id) = apply.id.as_deref() else {
        return Verdict::Allow;
    };
    if source.name() == scratch::SOURCE {
        return Verdict::Allow;
    }
    // `move` is Share's op, and Keep's for one item; `fold` is Fold into's (0.10, Task flow). The app and the CLI may
    // make either, and an agent may not, on any source, since any provider may declare them. Neither is a
    // `PersonOnlyOp`: a person at a terminal is not asked to confirm.
    let verb = match apply.op.as_str() {
        "move" => Some("keep"),
        "fold" => Some("fold"),
        _ => None,
    };
    if let (Some(agent), Some(verb)) = (session.caller().agent(), verb) {
        return Verdict::Refuse(
            RpcError::new(
                code::NOT_PERMITTED,
                format!(
                    "{agent} may not {verb} {id}: only a person does that, in the app or the CLI"
                ),
            )
            .with_data(serde_json::json!({"run": session.actor().run, "op": apply.op, "item": id})),
        );
    }
    // The app may do all of it, and most ops are never person-only: neither asks the corpus or the provider anything.
    let to_status = apply.args.get("status").and_then(serde_json::Value::as_str);
    let could_be =
        auth::person_only_request(&apply.op, "proposal", "", Some("deferred"), to_status);
    if matches!(session.caller(), Caller::App) || could_be.is_none() {
        return Verdict::Allow;
    }
    let key = format!("{}:{id}", source.name());
    let known = corpus_of(shared, board, root)
        .ok()
        .and_then(|corpus| {
            corpus.read(|corpus| {
                let task = corpus.get(&key).task?;
                Some((corpus.kind_of(source.name(), &task), task.state.status))
            })
        })
        .or_else(|| {
            let got = source
                .get(&GetParams {
                    id: id.to_string(),
                    checkout: apply.checkout.clone(),
                })
                .ok()?;
            let task = got.task?;
            Some((task.kind.unwrap_or_default(), task.state.status))
        });
    let Some((kind, status)) = known else {
        return Verdict::Allow;
    };
    match auth::person_only_request(&apply.op, &kind, &key, Some(&status), to_status) {
        Some(request) => session.judge(&request),
        None => Verdict::Allow,
    }
}

/// What [`write`] did with a write.
enum Written {
    Applied(Box<ApplyResult>),
    /// Stored, because the checkout is busy. The Queue item says why.
    Queued(WriteQueued),
}

/// The one function every source's write goes through (ts-0113-ck, ts-0114-hr). A scratch write is applied. A write
/// into a checkout holds the checkout's line lock, first applies the writes queued before it, and is queued itself
/// when the checkout is busy (a rebase, merge, cherry-pick, revert or bisect in progress, or a live phase): the
/// answer is `queued`, and the write is applied, in order, once the checkout is free. A checkout that is not a folder
/// is left to the provider to refuse in its own words.
fn write(
    shared: &Shared,
    actor: Actor,
    board: &str,
    root: &str,
    source: &Source,
    apply: &ApplyParams,
) -> Result<Written, RpcError> {
    if !source.writes_checkout() {
        let result =
            apply_and_record(shared, board, actor, source, apply).map_err(source_failed)?;
        return Ok(Written::Applied(Box::new(result)));
    }
    let checkout = write_guard::canonical(Path::new(apply.checkout.as_deref().unwrap_or(root)));
    if !checkout.is_dir() {
        let result =
            apply_and_record(shared, board, actor, source, apply).map_err(source_failed)?;
        return Ok(Written::Applied(Box::new(result)));
    }
    shared.guard.hold(&checkout, || {
        drain_checkout(shared, &checkout);
        match shared.guard.blocked(&checkout) {
            Err(message) => Err(RpcError::new(code::INTERNAL_ERROR, message)),
            Ok(Some(reason)) => {
                let write = QueuedWrite {
                    commit: None,
                    board: board.to_string(),
                    source: source.name().to_string(),
                    apply: apply.clone(),
                    checkout: checkout.clone(),
                    actor,
                };
                shared
                    .guard
                    .enqueue(&write, &reason)
                    .map(Written::Queued)
                    .map_err(|message| RpcError::new(code::INTERNAL_ERROR, message))
            }
            Ok(None) => {
                let _watch_guard = shared.desk_mutation_gate.enter(&checkout);
                let result = apply_and_record(shared, board, actor, source, apply)
                    .map_err(source_failed)?;
                if shared.guard.live().has_at_root(&checkout) {
                    commit_root_write(shared, &checkout, &result, &apply.op);
                }
                Ok(Written::Applied(Box::new(result)))
            }
        }
    })
}

/// `apply` with the actor the provider is told of (0.10, Planning sources): the connection's, and today's date in the
/// daemon's zone. A workflow is not a person, so it is told as an agent.
fn told_who_asked(shared: &Shared, actor: &Actor, apply: &ApplyParams) -> ApplyParams {
    let wall = shared.clocks.read(Clock::Wall).nanos;
    let offset = shared
        .utc_offset_secs
        .unwrap_or_else(|| local_utc_offset(wall));
    let mut told = apply.clone();
    told.actor = Some(ApplyActor {
        kind: match actor.kind {
            ActorKind::Person => ApplyActorKind::Person,
            ActorKind::Workflow | ActorKind::Agent => ApplyActorKind::Agent,
        },
        at: civil_date(wall, offset),
        run: actor.run.clone(),
    });
    told
}

/// The source's `apply`, then one `task.changed` event for each item the write changed, with `actor`. The board's
/// corpus is told of the write under its gate, so the watcher's notice of the same write is dropped and the write is
/// one event ([`crate::corpus_service`]).
fn apply_and_record(
    shared: &Shared,
    board: &str,
    actor: Actor,
    source: &Source,
    apply: &ApplyParams,
) -> Result<ApplyResult, SourceError> {
    let explicit_checkout = source.checkout_of(apply);
    let board_main_root = board_root(shared, board).ok().map(PathBuf::from);
    let main_root = match (explicit_checkout, board_main_root) {
        (None, Some(root)) => Some(root),
        (Some(path), Some(root))
            if write_guard::canonical(Path::new(path)) == write_guard::canonical(&root) =>
        {
            Some(root)
        }
        _ => None,
    };
    let _watch_guard = main_root
        .as_deref()
        .map(|root| shared.desk_mutation_gate.enter(root));
    let corpus = shared.corpora.get().and_then(|corpora| corpora.get(board));
    let _gate = corpus.as_ref().map(|corpus| corpus.gate());
    let result = source.apply(&told_who_asked(shared, &actor, apply))?;
    if let ApplyResult::Ok {
        task, items, files, ..
    } = &result
    {
        if explicit_checkout.is_none() && actor.kind == ActorKind::Person {
            remember_unrecorded(shared, board, files);
        }
        if !files.is_empty() {
            match main_root.as_deref() {
                Some(root) => shared.note_own_write(root, files),
                None if explicit_checkout.is_none() => shared.log.line(&format!(
                    "board {board}: could not note own write for Desk watch: board root unavailable"
                )),
                None => {}
            }
        }
        for effect in items {
            let event = changed_event(
                source.name(),
                effect,
                source.write_cause(),
                task.checkout.clone(),
            );
            if let Err(error) = shared.phases.append_event(actor.clone(), event) {
                shared.log.line(&format!(
                    "the change of {} was written but its event was not: {error}",
                    effect.key
                ));
            }
        }
        if let Some(corpus) = &corpus {
            corpus.note_write(source.name(), task, items, files, source.checkout_of(apply));
        }
    }
    Ok(result)
}

/// `task.preview` (ts-0113-ck): what `task.apply` would do with the same params, with nothing written and no event. A
/// source that does not declare `preview` is refused, naming it. The provider is told the connection's actor, as for
/// `apply`, never the one the request carries.
fn task_preview(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: TaskPreviewParams = read_params("task.preview", params)?;
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    let root = board_root(shared, &params.board)?;
    let mut apply = params.apply;
    let name = named_source(params.source.as_deref(), &mut apply)?;
    let source = source_of(shared, &params.board, &root, &name).map_err(source_failed)?;
    let result = source
        .preview(&told_who_asked(shared, &session.actor(), &apply))
        .map_err(source_failed)?;
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

/// `run.stop` (`collide stop`, 0.5): stops the run's processes in the order of [`crate::stop::ORDER`] and answers with
/// the run's state, how many processes the first scan signalled, and the survivors. A survivor's `command` carries how
/// it came to be listed (`found`, `recorded` or `suspect`). A run's agent may stop its own run and no other.
fn run_stop(
    shared: &Shared,
    session: &Session,
    params: &serde_json::Value,
) -> Result<serde_json::Value, RpcError> {
    let params: RunStopParams = serde_json::from_value(params.clone()).map_err(|e| {
        RpcError::new(
            code::INVALID_PARAMS,
            format!("the params of run.stop are not readable: {e}"),
        )
    })?;
    if let Caller::RunAgent { run } = session.caller()
        && *run != params.run
    {
        return Err(RpcError::new(
            code::NOT_PERMITTED,
            format!("run {run} may not stop run {}", params.run),
        ));
    }
    if shared.stopping() {
        return Err(RpcError::new(
            code::UNAVAILABLE,
            "the daemon is shutting down",
        ));
    }
    // A run whose phase has not started has nothing to signal but a gate, which this stops.
    let grace = params
        .grace_secs
        .map(|secs| Duration::from_secs(u64::from(secs)));
    let unstarted = shared
        .file_runs
        .stop_unstarted(&shared.phases, &params.run, grace);
    let (report, stopped) = match unstarted {
        Some(report) => (report, true),
        None => {
            let report =
                shared
                    .phases
                    .stop_run(&params.run, grace)
                    .map_err(|error| match error {
                        StopRunError::Unknown(_) => {
                            RpcError::new(code::NOT_FOUND, error.to_string())
                        }
                        StopRunError::Name(_) | StopRunError::Refused(_) => {
                            RpcError::new(code::INVALID_PARAMS, error.to_string())
                        }
                    })?;
            (report, false)
        }
    };

    let state = if stopped {
        collide_core::state::RunState::Stopped {}
    } else {
        shared.phases.run_state(&params.run).ok_or_else(|| {
            RpcError::new(
                code::NOT_FOUND,
                format!("the daemon has no run {:?}", params.run),
            )
        })?
    };
    let result = RunStopResult {
        state,
        signalled: u32::try_from(report.signalled.len()).unwrap_or(u32::MAX),
        survivors: report
            .survivors
            .iter()
            .map(|s| Survivor {
                pid: s.pid,
                command: format!("{} ({})", s.command, s.kind.word()),
            })
            .collect(),
    };
    for problem in &report.problems {
        shared
            .log
            .line(&format!("stop of run {}: {problem}", params.run));
    }
    Ok(serde_json::to_value(result).expect("a result is JSON"))
}

// ---- running ----------------------------------------------------------------------------------------------------

/// Runs the daemon until `SIGTERM` or `SIGINT`: the start sequence in the module doc, then the serve loop. `SIGHUP` is
/// left alone: a daemon that is in its launcher's session by mistake should end with it, and the start test says so.
pub fn run(options: DaemonOptions) -> Result<(), SocketError> {
    process::on_stop_request(&SIGNALED);
    Daemon::start(options)?.wait();
    Ok(())
}

/// Finds every shim of an earlier daemon under `runs_dir`: each `<run>/<phase>` directory with a `spec.json` (what a
/// shim is started from) is one. For each, `exit.json` is read first (a record, or a file that is not one), then the
/// shim's own `shim.json` identity: the shim is alive when a process with that pid started at that time and is not a
/// zombie. A shim that left no `shim.json` is alive when its socket accepts a connection. Anything else is gone with
/// no record: `lost`. A directory that is not a phase of this daemon (a name [`PhaseKey`] refuses, or no `spec.json`)
/// is left alone. It runs before the socket is bound.
pub fn adopt_shims(runs_dir: &Path) -> Result<Vec<AdoptedShim>, SocketError> {
    let io_error = |context: String| move |source| SocketError::Io { context, source };
    let runs = match std::fs::read_dir(runs_dir) {
        Ok(runs) => runs,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_error(format!("reading {}", runs_dir.display()))(e)),
    };
    let mut found = Vec::new();
    for run in runs {
        let run = run.map_err(io_error(format!("reading {}", runs_dir.display())))?;
        let run_dir = run.path();
        if !run_dir.is_dir() {
            continue;
        }
        let Some(run_name) = run.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let phases = std::fs::read_dir(&run_dir)
            .map_err(io_error(format!("reading {}", run_dir.display())))?;
        for phase in phases {
            let phase = phase.map_err(io_error(format!("reading {}", run_dir.display())))?;
            let dir = phase.path();
            let Some(phase_name) = phase.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let Ok(key) = PhaseKey::new(&run_name, &phase_name) else {
                continue;
            };
            if !dir.join(shim_files::SPEC).is_file() {
                continue;
            }
            found.push(classify_shim(key, dir));
        }
    }
    found.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(found)
}

/// Whether `spec.json` was written less than `age` ago.
fn spec_is_younger_than(dir: &Path, age: Duration) -> bool {
    std::fs::metadata(dir.join(shim_files::SPEC))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|elapsed| elapsed < age)
}

fn classify_shim(key: PhaseKey, dir: PathBuf) -> AdoptedShim {
    let identity = read_identity(&dir.join(shim_files::SHIM));
    let state = match read_exit_json(&dir) {
        ExitJson::Record(record) => AdoptedState::Exited(record),
        ExitJson::Damaged(reason) => AdoptedState::Damaged { reason },
        ExitJson::Missing => {
            let alive = match &identity {
                Some(id) => process_is_running(id.pid, Some(id.started_unix_us)),
                // No identity yet: a shim that is still starting has not written `shim.json` or bound its socket. It
                // is alive when its socket answers, or when its `spec.json` is too young for it to have done either.
                None => {
                    UnixStream::connect(dir.join(shim_files::SOCKET_DIR).join(shim_files::SOCKET))
                        .is_ok()
                        || spec_is_younger_than(&dir, BIND_WAIT)
                }
            };
            if alive {
                AdoptedState::Alive
            } else {
                AdoptedState::Lost
            }
        }
    };
    AdoptedShim {
        key,
        dir,
        identity,
        state,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_that_is_unset_empty_or_a_folder_passes_the_home_check() {
        assert!(check_home(None).is_ok());
        assert!(check_home(Some("")).is_ok());
        assert!(check_home(Some(std::env::temp_dir().to_str().unwrap())).is_ok());
    }

    #[test]
    fn a_home_that_names_no_folder_is_refused_with_its_path() {
        let message = check_home(Some("/no/such/collide-home")).unwrap_err();
        assert!(message.contains("/no/such/collide-home"), "{message}");
        assert!(message.contains("HOME"), "{message}");
    }

    #[test]
    fn a_socket_path_error_names_the_path_and_the_limit() {
        let message = SocketError::PathTooLong {
            path: PathBuf::from("/very/long/path.sock"),
            len: 120,
        }
        .to_string();
        assert!(message.contains("/very/long/path.sock"), "{message}");
        assert!(
            message.contains(&MAX_SOCKET_PATH_BYTES.to_string()),
            "{message}"
        );
    }

    #[test]
    fn an_unsafe_directory_error_names_the_directory_both_modes_and_both_owners() {
        let message = SocketError::UnsafeDir {
            dir: PathBuf::from("/tmp/collide"),
            mode: 0o755,
            owner_uid: 0,
            daemon_uid: 501,
        }
        .to_string();
        for part in ["/tmp/collide", "0755", "0700", "uid 0", "501"] {
            assert!(message.contains(part), "{part} in {message}");
        }
    }

    #[test]
    fn the_token_file_is_private_to_the_user() {
        assert_eq!(TOKEN_FILE_MODE, 0o600);
        assert_eq!(SOCKET_DIR_MODE, 0o700);
    }

    #[test]
    fn the_open_file_limit_is_raised_to_the_wish_and_held_to_the_hard_limit() {
        assert_eq!(open_file_target(256, 10_240, 4096), Some(4096));
        assert_eq!(open_file_target(256, 1024, 4096), Some(1024));
    }

    /// A log whose lines a test reads back.
    #[derive(Clone, Default)]
    struct Lines(Arc<Mutex<Vec<u8>>>);

    impl Write for Lines {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// What `log_refusal` wrote for `refused`.
    fn logged_for(refused: SocketError) -> String {
        let lines = Lines::default();
        let log = DaemonLog {
            sink: Mutex::new(Box::new(lines.clone())),
            failures: AtomicU64::new(0),
            clocks: Arc::new(SystemClocks),
        };
        log_refusal(&log, &refused);
        let bytes = lines.0.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn a_peer_that_closed_before_it_was_read_writes_no_line() {
        assert_eq!(logged_for(SocketError::PeerClosed), "");
    }

    #[test]
    fn a_foreign_uid_still_writes_its_refused_line() {
        let text = logged_for(SocketError::ForeignUid {
            uid: 502,
            daemon_uid: 501,
        });
        assert!(text.contains("a connection was refused"), "{text}");
        assert!(text.contains("502"), "{text}");
    }

    #[test]
    fn a_pid_that_could_not_be_read_for_another_reason_still_writes_its_refused_line() {
        let text = logged_for(SocketError::Io {
            context: "could not read the pid of the connecting peer (LOCAL_PEERPID)".to_string(),
            source: io::Error::from(io::ErrorKind::PermissionDenied),
        });
        assert!(text.contains("a connection was refused"), "{text}");
    }

    #[test]
    fn the_open_file_limit_is_never_lowered() {
        assert_eq!(open_file_target(8192, 10_240, 4096), None);
        assert_eq!(open_file_target(4096, 4096, 4096), None);
        assert_eq!(open_file_target(1024, 1024, 4096), None);
    }

    #[test]
    fn every_path_is_below_the_one_root_given() {
        let paths = DaemonPaths::under(Path::new("/tmp/x"));
        for path in [
            &paths.socket_dir,
            &paths.socket,
            &paths.token_file,
            &paths.lock_file,
            &paths.runs_dir,
            &paths.store_dir,
            &paths.log_file,
        ] {
            assert!(path.starts_with("/tmp/x"), "{}", path.display());
        }
        assert!(paths.socket.starts_with(&paths.socket_dir));
        assert!(paths.token_file.starts_with(&paths.socket_dir));
    }

    /// Where a home keeps the daemon's files.
    const SUPPORT: &str = if cfg!(windows) {
        "AppData/Local/Collide"
    } else if cfg!(target_os = "linux") {
        ".local/share/collide"
    } else {
        "Library/Application Support/Collide"
    };

    #[test]
    fn the_root_variable_wins_over_home_and_neither_is_an_error() {
        let paths = DaemonPaths::from_env(Some("/tmp/x"), Some("/Users/someone")).unwrap();
        assert!(paths.socket.starts_with("/tmp/x"));
        let paths = DaemonPaths::from_env(None, Some("/Users/someone")).unwrap();
        assert!(
            paths
                .socket
                .starts_with(Path::new("/Users/someone").join(SUPPORT).join("run"))
        );
        assert!(DaemonPaths::from_env(None, None).is_err());
        assert!(DaemonPaths::from_env(Some(""), Some("")).is_err());
    }

    #[test]
    fn a_home_gives_the_run_files_in_application_support_and_the_data_where_it_was() {
        let paths = DaemonPaths::for_home(Path::new("/Users/someone"));
        let support = &Path::new("/Users/someone").join(SUPPORT);
        assert_eq!(paths.socket_dir, Path::new(support).join("run"));
        assert_eq!(paths.socket, Path::new(support).join("run/d.sock"));
        assert_eq!(paths.token_file, Path::new(support).join("run/token"));
        assert_eq!(paths.lock_file, Path::new(support).join("run/lock"));
        assert_eq!(paths.runs_dir, Path::new(support).join("runs"));
        assert_eq!(paths.store_dir, Path::new(support).join("store"));
        assert_eq!(paths.log_file, Path::new(support).join("daemon.log"));
    }

    #[test]
    fn a_home_makes_no_folder_of_its_own() {
        let paths = DaemonPaths::for_home(Path::new("/Users/someone"));
        for path in [
            &paths.socket_dir,
            &paths.socket,
            &paths.token_file,
            &paths.lock_file,
            &paths.runs_dir,
            &paths.store_dir,
            &paths.log_file,
        ] {
            assert!(
                !path.to_string_lossy().contains("/.collide"),
                "{}",
                path.display()
            );
        }
    }

    #[test]
    fn the_default_socket_fits_for_an_ordinary_home() {
        let paths = DaemonPaths::for_home(Path::new("/Users/someone-with-a-longer-name"));
        assert!(paths.socket.as_os_str().len() <= MAX_SOCKET_PATH_BYTES);
        assert!(crate::auth::check_socket_path(&paths.socket).is_ok());
    }

    #[test]
    fn a_home_too_long_for_the_socket_fails_with_the_path_and_the_limit() {
        let home = format!("/Users/{}", "a".repeat(80));
        let paths = DaemonPaths::for_home(Path::new(&home));
        let error = crate::auth::check_socket_path(&paths.socket).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains(&paths.socket.display().to_string()),
            "{message}"
        );
        assert!(
            message.contains(&MAX_SOCKET_PATH_BYTES.to_string()),
            "{message}"
        );
    }
}
