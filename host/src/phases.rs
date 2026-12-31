//! The daemon's side of the shim link (0.2, The owner is `collide-daemon`, with a per-child shim; Stage 3a;
//! `ts-0057-ck`): the phases it started or adopted, each with the shim that owns its child, the connection to that
//! shim, and the state the daemon holds for it. The messages are `core`'s ([`collide_core::shim`]), the framing and
//! the handshake are [`crate::shim_link`]'s, and the shim itself is [`crate::shim`].
//!
//! ## Threads, and what is locked
//!
//! `std` threads, no async runtime: a daemon has a handful of phases, and everything here waits on one socket or one
//! process at a time. For each phase there is one **watcher** thread, which owns the connection's reading, and for a
//! shim the daemon started one **reaper** thread blocked in `Child::wait`. A call from outside ([`Phases::write`])
//! sends on the phase's own connection and waits for the answer, so a shim that is stopped holds the callers of that
//! phase and nobody else. Three kinds of lock exist and none is held across a read or a write to a shim, except the
//! one connection's own writer lock:
//!
//! - the table of phases, held to look one up or add one;
//! - one lock for each phase's state, held to read or change it (and for the event that records the change);
//! - one lock for each connection's writer, held while one frame is written to that shim, and a second, short one for
//!   the requests waiting for an answer.
//!
//! ## A phase with an agent
//!
//! [`Phases::start_agent_phase`] gives a phase an [`crate::agent_feed::AgentFeed`]. The phase's watcher tails the
//! journal on every poll and feeds each stdout line to the session with its `wall_ns`; what the session writes goes
//! to the shim, and the journal has it before the child does. The phase settles when the shim reports the exit, which
//! the shim does only after it has drained the child's stdout, so the journal is whole and the order of the exit and
//! the end of stdout does not matter. The phase's last usage and its failure cause are stored in the phase's record.
//!
//! A feed made with [`crate::agent_feed::AgentFeed::start_on_launch`] (an ACP session's) is started by the daemon: the
//! bytes of its `start` are written once the shim is up and before any turn, and the caller sends no first turn, as the
//! session writes the first prompt itself. A feed rebuilt from the journal may owe writes the journal cut left undone;
//! the watcher sends them before it reads anything, so a close of stdin never goes before them.
//!
//! ## How the daemon finds the shims it left behind
//!
//! [`crate::daemon::adopt_shims`] scans `runs_dir` for `<run>/<phase>` directories that hold a `spec.json`, which is
//! what a shim is started from. For each it reads, in this order:
//!
//! 1. `exit.json`: a record means the shim's child ended ([`AdoptedState::Exited`]); a file that cannot be read as a
//!    record is [`AdoptedState::Damaged`];
//! 2. `shim.json`, the shim's own pid and start time: the shim is alive when a process with that pid started at that
//!    time and is not a zombie ([`AdoptedState::Alive`]); a shim that left no `shim.json` is alive when its socket
//!    accepts a connection;
//! 3. otherwise the shim is gone and left no record: [`AdoptedState::Lost`].
//!
//! [`Phases::adopt`] applies that, before the daemon binds its socket: the state held in the event log is replayed
//! first ([`Phases::new`]), so a phase the daemon had already settled is settled again by nothing, and a change is
//! recorded only when there is one. A live shim gets a watcher, which connects on its own thread, so a shim that is
//! stopped never delays the bind. A phase whose shim is gone with no record is `lost`, whatever the agent's stream
//! said (0.2), and its child, if it still runs, is stopped ([`Phases::stop_run`]'s order, below).
//!
//! ## States
//!
//! A phase goes `pending` when its directory is made, `running` when its shim has started, and ends by
//! [`collide_core::transition::phase_ending`]: `ended`, `failed` or `lost`. Until the stream parser exists (Stage 3b)
//! the fact "the agent's stream reached a `result`" is read as "the child exited with code 0", which is what a
//! `claude -p` that finished its work does. Each change is one `phase.transition` event in the store, written before
//! the shim is told the record is held ([`DaemonMessage::AckExit`]), so a daemon that dies between the two repeats
//! nothing: it reads the event, and the shim sends the record again to the next one.
//!
//! ## Permission requests, pauses and a restart
//!
//! A permission request in the stream becomes a Queue item ([`permission_item`]) and a `permission.requested` event;
//! [`Phases::answer_permission`] writes the answer through the shim, takes the item and records `permission.answered`.
//! A phase whose turn ended on a usage limit or on its budget is `paused` ([`Pause`]), and the end hook is not called:
//! the pause hook is, and the run decides what happens next ([`crate::file_run`]). [`Phases::resume_agent_phase`]
//! moves a paused phase's files into `attempt-<n>` and starts the same phase again. After a restart, a phase that
//! was running gets its session back from the journal ([`FeedRebuilder`]), so a request that was pending is pending
//! again and can be answered.
//!
//! ## Stopping
//!
//! [`Phases::stop_run`] stops a run: a phase with an agent is sent `interrupt` first, then stdin is closed
//! ([`PhaseOptions::interrupt_wait`], [`PhaseOptions::close_wait`]); a child that ended its turn needs no signal. Then it
//! marks each phase of the run that is not final, finds the tree (each phase's
//! child by `child.json`, and the processes carrying `COLLIDE_RUN=<run>`), and stops it in the order of
//! [`crate::stop::ORDER`]. A marked phase whose exit arrives is `stopped`, not `ended` or `failed`. The shim is never
//! part of the tree: it carries `COLLIDE_RUNTIME=1` from the moment the daemon starts it, so it outlives the stop,
//! reaps its child and writes `exit.json`.
//!
//! The child of a phase that turns `lost` goes through the same order, on a thread of its own, with the grace of
//! [`PhaseOptions::lost_grace`]: a lost phase's child used to get an immediate SIGKILL, which gave a child that traps
//! SIGTERM no chance to clean up and reached nothing below it. The roots are the child by `child.json`; the marker scan
//! is added only when no other phase of the run is live, because it would stop that phase too. A double-forked
//! orphan of a lost phase whose run has another live phase is therefore not found (it has no marker the scan may
//! use), which is the price of not stopping the live phase.
//!
//! ## An unresponsive shim
//!
//! A shim is reported unresponsive ([`Health::Unresponsive`]) when its process is stopped
//! ([`crate::sysproc::is_stopped`]) for [`PhaseOptions::unresponsive_after`], when it does not say `Hello` in that
//! time, or when a request has had no answer for [`PhaseOptions::reply_wait`]. It is reported responsive again when
//! none of those holds. The protocol has no ping, and none is needed: the process's own status says what silence
//! cannot. Unresponsive is not lost: the phase stays `running`.
//!
//! | tag | function | what it does |
//! |---|---|---|
//! | `daemon: adopt shims` | [`crate::daemon::adopt_shims`], [`Phases::adopt`] | scan, classify, reattach, settle, before the bind |

use crate::agent_feed::{AgentFeed, Pause};
use crate::auth::check_socket_path;
use crate::clock::{Clock, Clocks};
use crate::daemon::{AdoptedShim, AdoptedState};
use crate::disk::{DiskGuard, FloorSource, FreeSpace};
use crate::held_hosts::{HeldHost, HeldHosts, is_over};
use crate::metrics::Metrics;
use crate::metrics_store::WaitKind;
use crate::os::fs::{DirBuilderExt, OpenOptionsExt};
use crate::os::net::UnixStream;
use crate::os::process;
use crate::queue::Queue;
use crate::read_guard::{self, ReadGuard};
use crate::shim::{
    ChildIdentity, ChildStdio, DaemonStart, PROBLEM_PREFIX, ShimSpec, files as shim_files,
};
use crate::shim_link::{Next, ShimConnection, connect_shim, send};
use crate::stop::{
    Cleanup, Processes, RUNTIME_MARKER, Root, StopReport, StopRequest, read_detached, stop_tree,
};
use crate::store::{PhaseRecord, Store, StoreError};
use crate::sysproc;
use collide_core::adapter::{PhaseFailure, PhaseOutcome, StampedEvent};
use collide_core::agent::{AgentEvent, PermissionReply, PermissionRequest, RefusalCause};
use collide_core::change::{Actor, ActorKind};
use collide_core::events::{
    Event, EventBody, GuardLayer, GuardScope, GuardVerdict, PermissionAnswer, is_rule_name,
};
use collide_core::never_list::program_of_rule;
use collide_core::non_empty::NonEmpty;
use collide_core::owner::{AnswerKind, HostAsk, HostReply, QueueItem, QueueKind};
use collide_core::presence::{
    Presence, RULE_ATTACHMENT_ALLOW, RULE_NO_PERSON_PRESENT, RULE_READ_DENY, read_deny_message,
    refusal_message,
};
use collide_core::run_hosts::is_git_host;
use collide_core::shim::{DaemonMessage, ExitEnd, ExitRecord, ShimMessage};
use collide_core::state::{PhaseState, RunState};
use collide_core::transition::{PhaseEnding, TransitionError, phase_ending, phase_transition};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// How long a request to a shim may go unanswered before the shim is reported unresponsive, and before the caller is
/// told so. The plan sets none: a shim answers a write in microseconds, so this is long for a loaded machine and short
/// for a person who is waiting.
pub const REPLY_WAIT: Duration = Duration::from_secs(5);

/// How long the first request of a phase this daemon started may go unanswered. The shim starts the agent before it
/// answers, and on a loaded machine that alone has taken longer than [`REPLY_WAIT`] allows for.
pub const START_WAIT: Duration = Duration::from_secs(30);

/// How long an agent phase may report `system/api_retry` with no model answer before it is stopped. Longer than
/// [`START_WAIT`] (30 s, `ts-0340-sf`) so a slow start or a brief retry finishes on its own, and short enough to end a
/// run that hangs because the profile or hosts list lacks a host (S14 Q4: `claude` retried up to 10 times with delays
/// growing to 35 s, and `q4b.sh` gave it 40 s).
pub const RETRY_BEFORE_ANSWER_WAIT: Duration = Duration::from_secs(45);

/// How long a stopped shim, or one that says nothing, goes before it is reported unresponsive. The plan sets none.
pub const UNRESPONSIVE_AFTER: Duration = Duration::from_secs(5);

/// How long a shim that is not known to be running may have no socket before its phase is settled as gone. A shim
/// binds its socket within milliseconds of starting.
pub const BIND_WAIT: Duration = Duration::from_secs(5);

/// How long the child of a lost phase gets between SIGTERM and SIGKILL (the stop of [`crate::stop`]). The shim that
/// would pass an interrupt is gone, and nobody waits, so this is shorter than the 60 s a hook gets.
pub const LOST_GRACE: Duration = Duration::from_secs(10);

/// How long [`Phases::stop_run`] waits, after the processes are gone, for each phase to settle: the shim reports the
/// child's exit and the watcher records it.
pub const STOP_SETTLE_WAIT: Duration = Duration::from_secs(10);

/// The longest a run's or a phase's name may be, in bytes. Names make directory names, and the socket path has to fit
/// the limit of a macOS socket path.
pub const MAX_NAME_BYTES: usize = 64;

/// How long a stop waits, after it asked an agent to interrupt its turn, for the phase to end by itself before it closes
/// the agent's stdin (0.5, Stop: `interrupt`, then stdin, then the signals).
pub const INTERRUPT_WAIT: Duration = Duration::from_secs(5);

/// How long a stop waits, after it closed the agent's stdin, before it signals the tree.
pub const CLOSE_WAIT: Duration = Duration::from_secs(5);

/// The waits of a [`Phases`]. [`PhaseOptions::default`] is what a running daemon uses; a test passes short ones.
#[derive(Debug, Clone, Copy)]
pub struct PhaseOptions {
    /// How long a request waits for the shim's answer ([`REPLY_WAIT`]).
    pub reply_wait: Duration,
    /// How long a request waits for a shim that has answered nothing since this daemon started it ([`START_WAIT`]).
    pub start_wait: Duration,
    /// How long an agent phase may report retries before its first model answer ([`RETRY_BEFORE_ANSWER_WAIT`]).
    pub retry_before_answer_wait: Duration,
    /// How long a stopped or silent shim goes before it is reported unresponsive ([`UNRESPONSIVE_AFTER`]).
    pub unresponsive_after: Duration,
    /// How long a shim not known to be running may have no socket ([`BIND_WAIT`]).
    pub bind_wait: Duration,
    /// How often a watcher looks at its shim and at whether the daemon is stopping.
    pub poll: Duration,
    /// The grace of the stop of a lost phase's child ([`LOST_GRACE`]).
    pub lost_grace: Duration,
    /// How long a stop waits for an agent to end after the interrupt ([`INTERRUPT_WAIT`]).
    pub interrupt_wait: Duration,
    /// How long a stop waits for an agent to end after its stdin was closed ([`CLOSE_WAIT`]).
    pub close_wait: Duration,
}

/// Marker file written in a phase directory once a headless phase has been taken over in a terminal.
pub const TAKE_OVER_MARKER: &str = "take_over.json";

/// Notice reported when a take-over terminal opens (0.11; ts-0410-tx).
pub const TAKE_OVER_NOTICE: &str =
    "This terminal runs outside Collide's whole-process profile.";

impl Default for PhaseOptions {
    fn default() -> Self {
        PhaseOptions {
            reply_wait: REPLY_WAIT,
            start_wait: START_WAIT,
            retry_before_answer_wait: RETRY_BEFORE_ANSWER_WAIT,
            unresponsive_after: UNRESPONSIVE_AFTER,
            bind_wait: BIND_WAIT,
            poll: Duration::from_millis(50),
            lost_grace: LOST_GRACE,
            interrupt_wait: INTERRUPT_WAIT,
            close_wait: CLOSE_WAIT,
        }
    }
}

/// One phase of one run, which names its directory under `runs_dir`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PhaseKey {
    pub run: String,
    pub phase: String,
}

impl PhaseKey {
    /// A key whose names are safe as directory names: letters, digits, `.`, `_` and `-`, not starting with a dot, at
    /// most [`MAX_NAME_BYTES`] bytes.
    pub fn new(run: &str, phase: &str) -> Result<PhaseKey, PhaseError> {
        check_name("run", run)?;
        check_name("phase", phase)?;
        Ok(PhaseKey {
            run: run.to_string(),
            phase: phase.to_string(),
        })
    }
}

impl fmt::Display for PhaseKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.run, self.phase)
    }
}

fn check_name(what: &'static str, name: &str) -> Result<(), PhaseError> {
    let reason = if name.is_empty() {
        Some("it is empty")
    } else if name.len() > MAX_NAME_BYTES {
        Some("it is too long")
    } else if name.starts_with('.') {
        Some("it starts with a dot")
    } else if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        Some("it has a character other than letters, digits, `.`, `_` and `-`")
    } else {
        None
    };
    match reason {
        None => Ok(()),
        Some(reason) => Err(PhaseError::BadName {
            what,
            name: name.to_string(),
            reason,
        }),
    }
}

/// What starts a phase's child: the command, its complete environment, its directory and how it is connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: std::collections::BTreeMap<String, String>,
    pub cwd: PathBuf,
    pub stdio: ChildStdio,
}

/// A phase that reached a final state in this daemon, as the end hook is told.
#[derive(Debug, Clone, PartialEq)]
pub struct PhaseEnd {
    pub key: PhaseKey,
    /// `ended`, `failed` or `lost`.
    pub state: PhaseState,
    /// The shim's record. `None` for a phase that is `lost` or that never started.
    pub exit: Option<ExitRecord>,
}

/// Called when a phase reaches a final state, with no lock held, so it may start the next phase. It runs on the
/// thread that noticed: a watcher, or the thread that adopts shims at start.
pub type PhaseEndHook = Box<dyn Fn(&Phases, &PhaseEnd) + Send + Sync>;

/// A phase that settled into a pause: a usage limit, or a budget that ran out (0.3). Its shim is gone and its session
/// can be resumed by [`Phases::resume_agent_phase`].
#[derive(Debug, Clone, PartialEq)]
pub struct PhasePause {
    pub key: PhaseKey,
    pub pause: Pause,
}

/// Told of each event as it is stored ([`PhasesConfig::on_event`]). It runs under the lock that numbers the events,
/// so it is told in `seq` order: it must be quick, and must not append an event.
pub type EventSink = Arc<dyn Fn(&Event) + Send + Sync>;

/// Told of each new event of a phase's agent stream ([`PhasesConfig::on_output`]).
pub type OutputSink = Arc<dyn Fn(&PhaseKey, u64, &StampedEvent) + Send + Sync>;

/// `feed`, telling `sink` of its events as the phase `key`'s.
fn told(mut feed: AgentFeed, key: &PhaseKey, sink: Option<&OutputSink>) -> Mutex<AgentFeed> {
    if let Some(sink) = sink {
        let (sink, key) = (sink.clone(), key.clone());
        feed.tell(Box::new(move |index, event| sink(&key, index, event)));
    }
    Mutex::new(feed)
}

/// Called when a phase pauses, with no lock held, on the thread that noticed.
pub type PhasePauseHook = Box<dyn Fn(&Phases, &PhasePause) + Send + Sync>;

/// Makes the feed of an agent phase the daemon did not start, from the phase's key and directory: the session is
/// rebuilt from its journal. `None` for a phase that is not an agent phase, or whose journal cannot be replayed.
pub type FeedRebuilder = Box<dyn Fn(&PhaseKey, &Path) -> Option<AgentFeed> + Send + Sync>;

/// Says whether a person is present for a run (ts-0251-fc). It is read when a request arrives and must not wait on
/// anything a phase's watcher could be holding up.
pub type PresenceOf = Arc<dyn Fn(&str) -> Presence + Send + Sync>;

/// What the daemon knows of a phase that a host request needs: the role it runs, and the hosts that serve git for its
/// run (ts-0253-et). A held allow belongs to the role.
#[derive(Debug, Clone, Default)]
pub struct HostFacts {
    pub role: String,
    pub git_hosts: Vec<String>,
}

/// Gives the [`HostFacts`] of a phase. It is read when a request arrives and must not wait on anything a phase's
/// watcher could be holding up.
pub type HostFactsOf = Arc<dyn Fn(&PhaseKey) -> HostFacts + Send + Sync>;

/// Gives the [`ReadGuard`] of a phase: the run's read-deny list as its snapshot holds it (ts-0265-kd). `None` for a
/// phase with none (no sandbox). It is read when a request of a file tool arrives and must not wait on anything a
/// phase's watcher could be holding up.
pub type ReadGuardOf = Arc<dyn Fn(&PhaseKey) -> Option<ReadGuard> + Send + Sync>;

/// Whether a phase's shim answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Health {
    Responsive,
    /// `since_ms` is the wall clock, in milliseconds since the epoch, when it was first noticed.
    Unresponsive {
        since_ms: u64,
    },
}

/// Why a request to a phase's shim failed.
#[derive(Debug)]
pub enum LinkError {
    /// There is no connection to the phase's shim: the phase is unknown, final, or not connected yet.
    NoLink(PhaseKey),
    /// The shim did not answer within [`PhaseOptions::reply_wait`]. The request may still be carried out when it
    /// does.
    Unresponsive,
    /// The shim answered that it could not do it.
    Shim(String),
    Io(io::Error),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::NoLink(key) => write!(f, "phase {key} has no connection to its shim"),
            LinkError::Unresponsive => write!(f, "the shim did not answer in time"),
            LinkError::Shim(message) => write!(f, "the shim could not do it: {message}"),
            LinkError::Io(error) => write!(f, "writing to the shim: {error}"),
        }
    }
}

impl std::error::Error for LinkError {}

/// Why a phase could not be started or recorded.
#[derive(Debug)]
pub enum PhaseError {
    BadName {
        what: &'static str,
        name: String,
        reason: &'static str,
    },
    /// The phase's name is taken: it was started, or adopted, before.
    Exists(PhaseKey),
    /// The socket's path is over the limit, so no phase is started: the message names the path and the limit.
    SocketPath(String),
    /// The daemon was not given the `collide` binary that runs a shim.
    NoShimExe,
    Io {
        context: String,
        source: io::Error,
    },
    Store(StoreError),
    Transition(TransitionError),
    /// The phase is not paused, so there is nothing to resume.
    NotPaused(PhaseKey),
    /// The phase's last attempt is still being watched: the shim has not finished.
    Busy(PhaseKey),
    /// The phase's shim is up and its child runs, but the session's own start could not be written to it. The child's
    /// stdin was closed, so the phase ends on its own.
    NotStarted(PhaseKey, LinkError),
}

impl fmt::Display for PhaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PhaseError::BadName { what, name, reason } => {
                write!(f, "the {what} name {name:?} is not usable: {reason}")
            }
            PhaseError::Exists(key) => write!(f, "the phase {key} is already there"),
            PhaseError::SocketPath(message) => write!(f, "{message}"),
            PhaseError::NoShimExe => write!(
                f,
                "this daemon was not given the collide binary that runs a shim, so it cannot start a phase"
            ),
            PhaseError::Io { context, source } => write!(f, "{context}: {source}"),
            PhaseError::Store(error) => write!(f, "recording the phase: {error}"),
            PhaseError::Transition(error) => write!(f, "{error}"),
            PhaseError::NotPaused(key) => write!(f, "the phase {key} is not paused"),
            PhaseError::Busy(key) => write!(f, "the last attempt of phase {key} has not finished"),
            PhaseError::NotStarted(key, error) => {
                write!(f, "the agent of phase {key} could not be started: {error}")
            }
        }
    }
}

impl std::error::Error for PhaseError {}

/// Why [`Phases::stop_run`] stopped nothing.
#[derive(Debug)]
pub enum StopRunError {
    /// The run's name is not a usable one.
    Name(PhaseError),
    /// The daemon has no phase of that run.
    Unknown(String),
    /// The stop refused the request or could not read the process table.
    Refused(io::Error),
}

impl fmt::Display for StopRunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StopRunError::Name(error) => write!(f, "{error}"),
            StopRunError::Unknown(run) => write!(f, "the daemon has no run {run:?}"),
            StopRunError::Refused(error) => write!(f, "the stop did not run: {error}"),
        }
    }
}

impl std::error::Error for StopRunError {}

/// What a [`Phases`] is made of: where the runs are, how a shim is started, and how the daemon reports.
pub struct PhasesConfig {
    pub runs_dir: PathBuf,
    /// The `collide` binary that runs `collide shim <run-dir>`.
    pub shim_exe: Option<PathBuf>,
    /// What a shim needs to start the daemon again, written into each `spec.json`; and the environment the shim
    /// process itself has.
    pub daemon_start: Option<DaemonStart>,
    pub options: PhaseOptions,
    pub on_phase_end: Option<PhaseEndHook>,
    pub store: Arc<Store>,
    pub clocks: Arc<dyn Clocks + Send + Sync>,
    pub log: Arc<dyn Fn(&str) + Send + Sync>,
    /// The process table a stop reads and signals ([`crate::stop::SystemProcesses`] in a running daemon).
    pub processes: Arc<dyn Processes + Send + Sync>,
    /// The workspace implementation's `cleanup` hook, which a stop runs after SIGKILL. `None` until the hook executor
    /// exists (Stage 7).
    pub cleanup: Option<Arc<dyn Cleanup + Send + Sync>>,
    /// Where free space is read from and the floor, for a phase that ends with no `result`: on a full volume it fails
    /// with cause `disk`, not `lost` or `failed` (0.2, Durability). `None` never calls a volume full.
    pub disk: Option<(Arc<dyn FreeSpace + Send + Sync>, FloorSource)>,
    /// The Queue the phases put a permission request in, and take it out of when it is answered.
    pub queue: Arc<Queue>,
    /// Called when a phase pauses ([`PhasePauseHook`]).
    pub on_phase_pause: Option<PhasePauseHook>,
    /// Rebuilds the feed of an agent phase from its journal after a restart ([`FeedRebuilder`]).
    pub rebuild_feed: Option<FeedRebuilder>,
    /// The always-recorded metrics: the phase's spans, its agent's events and how it ended.
    pub metrics: Arc<Metrics>,
    /// Whether a person is present for a run, which decides what a permission request becomes ([`PresenceOf`]). `None`
    /// is every run present.
    pub presence_of: Option<PresenceOf>,
    /// The role and the git hosts of a phase, which decide how a host request is asked and whose allow it is
    /// ([`HostFactsOf`]). `None` is every phase of one unnamed role, with no git host but the fixed ones.
    pub host_facts: Option<HostFactsOf>,
    /// The read-deny list of a phase, which decides whether a request of a file tool is denied by the daemon
    /// ([`ReadGuardOf`]). `None` is no phase with a list.
    pub read_guard_of: Option<ReadGuardOf>,
    /// Told of each event once the store has it (the event stream's hub in a running daemon).
    pub on_event: Option<EventSink>,
    pub on_output: Option<OutputSink>,
}

/// A lock that a panicking thread poisoned is still a lock.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The answer to a request waiting on the connection.
enum Reply {
    Wrote(u64),
    Failed(String),
}

struct Pending {
    sent: Instant,
    reply: mpsc::Sender<Reply>,
}

/// One connection to one shim. The watcher reads; callers write under `writer`, which is held for one frame.
struct Link {
    writer: Mutex<UnixStream>,
    pending: Mutex<VecDeque<Pending>>,
}

impl Link {
    fn send(&self, message: &DaemonMessage) -> io::Result<()> {
        send(&mut locked(&self.writer), message)
    }

    fn oldest_wait(&self) -> Option<Duration> {
        locked(&self.pending).front().map(|p| p.sent.elapsed())
    }
}

/// A shim's process, as the daemon knows it.
#[derive(Debug, Clone, Copy)]
struct ShimId {
    pid: u32,
    started_us: Option<u64>,
}

struct EntryState {
    state: PhaseState,
    exit: Option<ExitRecord>,
    shim: Option<ShimId>,
    /// The status of a shim this daemon started, once its reaper has it.
    shim_exit: Option<ExitStatus>,
    /// Set by the reaper: the shim this daemon started is gone.
    shim_gone: bool,
    link: Option<Arc<Link>>,
    health: Health,
    /// The record was acknowledged to the shim.
    acknowledged: bool,
    /// A watcher runs for this phase.
    watching: bool,
    /// A stop of the run asked for this phase to end: its exit settles it `stopped` and not `ended` or `failed`.
    stop_requested: bool,
    /// Switching this running headless phase into a PTY take-over: the old shim's exit does not settle the phase.
    take_over_pending: bool,
    /// `run.end_take_over` asked for this terminal phase to end: its exit settles it `ended` so its gates run.
    end_take_over_requested: bool,
    /// This phase has been taken over in a terminal.
    is_take_over: bool,
    /// The shim was started by this daemon and has not answered a request yet.
    starting: bool,
    /// Why the phase paused, while it is paused and the daemon that paused it is this one.
    pause: Option<Pause>,
    /// When the phase first reported a retry with no model answer, on `Clock::Uptime`, in nanos.
    retry_since_ns: Option<u64>,
    /// Set once the phase exceeded [`PhaseOptions::retry_before_answer_wait`] before its first model answer.
    retry_failure: Option<String>,
    /// A stop has been started for [`EntryState::retry_failure`].
    retry_stopping: bool,
}

struct Entry {
    key: PhaseKey,
    dir: PathBuf,
    inner: Mutex<EntryState>,
    /// The agent session of an agent phase and what it has read of the journal. A phase with none (a plain command,
    /// an adopted one) settles by its exit code. Held for one read or one settle, never while a request waits.
    feed: Option<Mutex<AgentFeed>>,
}

impl Entry {
    fn socket(&self) -> PathBuf {
        self.dir
            .join(shim_files::SOCKET_DIR)
            .join(shim_files::SOCKET)
    }
}

/// Whether a phase directory holds a take-over marker ([`TAKE_OVER_MARKER`]).
fn dir_is_take_over(dir: &Path) -> bool {
    dir.join(TAKE_OVER_MARKER).is_file()
}

/// Whether a phase directory's `spec.json` launches a PTY terminal.
fn dir_is_pty(dir: &Path) -> bool {
    let Ok(text) = fs::read_to_string(dir.join(shim_files::SPEC)) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    value
        .get("stdio")
        .and_then(|stdio| stdio.get("type"))
        .and_then(serde_json::Value::as_str)
        == Some("pty")
}

/// Whether an entry has finished stopping for [`Phases::interrupt_then_close`].
/// While switching into a take-over, the phase stays `running`, so completion is tracked by watcher/shim exit or
/// exit acknowledgement instead of `is_final`.
fn entry_stopped(entry: &Entry) -> bool {
    let state = locked(&entry.inner);
    if state.take_over_pending {
        !state.watching || state.acknowledged || state.shim_gone || state.shim_exit.is_some()
    } else {
        is_final(&state.state)
    }
}

/// A phase that will not be read from again: it ended, or it paused and its shim has finished.
fn is_settled(state: &PhaseState) -> bool {
    is_final(state) || matches!(state, PhaseState::Paused { .. })
}

fn is_final(state: &PhaseState) -> bool {
    matches!(
        state,
        PhaseState::Ended {}
            | PhaseState::Failed { .. }
            | PhaseState::Stopped {}
            | PhaseState::Lost {}
    )
}

fn state_name(state: &PhaseState) -> &'static str {
    match state {
        PhaseState::Pending {} => "pending",
        PhaseState::Running {} => "running",
        PhaseState::Paused { .. } => "paused",
        PhaseState::Ended {} => "ended",
        PhaseState::Failed { .. } => "failed",
        PhaseState::Stopped {} => "stopped",
        PhaseState::Lost {} => "lost",
    }
}

fn exit_text(exit: &ExitRecord) -> String {
    match exit.end {
        ExitEnd::Exited { code } => format!("exited with code {code}"),
        ExitEnd::Signaled { signal } => format!("ended by signal {signal}"),
    }
}

/// Whether the process `pid` is running, and is the one that started at `started_us` when that is known.
pub(crate) fn process_is_running(pid: u32, started_us: Option<u64>) -> bool {
    match sysproc::start_time_us(pid) {
        Some(started) => {
            started_us.is_none_or(|expected| expected == started)
                && sysproc::is_zombie(pid) != Some(true)
        }
        None => false,
    }
}

/// What every thread of the phases shares.
struct PhasesShared {
    runs_dir: PathBuf,
    shim_exe: Option<PathBuf>,
    daemon_start: Option<DaemonStart>,
    options: PhaseOptions,
    on_phase_end: Option<PhaseEndHook>,
    store: Arc<Store>,
    clocks: Arc<dyn Clocks + Send + Sync>,
    log: Arc<dyn Fn(&str) + Send + Sync>,
    processes: Arc<dyn Processes + Send + Sync>,
    cleanup: Option<Arc<dyn Cleanup + Send + Sync>>,
    disk: Option<(Arc<dyn FreeSpace + Send + Sync>, FloorSource)>,
    queue: Arc<Queue>,
    on_phase_pause: Option<PhasePauseHook>,
    metrics: Arc<Metrics>,
    presence_of: Option<PresenceOf>,
    host_facts: Option<HostFactsOf>,
    read_guard_of: Option<ReadGuardOf>,
    /// The hosts a person allowed for a run, rebuilt from the event log at start ([`HeldHosts`]).
    held: Mutex<HeldHosts>,
    on_event: Option<EventSink>,
    on_output: Option<OutputSink>,
    table: Mutex<HashMap<PhaseKey, Arc<Entry>>>,
    /// Held to take the next event number and write the event, so two threads never take the same one.
    events: Mutex<()>,
    watchers: Mutex<Vec<JoinHandle<()>>>,
    /// The threads that stop the children of lost phases; [`Phases::stop`] waits for them.
    stoppers: Mutex<Vec<JoinHandle<()>>>,
    stopping: AtomicBool,
}

/// The phases of a daemon. Cloning it shares them.
#[derive(Clone)]
pub struct Phases {
    shared: Arc<PhasesShared>,
}

/// What the daemon's [`ReadGuard`] decided for a single tool request.
enum ReadCheck {
    Denied,
    AllowAttachment,
    Pass,
}

/// The text stored as a phase's failure when it ended with no `result` on a full volume.
const DISK_FAILURE: &str = "disk";

/// Failure message for a phase stopped after retrying before its first model answer (ts-0347-ms).
pub(crate) fn retry_before_answer_message(refused_hosts: &[String]) -> String {
    let base =
        "stopped after retrying with no model answer: the profile or the hosts list may lack a host";
    if refused_hosts.is_empty() {
        base.to_string()
    } else {
        format!("{base} (refused hosts: {})", refused_hosts.join(", "))
    }
}

/// What one `guard.decision` says that differs from one answer to the next. The scope is `once` and the host unset for
/// an answer that reaches no further; an answer about a host names it, and its scope says how long the answer lasts.
struct Decision {
    layer: GuardLayer,
    verdict: GuardVerdict,
    rule: Option<String>,
    scope: GuardScope,
    actor: ActorKind,
    program: Option<String>,
    host: Option<String>,
}

/// What an agent phase's session settled on, and whether the volume was full when it ended with no `result`.
struct Settled {
    outcome: PhaseOutcome,
    volume_full: bool,
    /// The session paused instead of ending: a usage limit, or a budget that ran out.
    pause: Option<Pause>,
}

/// What a change of state did.
struct Advanced {
    changed: bool,
    /// The event is in the store.
    durable: bool,
}

impl Phases {
    /// Makes the phases of a daemon and restores what the event log says of them: the last state of each phase. The
    /// shims themselves are found by [`Phases::adopt`].
    pub fn new(config: PhasesConfig) -> Result<Phases, StoreError> {
        let PhasesConfig {
            runs_dir,
            shim_exe,
            daemon_start,
            options,
            on_phase_end,
            store,
            clocks,
            log,
            processes,
            cleanup,
            disk,
            queue,
            on_phase_pause,
            rebuild_feed,
            metrics,
            presence_of,
            host_facts,
            read_guard_of,
            on_event,
            on_output,
        } = config;
        let mut last: HashMap<PhaseKey, PhaseState> = HashMap::new();
        // The hosts a person allowed for a run are read back from the same events, in order.
        let mut held = HeldHosts::default();
        for event in store.events_since(0)? {
            held.apply(&event.body, event.wall_ms, &|run, phase| {
                PhaseKey::new(run, phase)
                    .map(|key| facts_of(host_facts.as_ref(), &key).role)
                    .unwrap_or_default()
            });
            if let EventBody::PhaseTransition { run, phase, to, .. } = event.body
                && let Ok(key) = PhaseKey::new(&run, &phase)
            {
                last.insert(key, to);
            }
        }
        let now_ms = clocks.read(Clock::Wall).nanos / 1_000_000;
        let table = last
            .into_iter()
            .map(|(key, state)| {
                let dir = runs_dir.join(&key.run).join(&key.phase);
                // A phase that is running when the daemon starts gets its session back from its journal, so a request
                // it was asked and nobody answered is still there to answer. A take-over or PTY phase has no headless
                // agent session: rebuilding one from an empty journal turns a clean exit into a `NoResult` failure.
                let feed = if is_settled(&state) || dir_is_take_over(&dir) || dir_is_pty(&dir) {
                    None
                } else {
                    rebuild_feed
                        .as_ref()
                        .and_then(|rebuild| rebuild(&key, &dir))
                };
                // A run with no person present has no card for a request: it is refused once the session has its link
                // (`Phases::refuse_pending`).
                let absent = presence_of
                    .as_ref()
                    .is_some_and(|source| source(&key.run) == Presence::Absent);
                if let Some(feed) = &feed
                    && !absent
                {
                    keep_permission_items(
                        &queue,
                        &key,
                        &feed.pending_permissions(),
                        &facts_of(host_facts.as_ref(), &key),
                        now_ms,
                    );
                }
                let entry = Arc::new(Entry {
                    key: key.clone(),
                    dir,
                    inner: Mutex::new(EntryState::new(state)),
                    feed: feed.map(|feed| told(feed, &key, on_output.as_ref())),
                });
                (key, entry)
            })
            .collect();
        Ok(Phases {
            shared: Arc::new(PhasesShared {
                runs_dir,
                shim_exe,
                daemon_start,
                options,
                on_phase_end,
                store,
                clocks,
                log,
                processes,
                cleanup,
                disk,
                queue,
                on_phase_pause,
                metrics,
                presence_of,
                host_facts,
                read_guard_of,
                held: Mutex::new(held),
                on_event,
                on_output,
                table: Mutex::new(table),
                events: Mutex::new(()),
                watchers: Mutex::new(Vec::new()),
                stoppers: Mutex::new(Vec::new()),
                stopping: AtomicBool::new(false),
            }),
        })
    }

    /// Stops the watchers, which end within a poll, and waits for them, and for any stop of a lost phase's child that
    /// is running (it ends within [`PhaseOptions::lost_grace`] and the settle of [`crate::stop`]). The shims go on:
    /// they belong to no daemon.
    pub fn stop(&self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        let handles = std::mem::take(&mut *locked(&self.shared.watchers));
        for handle in handles {
            let _ = handle.join();
        }
        let stoppers = std::mem::take(&mut *locked(&self.shared.stoppers));
        for handle in stoppers {
            let _ = handle.join();
        }
    }

    fn stopping(&self) -> bool {
        self.shared.stopping.load(Ordering::SeqCst)
    }

    fn log(&self, text: &str) {
        (self.shared.log)(text);
    }

    fn now_ms(&self) -> u64 {
        self.shared.clocks.read(Clock::Wall).nanos / 1_000_000
    }

    fn entry(&self, key: &PhaseKey) -> Option<Arc<Entry>> {
        locked(&self.shared.table).get(key).cloned()
    }

    // ---- what a caller asks ----------------------------------------------------------------------------------

    /// Whether the daemon has a phase of the run.
    pub fn has_run(&self, run: &str) -> bool {
        locked(&self.shared.table).keys().any(|key| key.run == run)
    }

    /// The run's phases and the state each is in, by phase name.
    pub fn run_phases(&self, run: &str) -> Vec<(String, PhaseState)> {
        let mut phases: Vec<(String, PhaseState)> = locked(&self.shared.table)
            .values()
            .filter(|e| e.key.run == run)
            .map(|e| (e.key.phase.clone(), locked(&e.inner).state.clone()))
            .collect();
        phases.sort_by(|a, b| a.0.cmp(&b.0));
        phases
    }

    /// The phase's state, or `None` for a phase the daemon does not know.
    pub fn state(&self, key: &PhaseKey) -> Option<PhaseState> {
        self.entry(key).map(|e| locked(&e.inner).state.clone())
    }

    /// Whether a person asked for the phase to stop, whether or not it has yet.
    pub fn stop_requested(&self, key: &PhaseKey) -> bool {
        self.entry(key)
            .is_some_and(|e| locked(&e.inner).stop_requested)
    }

    /// Whether the phase's shim answers; `None` for an unknown phase.
    pub fn health(&self, key: &PhaseKey) -> Option<Health> {
        self.entry(key).map(|e| locked(&e.inner).health.clone())
    }

    /// The exit record the daemon holds for the phase: the shim's, once the phase ended through it.
    pub fn exit_record(&self, key: &PhaseKey) -> Option<ExitRecord> {
        self.entry(key).and_then(|e| locked(&e.inner).exit.clone())
    }

    /// The socket of the phase's shim.
    pub fn socket(&self, key: &PhaseKey) -> PathBuf {
        self.phase_dir(key)
            .join(shim_files::SOCKET_DIR)
            .join(shim_files::SOCKET)
    }

    /// The folder of a phase: its spec, journal, exit record and the shim's socket.
    pub fn phase_dir(&self, key: &PhaseKey) -> PathBuf {
        self.shared.runs_dir.join(&key.run).join(&key.phase)
    }

    /// The pid of the phase's shim, once known.
    pub fn shim_pid(&self, key: &PhaseKey) -> Option<u32> {
        self.entry(key)
            .and_then(|e| locked(&e.inner).shim.map(|s| s.pid))
    }

    /// How the shim ended, for a shim this daemon started and whose reaper has taken it.
    pub fn shim_exit(&self, key: &PhaseKey) -> Option<ExitStatus> {
        self.entry(key).and_then(|e| locked(&e.inner).shim_exit)
    }

    /// How many phases of runs and asks have not reached a final state. A Desk is not work that goes on by itself, so
    /// it keeps no Mac awake and is no live run.
    pub fn live(&self) -> usize {
        self.live_keys()
            .iter()
            .filter(|key| !crate::desk::is_desk(key))
            .count()
    }

    /// The phases that have not reached a final state, a Desk's session included.
    pub fn live_keys(&self) -> Vec<PhaseKey> {
        locked(&self.shared.table)
            .values()
            .filter(|e| !is_final(&locked(&e.inner).state))
            .map(|e| e.key.clone())
            .collect()
    }

    /// Running non-Desk child identities (`(run_id, child_pid, started_unix_us, work_copy)`), checked for liveness (`ts-0564-sb`).
    pub fn live_run_pids(&self) -> Vec<(String, u32, u64, Option<String>)> {
        let entries: Vec<_> = locked(&self.shared.table)
            .values()
            .filter(|e| {
                matches!(locked(&e.inner).state, PhaseState::Running {})
                    && !crate::desk::is_desk(&e.key)
            })
            .map(|e| (e.key.run.clone(), e.dir.clone()))
            .collect();
        entries
            .into_iter()
            .filter_map(|(run, dir)| {
                let id = read_identity(&dir.join(shim_files::CHILD))?;
                let work_copy = || {
                    let text = fs::read(dir.join(shim_files::SPEC)).ok()?;
                    let spec: serde_json::Value = serde_json::from_slice(&text).ok()?;
                    spec.get("cwd")?.as_str().map(str::to_string)
                };
                process_is_running(id.pid, Some(id.started_unix_us))
                    .then(|| (run, id.pid, id.started_unix_us, work_copy()))
            })
            .collect()
    }

    /// The phases whose shim is unresponsive, as `run/phase`, in order.
    pub fn unresponsive(&self) -> Vec<String> {
        let mut names: Vec<String> = locked(&self.shared.table)
            .values()
            .filter(|e| matches!(locked(&e.inner).health, Health::Unresponsive { .. }))
            .map(|e| e.key.to_string())
            .collect();
        names.sort();
        names
    }

    /// Writes `data` to the phase's child through its shim and returns the journal's sequence for it. Waits for the
    /// shim's answer for [`PhaseOptions::reply_wait`], or `start_wait` for its first one; a shim that does not answer is reported unresponsive, and the
    /// request is not withdrawn: it is carried out when the shim runs again.
    pub fn write(&self, key: &PhaseKey, data: &str) -> Result<u64, LinkError> {
        let entry = self
            .entry(key)
            .ok_or_else(|| LinkError::NoLink(key.clone()))?;
        let link = self.link_of(&entry)?;
        let (reply, answer) = mpsc::channel();
        {
            // One frame at a time on this connection; other phases have their own.
            let mut writer = locked(&link.writer);
            locked(&link.pending).push_back(Pending {
                sent: Instant::now(),
                reply,
            });
            let message = DaemonMessage::Write {
                data: data.to_string(),
            };
            if let Err(error) = send(&mut writer, &message) {
                locked(&link.pending).pop_back();
                return Err(LinkError::Io(error));
            }
        }
        match answer.recv_timeout(self.patience(&entry)) {
            Ok(Reply::Wrote(seq)) => {
                locked(&entry.inner).starting = false;
                Ok(seq)
            }
            Ok(Reply::Failed(message)) => Err(LinkError::Shim(message)),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.mark_unresponsive(&entry);
                Err(LinkError::Unresponsive)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(LinkError::NoLink(key.clone())),
        }
    }

    /// Closes the phase's child's stdin through its shim. The shim sends no answer to it; a failure it reports is
    /// logged.
    pub fn close_stdin(&self, key: &PhaseKey) -> Result<(), LinkError> {
        let entry = self
            .entry(key)
            .ok_or_else(|| LinkError::NoLink(key.clone()))?;
        let link = self.link_of(&entry)?;
        link.send(&DaemonMessage::CloseStdin {})
            .map_err(LinkError::Io)
    }

    /// Whether the phase is a take-over (in memory or persisted via [`TAKE_OVER_MARKER`] across daemon restarts).
    pub fn is_take_over(&self, key: &PhaseKey) -> bool {
        self.entry(key).is_some_and(|entry| {
            locked(&entry.inner).is_take_over || dir_is_take_over(&entry.dir)
        })
    }

    /// Whether the phase's `spec.json` launches a PTY terminal.
    pub fn is_pty(&self, key: &PhaseKey) -> bool {
        self.entry(key).is_some_and(|entry| dir_is_pty(&entry.dir))
    }

    /// Stops a running headless phase's child without settling the phase, so [`Phases::start_take_over_phase`] can
    /// replace it with an interactive PTY shim in the same session.
    pub fn prepare_take_over(&self, key: &PhaseKey) -> Result<(), String> {
        let entry = self
            .entry(key)
            .ok_or_else(|| format!("the daemon has no phase {key}"))?;
        {
            let mut state = locked(&entry.inner);
            if !matches!(state.state, PhaseState::Running {}) {
                return Err(format!("phase {key} is not running"));
            }
            if state.take_over_pending {
                return Err(format!("phase {key} is already being taken over"));
            }
            if entry.feed.is_none() {
                return Err(format!("phase {key} has no headless agent session to take over"));
            }
            state.take_over_pending = true;
        }
        self.interrupt_then_close(&[entry.clone()]);
        let mut request = StopRequest::new(&key.run);
        request.run_start_us = self.run_start_us(&key.run);
        request.poll = self.shared.options.poll;
        request.grace = Duration::from_secs(2);
        if let Some(identity) = read_identity(&entry.dir.join(shim_files::CHILD)) {
            request.roots.push(Root {
                pid: identity.pid,
                started_us: identity.started_unix_us,
            });
        }
        if let Err(error) = stop_tree(
            self.shared.processes.as_ref(),
            &request,
            self.cleanup_hook(),
        ) {
            locked(&entry.inner).take_over_pending = false;
            return Err(format!("stopping headless phase {key} for take-over: {error}"));
        }
        let until = Instant::now() + STOP_SETTLE_WAIT;
        while locked(&entry.inner).watching && Instant::now() < until {
            thread::sleep(self.shared.options.poll);
        }
        if locked(&entry.inner).watching {
            locked(&entry.inner).take_over_pending = false;
            return Err(format!("headless phase {key} did not stop in time for take-over"));
        }
        Ok(())
    }

    /// Clears a pending take-over mark when launching the replacement PTY shim failed before start.
    pub fn cancel_take_over(&self, key: &PhaseKey) {
        if let Some(entry) = self.entry(key) {
            locked(&entry.inner).take_over_pending = false;
        }
    }

    /// Replaces a prepared headless phase with an interactive PTY shim, archiving the previous attempt under
    /// `attempt-<n>` and keeping the phase `running` throughout.
    pub fn start_take_over_phase(
        &self,
        key: &PhaseKey,
        spec: &PhaseSpec,
    ) -> Result<(), PhaseError> {
        let shim_exe = self.shared.shim_exe.clone().ok_or(PhaseError::NoShimExe)?;
        let old = self
            .entry(key)
            .ok_or_else(|| PhaseError::NotPaused(key.clone()))?;
        {
            let state = locked(&old.inner);
            if !matches!(state.state, PhaseState::Running {}) || !state.take_over_pending {
                return Err(PhaseError::Busy(key.clone()));
            }
            if state.watching {
                return Err(PhaseError::Busy(key.clone()));
            }
        }
        let entry = {
            let mut table = locked(&self.shared.table);
            let current = table.get(key).cloned();
            if !current.is_some_and(|current| Arc::ptr_eq(&current, &old)) {
                return Err(PhaseError::Busy(key.clone()));
            }
            let mut state = EntryState::starting(PhaseState::Running {});
            state.is_take_over = true;
            let entry = Arc::new(Entry {
                key: key.clone(),
                dir: old.dir.clone(),
                inner: Mutex::new(state),
                feed: None,
            });
            table.insert(key.clone(), entry.clone());
            entry
        };
        // The replacement phase has no headless session, so any pending permission or network-host Queue items
        // from the old attempt can never be answered and must be dropped cleanly.
        self.drop_stale_permission_items(key, &[]);
        let marker_bytes = serde_json::json!({
            "take_over": true,
            "started_ms": self.now_ms(),
        })
        .to_string();
        let started = archive_attempt(&entry.dir)
            .map_err(|source| PhaseError::Io {
                context: format!("moving the last attempt of {}", entry.dir.display()),
                source,
            })
            .and_then(|()| self.write_spec(&entry, spec, &BTreeMap::new()))
            .and_then(|()| {
                crate::atomic_write::write_atomically(
                    &entry.dir,
                    TAKE_OVER_MARKER,
                    marker_bytes.as_bytes(),
                    0o600,
                    |f| f,
                )
                .map_err(|source| PhaseError::Io {
                    context: format!("writing {}", entry.dir.join(TAKE_OVER_MARKER).display()),
                    source: io::Error::other(source.to_string()),
                })
            })
            .and_then(|()| self.spawn_shim(&shim_exe, &entry, &BTreeMap::new()));
        if let Err(error) = started {
            self.fail_to_start(&entry, &error);
            return Err(error);
        }
        self.log(&format!("phase {key}: started take-over terminal shim"));
        self.watch(&entry);
        Ok(())
    }

    /// Ends a running terminal phase as `ended` (not `stopped`), so its gates run as usual (0.11; ts-0410-tx).
    pub fn end_take_over(&self, key: &PhaseKey) -> Result<(), String> {
        let entry = self
            .entry(key)
            .ok_or_else(|| format!("the daemon has no phase {key}"))?;
        if !self.is_pty(key) {
            return Err(format!("phase {key} is not running in a terminal"));
        }
        {
            let mut state = locked(&entry.inner);
            if !matches!(state.state, PhaseState::Running {}) {
                return Err(format!("phase {key} is not running"));
            }
            state.end_take_over_requested = true;
        }
        let mut request = StopRequest::new(&key.run);
        request.run_start_us = self.run_start_us(&key.run);
        request.poll = self.shared.options.poll;
        request.grace = Duration::from_secs(2);
        if let Some(identity) = read_identity(&entry.dir.join(shim_files::CHILD)) {
            request.roots.push(Root {
                pid: identity.pid,
                started_us: identity.started_unix_us,
            });
        }
        let _ = stop_tree(
            self.shared.processes.as_ref(),
            &request,
            self.cleanup_hook(),
        )
        .map_err(|error| format!("ending take-over for phase {key}: {error}"))?;
        let until = Instant::now() + STOP_SETTLE_WAIT;
        while !is_final(&locked(&entry.inner).state) && Instant::now() < until {
            thread::sleep(self.shared.options.poll);
        }
        if !is_final(&locked(&entry.inner).state) {
            return Err(format!("phase {key} did not end in time"));
        }
        Ok(())
    }

    /// How long a request to the phase's shim may take: longer while the shim is still starting.
    fn patience(&self, entry: &Entry) -> Duration {
        if locked(&entry.inner).starting {
            self.shared.options.start_wait
        } else {
            self.shared.options.reply_wait
        }
    }

    /// The phase's connection. A phase that has just started, or whose daemon has just restarted, has none until its
    /// watcher has done the handshake, so this waits for it for as long as a request may take
    /// ([`Phases::patience`]) while the phase has not ended. It never waits on a shim: only on the watcher's connect, which is a thread of its own.
    fn link_of(&self, entry: &Arc<Entry>) -> Result<Arc<Link>, LinkError> {
        let until = Instant::now() + self.patience(entry);
        loop {
            {
                let state = locked(&entry.inner);
                if let Some(link) = &state.link {
                    return Ok(link.clone());
                }
                if is_final(&state.state) {
                    return Err(LinkError::NoLink(entry.key.clone()));
                }
                if Instant::now() >= until {
                    return Err(match state.health {
                        Health::Unresponsive { .. } => LinkError::Unresponsive,
                        Health::Responsive => LinkError::NoLink(entry.key.clone()),
                    });
                }
            }
            if self.stopping() {
                return Err(LinkError::NoLink(entry.key.clone()));
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    // ---- starting a phase ------------------------------------------------------------------------------------

    /// Starts a phase: makes its directory and `spec.json`, records it `pending`, starts its shim, and records it
    /// `running`. Nothing is made for a name that is bad or taken, or whose socket path is over the limit. A shim that
    /// cannot be started makes the phase `failed`, and the error says why.
    pub fn start_phase(&self, key: &PhaseKey, spec: &PhaseSpec) -> Result<(), PhaseError> {
        self.start_phase_with(key, spec, None, &BTreeMap::new())
    }

    /// [`Phases::start_phase`] for a child that gets `secrets` in its environment, on top of the spec's. The values
    /// are in no file: `spec.json` names them ([`crate::shim::ENV_FROM_SHIM`]) and the shim takes them from its own
    /// environment, where this puts them.
    pub fn start_phase_with_secrets(
        &self,
        key: &PhaseKey,
        spec: &PhaseSpec,
        secrets: &BTreeMap<String, String>,
    ) -> Result<(), PhaseError> {
        self.start_phase_with(key, spec, None, secrets)
    }

    /// Starts an agent phase: [`Phases::start_phase`], with the session whose stream the phase's watcher feeds from
    /// the journal ([`AgentFeed`]) and whose outcome settles the phase. The caller sends the first turn with
    /// [`Phases::send_turn`].
    pub fn start_agent_phase(
        &self,
        key: &PhaseKey,
        spec: &PhaseSpec,
        feed: AgentFeed,
    ) -> Result<(), PhaseError> {
        self.start_phase_with(key, spec, Some(feed), &BTreeMap::new())
    }

    fn start_phase_with(
        &self,
        key: &PhaseKey,
        spec: &PhaseSpec,
        feed: Option<AgentFeed>,
        secrets: &BTreeMap<String, String>,
    ) -> Result<(), PhaseError> {
        let shim_exe = self.shared.shim_exe.clone().ok_or(PhaseError::NoShimExe)?;
        let dir = self.shared.runs_dir.join(&key.run).join(&key.phase);
        let socket = dir.join(shim_files::SOCKET_DIR).join(shim_files::SOCKET);
        check_socket_path(&socket).map_err(|e| PhaseError::SocketPath(e.to_string()))?;
        let entry = {
            let mut table = locked(&self.shared.table);
            if table.contains_key(key) {
                return Err(PhaseError::Exists(key.clone()));
            }
            let entry = Arc::new(Entry {
                key: key.clone(),
                dir: dir.clone(),
                inner: Mutex::new(EntryState::starting(PhaseState::Pending {})),
                feed: feed.map(|feed| told(feed, key, self.shared.on_output.as_ref())),
            });
            table.insert(key.clone(), entry.clone());
            entry
        };
        let made = self.make_dir_and_spec(&entry, spec, secrets);
        if let Err(error) = made {
            // The name is taken by a directory that was already there, or by one that could not be made.
            self.fail_to_start(&entry, &error);
            return Err(error);
        }
        if let Err(error) = self
            .record(&entry.key, None, PhaseState::Pending {})
            .map_err(PhaseError::Store)
        {
            self.fail_to_start(&entry, &error);
            return Err(error);
        }
        match self.spawn_shim(&shim_exe, &entry, secrets) {
            Ok(()) => {}
            Err(error) => {
                self.fail_to_start(&entry, &error);
                return Err(error);
            }
        }
        match self.advance(&entry, PhaseState::Running {}, None) {
            Ok(_) => {}
            Err(error) => {
                self.log(&format!(
                    "phase {key}: could not be recorded running: {error}"
                ));
            }
        }
        self.log(&format!("phase {key}: started its shim"));
        self.watch(&entry);
        self.start_session(&entry)
    }

    /// Writes the session's own start, for a feed made to be started on launch ([`AgentFeed::start_on_launch`]): an ACP
    /// session's `initialize`. The shim is up, so the write is journaled before the child sees it; no turn goes before
    /// it. The first turn of such a feed is the session's own (it writes the first prompt when the agent has answered),
    /// so the caller sends none. A feed that is not made so has nothing written here.
    fn start_session(&self, entry: &Arc<Entry>) -> Result<(), PhaseError> {
        let Some(feed) = &entry.feed else {
            return Ok(());
        };
        let (step, events) = {
            let mut feed = locked(feed);
            if !feed.starts_on_launch() {
                return Ok(());
            }
            let step = feed.start();
            (step, feed.take_events())
        };
        self.shared
            .metrics
            .turn_started(&entry.key.run, &entry.key.phase);
        self.record_events(&entry.key, &events);
        for bytes in step.writes {
            if let Err(error) = self.write(&entry.key, &String::from_utf8_lossy(&bytes)) {
                // The agent would wait for a write that is not coming: its stdin is closed, so it ends and the
                // phase settles with what the session makes of that.
                if let Err(closed) = self.close_stdin(&entry.key) {
                    self.log(&format!(
                        "phase {}: stdin was not closed after the start failed: {closed}",
                        entry.key
                    ));
                }
                return Err(PhaseError::NotStarted(entry.key.clone(), error));
            }
        }
        Ok(())
    }

    fn make_dir_and_spec(
        &self,
        entry: &Arc<Entry>,
        spec: &PhaseSpec,
        secrets: &BTreeMap<String, String>,
    ) -> Result<(), PhaseError> {
        let io_error = |context: String| move |source| PhaseError::Io { context, source };
        let run_dir = self.shared.runs_dir.join(&entry.key.run);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&run_dir)
            .map_err(io_error(format!("making {}", run_dir.display())))?;
        match fs::DirBuilder::new().mode(0o700).create(&entry.dir) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(PhaseError::Exists(entry.key.clone()));
            }
            Err(source) => {
                return Err(PhaseError::Io {
                    context: format!("making {}", entry.dir.display()),
                    source,
                });
            }
        }
        self.write_spec(entry, spec, secrets)
    }

    /// Writes the phase's `spec.json`, which must not be there yet. A secret's name is in it and its value is not.
    fn write_spec(
        &self,
        entry: &Arc<Entry>,
        spec: &PhaseSpec,
        secrets: &BTreeMap<String, String>,
    ) -> Result<(), PhaseError> {
        let io_error = |context: String| move |source| PhaseError::Io { context, source };
        let shim_spec = ShimSpec {
            program: spec.program.clone(),
            args: spec.args.clone(),
            env: spec.env.clone(),
            cwd: spec.cwd.clone(),
            run_dir: entry.dir.clone(),
            stdio: spec.stdio,
            daemon: self.shared.daemon_start.clone(),
            containment: None,
        };
        let path = entry.dir.join(shim_files::SPEC);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(io_error(format!("making {}", path.display())))?;
        let mut json = shim_spec.to_json();
        if !secrets.is_empty()
            && let Some(object) = json.as_object_mut()
        {
            object.insert(
                crate::shim::ENV_FROM_SHIM.to_string(),
                secrets.keys().cloned().collect::<Vec<_>>().into(),
            );
        }
        file.write_all(json.to_string().as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(io_error(format!("writing {}", path.display())))
    }

    /// Starts the next attempt of an agent phase that paused (a usage limit, a budget): the phase goes `paused →
    /// running` and a new shim runs `spec`, whose session is `feed`. The files of the attempt before are moved into
    /// `attempt-<n>` in the phase's folder, so the new attempt has a journal and an `exit.json` of its own and the
    /// phase's folder holds one live attempt. The caller sends the first turn with [`Phases::send_turn`].
    ///
    /// The phase must be paused, and only one caller gets to resume it: the move to `running` is recorded under the
    /// phase's lock, so a second caller finds the phase running and is refused.
    pub fn resume_agent_phase(
        &self,
        key: &PhaseKey,
        spec: &PhaseSpec,
        feed: AgentFeed,
    ) -> Result<(), PhaseError> {
        let shim_exe = self.shared.shim_exe.clone().ok_or(PhaseError::NoShimExe)?;
        let old = self
            .entry(key)
            .ok_or_else(|| PhaseError::NotPaused(key.clone()))?;
        let cause = match locked(&old.inner).state {
            PhaseState::Paused { cause } => cause,
            _ => return Err(PhaseError::NotPaused(key.clone())),
        };
        // The last attempt's watcher ends once its shim has been acknowledged; its shim ends with it.
        let until = Instant::now() + self.shared.options.lost_grace;
        while locked(&old.inner).watching && Instant::now() < until {
            thread::sleep(self.shared.options.poll);
        }
        if locked(&old.inner).watching {
            return Err(PhaseError::Busy(key.clone()));
        }
        let entry = {
            let mut table = locked(&self.shared.table);
            // Held across the check and the insert: the one that replaces the paused entry resumes it.
            let current = table.get(key).cloned();
            if !current.is_some_and(|current| Arc::ptr_eq(&current, &old)) {
                return Err(PhaseError::NotPaused(key.clone()));
            }
            let entry = Arc::new(Entry {
                key: key.clone(),
                dir: old.dir.clone(),
                inner: Mutex::new(EntryState::starting(PhaseState::Paused { cause })),
                feed: Some(Mutex::new(feed)),
            });
            table.insert(key.clone(), entry.clone());
            entry
        };
        let started = archive_attempt(&entry.dir)
            .map_err(|source| PhaseError::Io {
                context: format!("moving the last attempt of {}", entry.dir.display()),
                source,
            })
            .and_then(|()| self.write_spec(&entry, spec, &BTreeMap::new()))
            .and_then(|()| self.spawn_shim(&shim_exe, &entry, &BTreeMap::new()));
        if let Err(error) = started {
            self.fail_to_start(&entry, &error);
            return Err(error);
        }
        if let Err(error) = self.advance(&entry, PhaseState::Running {}, None) {
            self.log(&format!(
                "phase {key}: could not be recorded running: {error}"
            ));
        }
        self.log(&format!("phase {key}: resumed with a new shim"));
        self.watch(&entry);
        Ok(())
    }

    /// Starts `collide shim <dir>` in a session of its own, so that neither a signal to the daemon's group nor a job
    /// that ends with the daemon reaches it, with a cleared environment (the spec's `daemon.env`, if there is one) and
    /// its output in `shim.log`. A reaper thread takes its exit.
    fn spawn_shim(
        &self,
        exe: &Path,
        entry: &Arc<Entry>,
        secrets: &BTreeMap<String, String>,
    ) -> Result<(), PhaseError> {
        let io_error = |context: String| move |source| PhaseError::Io { context, source };
        let log_path = entry.dir.join(shim_files::SHIM_LOG);
        let log = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&log_path)
            .map_err(io_error(format!("making {}", log_path.display())))?;
        let log_for_errors = log
            .try_clone()
            .map_err(io_error(format!("making {}", log_path.display())))?;
        let mut command = Command::new(exe);
        command
            .arg("shim")
            .arg(&entry.dir)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(log_for_errors);
        if let Some(start) = &self.shared.daemon_start {
            command.envs(&start.env);
        }
        // A shim is runtime: a stop never sweeps it, because it must outlive the stop to reap its child and write
        // `exit.json`. The marker is in the environment at exec, which is what a scan reads.
        command.env(RUNTIME_MARKER, "1");
        // The values a spec names but does not hold: the shim passes them to its child.
        command.envs(secrets);
        let mut child = process::spawn_detached(&mut command)
            .map_err(io_error(format!("starting {} shim", exe.display())))?;
        let pid = child.id();
        {
            let mut state = locked(&entry.inner);
            state.shim = Some(ShimId {
                pid,
                started_us: sysproc::start_time_us(pid),
            });
        }
        let reaped = entry.clone();
        let reaper = thread::Builder::new()
            .name("collide-shim-reaper".to_string())
            .spawn(move || {
                // The daemon's own child: its exit is taken here, and nowhere else takes it.
                let status = child.wait().ok();
                let mut state = locked(&reaped.inner);
                state.shim_exit = status;
                state.shim_gone = true;
            });
        match reaper {
            Ok(_) => Ok(()),
            Err(source) => Err(PhaseError::Io {
                context: "starting the shim's reaper thread".to_string(),
                source,
            }),
        }
    }

    /// A phase that could not be started is `failed`, and says so in the log.
    fn fail_to_start(&self, entry: &Arc<Entry>, error: &PhaseError) {
        self.log(&format!("phase {}: did not start: {error}", entry.key));
        // `None` for the first event of a phase that was never recorded; `advance` records from the held state.
        let pending_recorded = self
            .shared
            .store
            .events_since(0)
            .map(|events| {
                events.iter().any(|e| {
                    matches!(&e.body, EventBody::PhaseTransition { run, phase, .. }
                        if *run == entry.key.run && *phase == entry.key.phase)
                })
            })
            .unwrap_or(false);
        if !pending_recorded {
            let _ = self.record(&entry.key, None, PhaseState::Pending {});
        }
        match self.advance(entry, PhaseState::Failed { cause: None }, None) {
            Ok(advanced) if advanced.changed => self.ended(entry),
            Ok(_) => {}
            Err(e) => self.log(&format!(
                "phase {}: could not be recorded failed: {e}",
                entry.key
            )),
        }
    }

    // ---- recording -------------------------------------------------------------------------------------------

    /// Writes one `phase.transition` event. The caller holds nothing of the shims.
    fn record(
        &self,
        key: &PhaseKey,
        from: Option<PhaseState>,
        to: PhaseState,
    ) -> Result<(), StoreError> {
        self.append_event(
            Actor {
                kind: ActorKind::Workflow,
                run: Some(key.run.clone()),
                phase: Some(key.phase.clone()),
            },
            EventBody::PhaseTransition {
                run: key.run.clone(),
                phase: key.phase.clone(),
                round: 1,
                from,
                to,
                log: None,
                transcript: None,
            },
        )
    }

    /// Appends one event, numbered and stamped here. Every writer of the event log goes through this, so two threads
    /// never take the same number: the phases' own transitions and the run and workspace events of a file-task run
    /// ([`crate::file_run`]).
    pub fn append_event(&self, actor: Actor, body: EventBody) -> Result<(), StoreError> {
        let _events = locked(&self.shared.events);
        let seq = self.shared.store.last_seq()? + 1;
        let event = Event {
            seq,
            wall_ms: self.now_ms(),
            actor,
            experiment: None,
            body,
        };
        self.shared.store.append_event(&event)?;
        // The held hosts are a view over the log: each event is read once it is stored, here, so what was written and
        // what the table says cannot differ.
        locked(&self.shared.held).apply(&event.body, event.wall_ms, &|run, phase| {
            PhaseKey::new(run, phase)
                .map(|key| facts_of(self.shared.host_facts.as_ref(), &key).role)
                .unwrap_or_default()
        });
        if let Some(sink) = &self.shared.on_event {
            sink(&event);
        }
        Ok(())
    }

    /// Moves a phase to `to` if the state machine allows it: the event first, then the state. A move to the state the
    /// phase is in changes nothing and records nothing. A store that fails is logged, and the state still moves, so
    /// what the daemon knows of a shim is not lost with a disk problem; the move is then reported not durable.
    fn advance(
        &self,
        entry: &Arc<Entry>,
        to: PhaseState,
        exit: Option<ExitRecord>,
    ) -> Result<Advanced, PhaseError> {
        let mut state = locked(&entry.inner);
        if state.state == to {
            if state.exit.is_none() {
                state.exit = exit;
            }
            return Ok(Advanced {
                changed: false,
                durable: true,
            });
        }
        phase_transition(&state.state, &to).map_err(PhaseError::Transition)?;
        let recorded = self.record(&entry.key, Some(state.state.clone()), to.clone());
        let durable = recorded.is_ok();
        if let Err(error) = recorded {
            self.log(&format!(
                "phase {}: the event for {} -> {} was not stored: {error}",
                entry.key,
                state_name(&state.state),
                state_name(&to)
            ));
        }
        let from = std::mem::replace(&mut state.state, to);
        if exit.is_some() {
            state.exit = exit;
        }
        self.log(&format!(
            "phase {}: {} -> {}{}",
            entry.key,
            state_name(&from),
            state_name(&state.state),
            state
                .exit
                .as_ref()
                .map(|e| format!(" ({})", exit_text(e)))
                .unwrap_or_default()
        ));
        let from_pause = matches!(from, PhaseState::Paused { .. });
        self.record_state_metrics(&entry.key, &state.state, state.exit.as_ref(), from_pause);
        Ok(Advanced {
            changed: true,
            durable,
        })
    }

    /// What the metrics keep of a phase's move: the phase span opens when it runs, and each attempt's end (a pause
    /// or a final state) is a row with the shim's exit totals. A final state also ends the phase's spans.
    fn record_state_metrics(
        &self,
        key: &PhaseKey,
        state: &PhaseState,
        exit: Option<&ExitRecord>,
        from_pause: bool,
    ) {
        let metrics = &self.shared.metrics;
        match state {
            PhaseState::Pending {} => {}
            PhaseState::Running {} => metrics.phase_running(&key.run, &key.phase),
            PhaseState::Paused { .. } => {
                metrics.phase_exit(&key.run, &key.phase, state_name(state), exit);
            }
            PhaseState::Ended {}
            | PhaseState::Failed { .. }
            | PhaseState::Stopped {}
            | PhaseState::Lost {} => {
                // The pause's row is this attempt's end already: a second one would count its process twice.
                if !from_pause {
                    metrics.phase_exit(&key.run, &key.phase, state_name(state), exit);
                }
                metrics.phase_ended(&key.run, &key.phase, state_name(state));
            }
        }
    }

    /// Records the events a feed took, which its caller drained while it held the feed.
    /// A hook's denial is a `guard.decision` of the run too: the rule it named and the program of that rule.
    fn record_events(&self, key: &PhaseKey, events: &[StampedEvent]) {
        self.shared.metrics.events(&key.run, &key.phase, events);
        for stamped in events {
            if let AgentEvent::ToolRefused {
                id,
                cause: RefusalCause::Hook,
                rule,
            } = &stamped.event
            {
                // A rule that is not a name is dropped, so no text of a command is kept as one.
                let rule = rule.clone().filter(|rule| is_rule_name(rule));
                let program = rule.as_deref().and_then(program_of_rule).map(String::from);
                self.record_decision(
                    key,
                    id,
                    Decision {
                        layer: GuardLayer::Hook,
                        verdict: GuardVerdict::Deny,
                        rule,
                        scope: GuardScope::Once,
                        actor: ActorKind::Workflow,
                        program,
                        host: None,
                    },
                );
            }
        }
    }

    /// Writes the `guard.decision` of one answer to a tool call. It holds names only, never a command.
    fn record_decision(&self, key: &PhaseKey, tool_call_id: &str, decision: Decision) {
        let written = self.append_event(
            Actor {
                kind: decision.actor,
                run: Some(key.run.clone()),
                phase: Some(key.phase.clone()),
            },
            EventBody::GuardDecision {
                run: key.run.clone(),
                phase: key.phase.clone(),
                tool_call_id: tool_call_id.to_string(),
                layer: decision.layer,
                verdict: decision.verdict,
                rule: decision.rule,
                scope: decision.scope,
                actor: decision.actor,
                program: decision.program,
                host: decision.host,
            },
        );
        if let Err(error) = written {
            self.log(&format!(
                "phase {key}: the decision on {tool_call_id} was not recorded: {error}"
            ));
        }
    }

    /// Tells the end hook that the phase reached a final state, or the pause hook that it paused. No lock is held while
    /// it runs.
    fn ended(&self, entry: &Arc<Entry>) {
        let paused = {
            let state = locked(&entry.inner);
            match (&state.state, &state.pause) {
                (PhaseState::Paused { .. }, Some(pause)) => Some(pause.clone()),
                _ => None,
            }
        };
        if let Some(pause) = paused {
            if let Some(hook) = &self.shared.on_phase_pause {
                hook(
                    self,
                    &PhasePause {
                        key: entry.key.clone(),
                        pause,
                    },
                );
            }
            return;
        }
        let end = {
            let state = locked(&entry.inner);
            PhaseEnd {
                key: entry.key.clone(),
                state: state.state.clone(),
                exit: state.exit.clone(),
            }
        };
        if let Some(hook) = &self.shared.on_phase_end {
            hook(self, &end);
        }
    }

    /// The first event of a phase the daemon did not start and has no event for: it is recorded `running`, so the
    /// events of its end are moves the machine allows.
    fn entry_for_adoption(&self, shim: &AdoptedShim) -> Arc<Entry> {
        if let Some(entry) = self.entry(&shim.key) {
            return entry;
        }
        let entry = Arc::new(Entry {
            key: shim.key.clone(),
            dir: shim.dir.clone(),
            inner: Mutex::new(EntryState::new(PhaseState::Running {})),
            feed: None,
        });
        locked(&self.shared.table).insert(shim.key.clone(), entry.clone());
        if let Err(error) = self.record(&shim.key, None, PhaseState::Running {}) {
            self.log(&format!(
                "phase {}: the event that records it running was not stored: {error}",
                shim.key
            ));
        }
        entry
    }

    // ---- adoption --------------------------------------------------------------------------------------------

    /// Applies what [`crate::daemon::adopt_shims`] found, before the daemon binds its socket. Everything here is
    /// quick and none of it talks to a shim: a live shim gets a watcher thread, which connects on its own.
    pub fn adopt(&self, found: Vec<AdoptedShim>) {
        let mut ended = Vec::new();
        for shim in found {
            let entry = self.entry_for_adoption(&shim);
            if let Some(identity) = shim.identity {
                locked(&entry.inner).shim = Some(ShimId {
                    pid: identity.pid,
                    started_us: Some(identity.started_unix_us),
                });
            }
            if matches!(locked(&entry.inner).state, PhaseState::Pending {})
                && let Err(error) = self.advance(&entry, PhaseState::Running {}, None)
            {
                self.log(&format!("phase {}: {error}", shim.key));
            }
            match shim.state {
                AdoptedState::Alive => {
                    self.log(&format!(
                        "adopted phase {}: its shim {} is running",
                        shim.key,
                        shim.identity
                            .map_or("?".to_string(), |id| id.pid.to_string())
                    ));
                    self.watch(&entry);
                }
                AdoptedState::Exited(record) => {
                    if self.settle_with_exit(&entry, record).changed {
                        ended.push(entry.clone());
                    }
                    // A shim that is still there waits for the acknowledgement.
                    if entry.socket().exists() {
                        self.watch(&entry);
                    }
                }
                AdoptedState::Damaged { reason } => {
                    let moved = move_damaged_exit(&entry.dir, self.now_ms());
                    self.log(&format!(
                        "phase {}: exit.json is damaged ({reason}); {}",
                        shim.key,
                        match moved {
                            Ok(path) => format!("it was moved to {}", path.display()),
                            Err(error) => format!("it could not be moved aside: {error}"),
                        }
                    ));
                    if self.settle_gone(&entry) {
                        ended.push(entry.clone());
                    }
                }
                AdoptedState::Lost => {
                    if self.settle_gone(&entry) {
                        ended.push(entry.clone());
                    }
                }
            }
        }
        for entry in ended {
            self.ended(&entry);
        }
    }

    /// Ends the phase with the shim's record: `ended` for a clean exit, `failed` otherwise (see the module doc for the
    /// `result`). A phase that is final already keeps its state and takes the record if it had none.
    fn settle_with_exit(&self, entry: &Arc<Entry>, exit: ExitRecord) -> Advanced {
        // A phase that paused has settled its attempt, and one switching into take-over stays running.
        let (is_paused, take_over_pending) = {
            let state = locked(&entry.inner);
            (
                matches!(state.state, PhaseState::Paused { .. }),
                state.take_over_pending,
            )
        };
        if is_paused || take_over_pending {
            return Advanced {
                changed: false,
                durable: true,
            };
        }
        if matches!(locked(&entry.inner).state, PhaseState::Pending {})
            && let Err(error) = self.advance(entry, PhaseState::Running {}, None)
        {
            self.log(&format!("phase {}: {error}", entry.key));
        }
        // An agent phase's outcome is its session's: the stream's `result` (and not the exit code) says whether the
        // agent finished. The journal is read to its end first, which is complete once the shim reports the exit.
        let outcome = self.settle_feed(entry, &exit);
        // A phase a stop was asked to end is `stopped`, whatever its exit was: the person asked for it.
        // End take-over settles as `ended` so the phase's gates run as usual (0.11; ts-0410-tx).
        let (stop_requested, end_take_over_requested, retry_failure) = {
            let state = locked(&entry.inner);
            (
                state.stop_requested,
                state.end_take_over_requested,
                state.retry_failure.is_some(),
            )
        };
        let to = if end_take_over_requested {
            PhaseState::Ended {}
        } else if stop_requested {
            PhaseState::Stopped {}
        } else if retry_failure {
            PhaseState::Failed { cause: None }
        } else if let Some(pause) = outcome.as_ref().and_then(|settled| settled.pause.clone()) {
            let cause = pause.cause;
            locked(&entry.inner).pause = Some(pause);
            PhaseState::Paused { cause }
        } else {
            match outcome {
                Some(Settled {
                    outcome: PhaseOutcome::Stopped,
                    ..
                }) => PhaseState::Stopped {},
                Some(Settled {
                    outcome: PhaseOutcome::Lost,
                    ..
                }) => PhaseState::Lost {},
                Some(Settled {
                    outcome: PhaseOutcome::Ended,
                    ..
                }) => phase_ending(&PhaseEnding {
                    exit_recorded: true,
                    result_seen: true,
                    volume_full: false,
                }),
                Some(Settled { volume_full, .. }) => phase_ending(&PhaseEnding {
                    exit_recorded: true,
                    result_seen: false,
                    volume_full,
                }),
                None => {
                    let result_seen = exit.end == ExitEnd::Exited { code: 0 };
                    phase_ending(&PhaseEnding {
                        exit_recorded: true,
                        result_seen,
                        volume_full: !result_seen && self.volume_full(entry),
                    })
                }
            }
        };
        match self.advance(entry, to, Some(exit)) {
            Ok(advanced) => advanced,
            Err(error) => {
                self.log(&format!("phase {}: {error}", entry.key));
                Advanced {
                    changed: false,
                    durable: false,
                }
            }
        }
    }

    /// Settles an agent phase's session with the shim's record: the journal is read to its end, the session says how
    /// the phase ended, and the phase's record (its last usage, its report, why it failed) is stored before the phase
    /// moves, so a reader who sees the phase final sees the record. `None` for a phase with no session and for one that
    /// is final already (its session settled once).
    fn settle_feed(&self, entry: &Arc<Entry>, exit: &ExitRecord) -> Option<Settled> {
        let feed = entry.feed.as_ref()?;
        if is_settled(&locked(&entry.inner).state) {
            return None;
        }
        let (stop_requested, retry_failure) = {
            let state = locked(&entry.inner);
            (state.stop_requested, state.retry_failure.clone())
        };
        let (outcome, mut record, problem, pause, events) = {
            let mut feed = locked(feed);
            let (outcome, record, problem) = feed.settle(Some(exit.clone()));
            let pause = if stop_requested || retry_failure.is_some() {
                None
            } else {
                feed.pause(&outcome)
            };
            (outcome, record, problem, pause, feed.take_events())
        };
        self.record_events(&entry.key, &events);
        if let Some(problem) = problem {
            self.log(&format!("phase {}: {problem}", entry.key));
        }
        // Only an ending with no `result` can be a full volume: any other failure had its say in the stream.
        let volume_full = retry_failure.is_none()
            && matches!(
                outcome,
                PhaseOutcome::Failed {
                    cause: PhaseFailure::NoResult
                }
            )
            && self.volume_full(entry);
        // A pause is not a failure: the record says nothing was wrong with the phase.
        if pause.is_some() {
            record.failure = None;
        } else if let Some(message) = retry_failure {
            record.failure = Some(message);
        } else if volume_full {
            record.failure = Some(DISK_FAILURE.to_string());
        }
        self.store_record(entry, &record);
        Some(Settled {
            outcome,
            volume_full,
            pause,
        })
    }

    /// Whether the volume that holds the phase's journal is under the free-space floor now. A volume that cannot be
    /// read counts as not full, so the phase keeps its other cause.
    fn volume_full(&self, entry: &Arc<Entry>) -> bool {
        let Some((free, floor)) = &self.shared.disk else {
            return false;
        };
        // The floor of the run's board: a run with no board, or one the store does not know, has the user's.
        let board = self
            .shared
            .store
            .run(&entry.key.run)
            .ok()
            .flatten()
            .and_then(|row| row.board);
        match DiskGuard::new(free.as_ref(), floor(board.as_deref())).volume_full(&entry.dir) {
            Ok(full) => full,
            Err(error) => {
                self.log(&format!("phase {}: {error}", entry.key));
                false
            }
        }
    }

    fn store_record(&self, entry: &Arc<Entry>, record: &PhaseRecord) {
        if let Err(error) =
            self.shared
                .store
                .set_phase_record(&entry.key.run, &entry.key.phase, record)
        {
            self.log(&format!(
                "phase {}: its record was not stored: {error}",
                entry.key
            ));
        }
    }

    /// Reads what the shim has journaled since the last read, feeds it to the phase's session and acts on what the
    /// session asks: bytes to write (sent without waiting, because the watcher is the thread that reads the answer),
    /// stdin to close, and a record to store.
    fn pump_feed(&self, entry: &Arc<Entry>, link: &Arc<Link>) {
        let Some(feed) = &entry.feed else { return };
        if is_settled(&locked(&entry.inner).state) {
            return;
        }
        let (pumped, record, events, pending, retrying_before_answer) = {
            let mut feed = locked(feed);
            let pumped = feed.pump();
            let record = pumped.record_changed.then(|| feed.record(None));
            let pending = feed.pending_permissions();
            let retrying = feed.retrying_before_answer();
            (pumped, record, feed.take_events(), pending, retrying)
        };
        self.record_events(&entry.key, &events);
        if let Some(problem) = &pumped.problem {
            self.log(&format!("phase {}: {problem}", entry.key));
        }
        for bytes in &pumped.writes {
            if let Err(error) = send_unawaited(link, bytes) {
                self.log(&format!(
                    "phase {}: a write of the session was not sent: {error}",
                    entry.key
                ));
            }
        }
        if pumped.close_stdin
            && let Err(error) = link.send(&DaemonMessage::CloseStdin {})
        {
            self.log(&format!(
                "phase {}: stdin was not closed after the turn: {error}",
                entry.key
            ));
        }
        if let Some(record) = record {
            self.store_record(entry, &record);
        }
        for request in &pumped.requests {
            // A path the run may not read is first, so the decision names the real reason whoever is there. Next is
            // an exact plain `Read` of a sent chat attachment (before `Presence::Absent` so unattended runs can read
            // what the person attached, and without prompting the Queue when present). Then a person who is not there:
            // nothing asks, and nothing is held for a run that has no one to allow. Then a host the run holds for this
            // phase's role is answered by the daemon, and the rest ask.
            match self.check_read(&entry.key, request) {
                ReadCheck::Denied => self.refuse_read(entry, link, request),
                ReadCheck::AllowAttachment => self.allow_attachment(entry, link, request),
                ReadCheck::Pass if self.presence_of(&entry.key.run) == Presence::Absent => {
                    self.refuse_permission(entry, link, request);
                }
                ReadCheck::Pass => {
                    if let Some(host) = request
                        .network_host()
                        .filter(|host| self.is_held(&entry.key, host))
                    {
                        self.allow_held(entry, link, request, &host);
                    } else {
                        self.ask_permission(&entry.key, request);
                    }
                }
            }
        }
        if pumped.turn_ended {
            self.drop_stale_permission_items(&entry.key, &pending);
        }
        self.check_retry_stall(entry, link, retrying_before_answer);
    }

    /// Stops a phase that has reported retries with no model answer for longer than
    /// [`PhaseOptions::retry_before_answer_wait`] (`ts-0347-ms`).
    fn check_retry_stall(
        &self,
        entry: &Arc<Entry>,
        link: &Arc<Link>,
        retrying_before_answer: bool,
    ) {
        let limit = u64::try_from(self.shared.options.retry_before_answer_wait.as_nanos())
            .unwrap_or(u64::MAX);
        let now = self.shared.clocks.read(Clock::Uptime).nanos;
        let should_stop = {
            let mut state = locked(&entry.inner);
            if state.retry_stopping || state.stop_requested || is_settled(&state.state) {
                false
            } else if !retrying_before_answer {
                state.retry_since_ns = None;
                false
            } else {
                let since = *state.retry_since_ns.get_or_insert(now);
                if now.saturating_sub(since) >= limit {
                    state.retry_stopping = true;
                    true
                } else {
                    false
                }
            }
        };
        if !should_stop {
            return;
        }
        let refused = self.refused_hosts_of(&entry.key);
        let message = retry_before_answer_message(&refused);
        locked(&entry.inner).retry_failure = Some(message.clone());
        self.log(&format!("phase {}: {message}", entry.key));
        if let Some(feed) = &entry.feed {
            let (step, events) = {
                let mut feed = locked(feed);
                let step = feed.interrupt();
                (step, feed.take_events())
            };
            self.record_events(&entry.key, &events);
            for bytes in step.writes {
                if let Err(error) = send_unawaited(link, &bytes) {
                    self.log(&format!(
                        "phase {}: the interrupt after retrying was not sent: {error}",
                        entry.key
                    ));
                }
            }
        }
        if let Err(error) = link.send(&DaemonMessage::CloseStdin {}) {
            self.log(&format!(
                "phase {}: stdin was not closed after retrying: {error}",
                entry.key
            ));
        }
        self.stop_child_tree(entry, "stalled child");
    }

    /// The hosts refused for `key`'s run, sorted and deduplicated: from the shims' `egress.jsonl` logs and any
    /// `guard.decision` denials naming a host.
    fn refused_hosts_of(&self, key: &PhaseKey) -> Vec<String> {
        let mut refused = std::collections::BTreeSet::new();
        if let Err(error) =
            crate::egress_log::record_run_egress(&self.shared.store, &self.shared.runs_dir, &key.run)
        {
            self.log(&format!(
                "phase {key}: egress decisions were not read: {error}"
            ));
        }
        if let Ok(decisions) = self.shared.store.egress_decisions(&key.run) {
            for decision in decisions {
                if !decision.allowed && !decision.host.is_empty() {
                    refused.insert(decision.host);
                }
            }
        }
        if let Ok(decisions) = self.shared.store.guard_decisions(&key.run) {
            for decision in decisions {
                if decision.verdict == GuardVerdict::Deny
                    && let Some(host) = decision.host
                    && !host.is_empty()
                {
                    refused.insert(host);
                }
            }
        }
        refused.into_iter().collect()
    }

    /// Sends the writes a rebuilt session owes, without waiting for the shim's answers (the watcher is the thread that
    /// reads them). A write the link cannot take is owed again, with the ones after it, for the next link.
    fn send_owed(&self, entry: &Arc<Entry>, link: &Arc<Link>) {
        let Some(feed) = &entry.feed else { return };
        if is_settled(&locked(&entry.inner).state) {
            return;
        }
        let owed = locked(feed).take_owed();
        for (sent, bytes) in owed.iter().enumerate() {
            if let Err(error) = send_unawaited(link, bytes) {
                self.log(&format!(
                    "phase {}: a write the restart left owed was not sent: {error}",
                    entry.key
                ));
                locked(feed).owe_again(owed[sent..].to_vec());
                return;
            }
        }
        if !owed.is_empty() {
            self.log(&format!(
                "phase {}: wrote {} message(s) the restart left owed",
                entry.key,
                owed.len()
            ));
        }
    }

    /// Takes out of the Queue the permission items of the phase that the session no longer holds: a request still open
    /// at a turn's end was answered `cancelled` by the session, and nobody is left to answer it.
    fn drop_stale_permission_items(&self, key: &PhaseKey, pending: &[PermissionRequest]) {
        let held: Vec<String> = pending
            .iter()
            .map(|request| permission_item_id(key, &request.id))
            .collect();
        for item in self.shared.queue.list(Some(&key.run)) {
            if asks_a_person(&item)
                && item.phase.as_deref() == Some(key.phase.as_str())
                && !held.contains(&item.id)
            {
                self.shared.queue.take(&item.id);
                self.shared
                    .metrics
                    .wait_ended_for_item(&key.run, &key.phase, &item.id);
            }
        }
    }

    /// Whether a person is present for `run`: every run is, when no source says otherwise.
    fn presence_of(&self, run: &str) -> Presence {
        self.shared
            .presence_of
            .as_ref()
            .map_or(Presence::Present, |source| source(run))
    }

    /// Refuses the requests a rebuilt session still holds, when no person is present for its run: they were asked
    /// before the daemon restarted, and the run's presence says nobody is there to answer them. Each goes through
    /// [`Phases::refuse_permission`], so it is recorded where every refusal is.
    fn refuse_pending(&self, entry: &Arc<Entry>, link: &Arc<Link>) {
        let Some(feed) = &entry.feed else { return };
        if is_settled(&locked(&entry.inner).state)
            || self.presence_of(&entry.key.run) != Presence::Absent
        {
            return;
        }
        let pending = locked(feed).pending_permissions();
        for request in &pending {
            self.refuse_permission(entry, link, request);
        }
    }

    /// Answers a request that would ask a person who is not there (ts-0251-fc): a deny with the message of
    /// [`refusal_message`], no Queue item and no wait. The agent's turn goes on. The request and the refusal are on the
    /// run's events, the refusal as the daemon's own answer ([`ActorKind::Workflow`]), not a person's. The write goes
    /// out without waiting for the shim, as every write of the watcher does. [`Phases::record_refusal`] writes it.
    fn refuse_permission(&self, entry: &Arc<Entry>, link: &Arc<Link>, request: &PermissionRequest) {
        self.deny_given(
            entry,
            link,
            request,
            refusal_message(request),
            RULE_NO_PERSON_PRESENT,
        );
    }

    /// Evaluates a file tool's request against a single [`ReadGuard`] snapshot so there is no gap between denying
    /// forbidden paths and auto-allowing exact sent chat attachments (`ts-0548-at`).
    fn check_read(&self, key: &PhaseKey, request: &PermissionRequest) -> ReadCheck {
        if !read_guard::is_file_tool(request) {
            return ReadCheck::Pass;
        }
        let Some(guard) = self.shared.read_guard_of.as_ref().and_then(|source| source(key)) else {
            return ReadCheck::Pass;
        };
        if guard.holds(request) {
            ReadCheck::Denied
        } else if guard.allows_exact_attachment(request) {
            ReadCheck::AllowAttachment
        } else {
            ReadCheck::Pass
        }
    }

    /// Answers a plain `Read` of an exact allowlisted chat attachment (`ts-0548-at`): an allow the daemon gives, with
    /// no Queue item and no wait, recorded as the daemon's own `allow` (`ActorKind::Workflow`) and a `guard.decision`
    /// of layer `harness`, rule [`RULE_ATTACHMENT_ALLOW`], and scope `once`.
    fn allow_attachment(
        &self,
        entry: &Arc<Entry>,
        link: &Arc<Link>,
        request: &PermissionRequest,
    ) {
        let Some(feed) = &entry.feed else { return };
        let (step, events) = {
            let mut feed = locked(feed);
            let step = feed.answer(&request.id, PermissionReply::Allow {});
            (step, feed.take_events())
        };
        self.record_events(&entry.key, &events);
        if step.writes.is_empty() {
            return;
        }
        for bytes in &step.writes {
            if let Err(error) = send_unawaited(link, bytes) {
                self.log(&format!(
                    "phase {}: the allow of a chat attachment was not sent: {error}",
                    entry.key
                ));
            }
        }
        self.record_given(
            &entry.key,
            request,
            PermissionAnswer::Allow,
            Decision {
                layer: GuardLayer::Harness,
                verdict: GuardVerdict::Allow,
                rule: Some(RULE_ATTACHMENT_ALLOW.to_string()),
                scope: GuardScope::Once,
                actor: ActorKind::Workflow,
                program: None,
                host: None,
            },
        );
        self.log(&format!(
            "phase {}: allowed Read of a sent chat attachment",
            entry.key
        ));
    }

    /// Answers a request of a file tool for a path the run may not read (ts-0265-kd): a deny with the message of
    /// [`read_deny_message`], no Queue item and no wait, written as a refusal is ([`Phases::deny_given`]).
    fn refuse_read(&self, entry: &Arc<Entry>, link: &Arc<Link>, request: &PermissionRequest) {
        self.deny_given(
            entry,
            link,
            request,
            read_deny_message(request),
            RULE_READ_DENY,
        );
    }

    /// The deny the daemon gives for the rule `rule`, with `message` for the agent. [`Phases::record_refusal`] writes
    /// it.
    fn deny_given(
        &self,
        entry: &Arc<Entry>,
        link: &Arc<Link>,
        request: &PermissionRequest,
        message: String,
        rule: &str,
    ) {
        let Some(feed) = &entry.feed else { return };
        let reply = PermissionReply::Deny {
            message: Some(message),
        };
        let (step, events) = {
            let mut feed = locked(feed);
            let step = feed.answer(&request.id, reply);
            (step, feed.take_events())
        };
        self.record_events(&entry.key, &events);
        if step.writes.is_empty() {
            return;
        }
        for bytes in &step.writes {
            if let Err(error) = send_unawaited(link, bytes) {
                self.log(&format!(
                    "phase {}: the refusal of a request was not sent: {error}",
                    entry.key
                ));
            }
        }
        self.record_refusal(&entry.key, request, rule);
    }

    /// The refusal as the run's events: the request, a `deny` the daemon gave, and the `guard.decision` of layer
    /// `harness`, naming the `rule`. A refused host request names the host in its decision.
    fn record_refusal(&self, key: &PhaseKey, request: &PermissionRequest, rule: &str) {
        let tool = request.tool.clone().unwrap_or_default();
        self.record_given(
            key,
            request,
            PermissionAnswer::Deny,
            Decision {
                layer: GuardLayer::Harness,
                verdict: GuardVerdict::Deny,
                rule: Some(rule.to_string()),
                scope: GuardScope::Once,
                actor: ActorKind::Workflow,
                program: None,
                host: request.network_host(),
            },
        );
        self.log(&format!(
            "phase {key}: refused {} (rule {rule})",
            if tool.is_empty() { "a tool" } else { &tool }
        ));
    }

    /// Answers a request for a host the run holds for the phase's role: an allow the daemon gives, with no Queue item
    /// and no wait (ts-0253-et). It is written like a refusal is: the request, the daemon's own `allow`, and a
    /// `guard.decision` of layer `harness` and scope `run`.
    fn allow_held(
        &self,
        entry: &Arc<Entry>,
        link: &Arc<Link>,
        request: &PermissionRequest,
        host: &str,
    ) {
        let Some(feed) = &entry.feed else { return };
        let (step, events) = {
            let mut feed = locked(feed);
            let step = feed.answer(&request.id, PermissionReply::Allow {});
            (step, feed.take_events())
        };
        self.record_events(&entry.key, &events);
        if step.writes.is_empty() {
            return;
        }
        for bytes in &step.writes {
            if let Err(error) = send_unawaited(link, bytes) {
                self.log(&format!(
                    "phase {}: the allow of a held host was not sent: {error}",
                    entry.key
                ));
            }
        }
        self.record_given(
            &entry.key,
            request,
            PermissionAnswer::Allow,
            Decision {
                layer: GuardLayer::Harness,
                verdict: GuardVerdict::Allow,
                rule: None,
                scope: GuardScope::Run,
                actor: ActorKind::Workflow,
                program: None,
                host: Some(host.to_string()),
            },
        );
        self.log(&format!(
            "phase {}: allowed {host}, which the run holds",
            entry.key
        ));
    }

    /// The events of an answer the daemon gave and no person did: the request, the answer as the daemon's own
    /// ([`ActorKind::Workflow`]), and the `decision`. This is the one place such an answer is written.
    fn record_given(
        &self,
        key: &PhaseKey,
        request: &PermissionRequest,
        answer: PermissionAnswer,
        decision: Decision,
    ) {
        let tool = request.tool.clone().unwrap_or_default();
        let actor = |kind| Actor {
            kind,
            run: Some(key.run.clone()),
            phase: Some(key.phase.clone()),
        };
        let written = self
            .append_event(
                actor(ActorKind::Agent),
                EventBody::PermissionRequested {
                    run: key.run.clone(),
                    phase: key.phase.clone(),
                    request: request.id.clone(),
                    tool: tool.clone(),
                },
            )
            .and_then(|()| {
                self.append_event(
                    actor(ActorKind::Workflow),
                    EventBody::PermissionAnswered {
                        run: key.run.clone(),
                        phase: key.phase.clone(),
                        request: request.id.clone(),
                        answer,
                    },
                )
            });
        if let Err(error) = written {
            self.log(&format!(
                "phase {key}: the answer to a request was not recorded: {error}"
            ));
        }
        self.record_decision(key, &request.tool_call_id, decision);
    }

    /// The events of a card the daemon answered `allow` because the run now holds its host: the answer as the daemon's
    /// own ([`ActorKind::Workflow`]) and the `decision`. The request was recorded when it was asked.
    fn record_settled(&self, key: &PhaseKey, request: &PermissionRequest, host: &str) {
        let written = self.append_event(
            Actor {
                kind: ActorKind::Workflow,
                run: Some(key.run.clone()),
                phase: Some(key.phase.clone()),
            },
            EventBody::PermissionAnswered {
                run: key.run.clone(),
                phase: key.phase.clone(),
                request: request.id.clone(),
                answer: PermissionAnswer::Allow,
            },
        );
        if let Err(error) = written {
            self.log(&format!(
                "phase {key}: the answer to a request was not recorded: {error}"
            ));
        }
        self.record_decision(
            key,
            &request.tool_call_id,
            Decision {
                layer: GuardLayer::Harness,
                verdict: GuardVerdict::Allow,
                rule: None,
                scope: GuardScope::Run,
                actor: ActorKind::Workflow,
                program: None,
                host: Some(host.to_string()),
            },
        );
        self.log(&format!(
            "phase {key}: allowed {host}, which the run holds now"
        ));
    }

    /// Puts a permission request the agent asked to the person: a Queue item, and the event.
    fn ask_permission(&self, key: &PhaseKey, request: &PermissionRequest) {
        self.shared.queue.push(request_item(
            key,
            request,
            &self.host_facts_of(key),
            self.now_ms(),
        ));
        // The wait is from the item's push to its answer.
        self.shared.metrics.wait_started(
            &key.run,
            &key.phase,
            WaitKind::Permission,
            Some(&permission_item_id(key, &request.id)),
        );
        let written = self.append_event(
            Actor {
                kind: ActorKind::Agent,
                run: Some(key.run.clone()),
                phase: Some(key.phase.clone()),
            },
            EventBody::PermissionRequested {
                run: key.run.clone(),
                phase: key.phase.clone(),
                request: request.id.clone(),
                tool: request.tool.clone().unwrap_or_default(),
            },
        );
        if let Err(error) = written {
            self.log(&format!(
                "phase {key}: the permission request was not recorded: {error}"
            ));
        }
        self.log(&format!(
            "phase {key}: asks permission ({})",
            request.tool.as_deref().unwrap_or("a tool")
        ));
    }

    /// The request `request_id` of the phase's session, while it waits for an answer. A request the phase does not hold
    /// (answered already, or from before a restart that could not rebuild the session) is refused with its reason.
    fn pending_request(
        &self,
        key: &PhaseKey,
        request_id: &str,
    ) -> Result<PermissionRequest, String> {
        let entry = self
            .entry(key)
            .ok_or_else(|| format!("the daemon has no phase {key}"))?;
        let feed = entry
            .feed
            .as_ref()
            .ok_or_else(|| format!("phase {key} has no session to answer"))?;
        locked(feed)
            .pending_permissions()
            .into_iter()
            .find(|request| request.id == request_id)
            .ok_or_else(|| {
                format!("phase {key} holds no request {request_id:?}: it was answered already")
            })
    }

    /// Writes `reply` to the session for `request`, which the child gets by the shim (it journals the write first), and
    /// takes the request's Queue item out. Both ways of answering a person's card go through here.
    fn deliver(
        &self,
        key: &PhaseKey,
        request: &PermissionRequest,
        reply: PermissionReply,
    ) -> Result<(), String> {
        let entry = self
            .entry(key)
            .ok_or_else(|| format!("the daemon has no phase {key}"))?;
        let feed = entry
            .feed
            .as_ref()
            .ok_or_else(|| format!("phase {key} has no session to answer"))?;
        let (step, events) = {
            let mut feed = locked(feed);
            let step = feed.answer(&request.id, reply);
            (step, feed.take_events())
        };
        self.record_events(key, &events);
        if step.writes.is_empty() {
            return Err(format!(
                "phase {key} holds no request {:?}: it was answered already",
                request.id
            ));
        }
        for bytes in step.writes {
            self.write(key, &String::from_utf8_lossy(&bytes))
                .map_err(|error| format!("the answer was not sent: {error}"))?;
        }
        let item = permission_item_id(key, &request.id);
        self.shared.queue.take(&item);
        self.shared
            .metrics
            .wait_ended_for_item(&key.run, &key.phase, &item);
        Ok(())
    }

    /// The `permission.answered` event of a person's answer.
    fn record_person_answer(&self, key: &PhaseKey, request_id: &str, answer: PermissionAnswer) {
        let written = self.append_event(
            Actor {
                kind: ActorKind::Person,
                run: Some(key.run.clone()),
                phase: Some(key.phase.clone()),
            },
            EventBody::PermissionAnswered {
                run: key.run.clone(),
                phase: key.phase.clone(),
                request: request_id.to_string(),
                answer,
            },
        );
        if let Err(error) = written {
            self.log(&format!(
                "phase {key}: the permission answer was not recorded: {error}"
            ));
        }
    }

    /// Answers a permission request the phase's agent asked, and takes its Queue item out. The answer is written to the
    /// child by the shim, which journals it first. A request the phase does not hold (answered already, or from before
    /// a restart that could not rebuild the session) is refused with its reason.
    pub fn answer_permission(
        &self,
        key: &PhaseKey,
        request_id: &str,
        reply: PermissionReply,
    ) -> Result<(), String> {
        let request = self.pending_request(key, request_id)?;
        let answer = match &reply {
            PermissionReply::Allow {} => PermissionAnswer::Allow,
            PermissionReply::Deny { .. } => PermissionAnswer::Deny,
            PermissionReply::Cancel {} => PermissionAnswer::Cancel,
        };
        self.deliver(key, &request, reply)?;
        self.record_person_answer(key, request_id, answer);
        // A cancel is a deny: the agent is told no either way.
        let verdict = match answer {
            PermissionAnswer::Allow => GuardVerdict::Allow,
            PermissionAnswer::Deny | PermissionAnswer::Cancel => GuardVerdict::Deny,
        };
        self.record_decision(
            key,
            &request.tool_call_id,
            Decision {
                layer: GuardLayer::Person,
                verdict,
                rule: None,
                scope: GuardScope::Once,
                actor: ActorKind::Person,
                program: None,
                host: None,
            },
        );
        Ok(())
    }

    /// Answers a request for a host (ts-0253-et). Allow for this run holds the host for the role of the phase until the
    /// run ends or a person revokes it; Allow for this phase and Deny hold nothing. A git host is allowed for the phase
    /// only: Allow for this run is refused for it here, whatever the client sent. Nothing is written for Claude to
    /// read: the daemon holds the allow ([`HeldHosts`]), and tells Claude `allow` once for each request.
    pub fn answer_host(
        &self,
        key: &PhaseKey,
        request_id: &str,
        reply: HostReply,
    ) -> Result<(), String> {
        let request = self.pending_request(key, request_id)?;
        let host = request
            .network_host()
            .ok_or_else(|| format!("request {request_id:?} of phase {key} asks for no host"))?;
        let facts = self.host_facts_of(key);
        let (reply, verdict, scope) = match reply {
            HostReply::AllowRun {} if is_git_host(&host, &facts.git_hosts) => {
                return Err(format!(
                    "{host} serves git, so it can be allowed for this phase only. Allow it for this phase, or deny it."
                ));
            }
            HostReply::AllowRun {} => (
                PermissionReply::Allow {},
                GuardVerdict::Allow,
                GuardScope::Run,
            ),
            HostReply::AllowPhase {} => (
                PermissionReply::Allow {},
                GuardVerdict::Allow,
                GuardScope::Phase,
            ),
            HostReply::Deny { message } => (
                PermissionReply::Deny { message },
                GuardVerdict::Deny,
                GuardScope::Once,
            ),
        };
        // The hold comes before the answer: Claude may ask for the host again as soon as it has the allow.
        let already = self.is_held(key, &host);
        if scope == GuardScope::Run {
            locked(&self.shared.held).hold(&key.run, &host, &facts.role, &key.phase, self.now_ms());
        }
        if let Err(error) = self.deliver(key, &request, reply) {
            if scope == GuardScope::Run && !already {
                locked(&self.shared.held).release(&key.run, &host, &facts.role);
            }
            return Err(error);
        }
        let answer = match verdict {
            GuardVerdict::Allow => PermissionAnswer::Allow,
            _ => PermissionAnswer::Deny,
        };
        self.record_person_answer(key, request_id, answer);
        self.record_decision(
            key,
            &request.tool_call_id,
            Decision {
                layer: GuardLayer::Person,
                verdict,
                rule: None,
                scope,
                actor: ActorKind::Person,
                program: None,
                host: Some(host.clone()),
            },
        );
        if scope == GuardScope::Run {
            self.settle_open_hosts(key, &host, &facts.role);
        }
        Ok(())
    }

    /// Answers `allow` to the cards still open in the run for `host` and `role`, once Allow for this run is given
    /// (ts-0254-dc): the run holds the host now, so no card asks for it. Each is answered as a held host is, by the
    /// daemon: a `harness` decision with scope `run`. The card the person answered is out of the Queue by now.
    fn settle_open_hosts(&self, key: &PhaseKey, host: &str, role: &str) {
        for item in self.shared.queue.list(Some(&key.run)) {
            let open = item.kind == QueueKind::NetworkHost
                && item
                    .host
                    .as_ref()
                    .is_some_and(|ask| ask.host == host && ask.role == role);
            let (Some(phase), Some(request)) = (item.phase.as_deref(), item.permission.as_ref())
            else {
                continue;
            };
            if !open {
                continue;
            }
            let Ok(other) = PhaseKey::new(&key.run, phase) else {
                continue;
            };
            let Ok(request) = self.pending_request(&other, &request.id) else {
                continue;
            };
            if let Err(error) = self.deliver(&other, &request, PermissionReply::Allow {}) {
                self.log(&format!(
                    "phase {other}: the allow of a held host was not sent: {error}"
                ));
                continue;
            }
            self.record_settled(&other, &request, host);
        }
    }

    /// Ends the allow of `host` for the run (`run.revoke_host`): a `guard.decision` with verdict `deny` and scope
    /// `run`, by the person, in the phase that got the allow. The next phase of the run asks again. Claude keeps what
    /// it was told inside the phase it is in. A run that has ended holds nothing, and a host that was never allowed is
    /// refused, each with its own message.
    pub fn revoke_host(&self, run: &str, host: &str) -> Result<(), String> {
        let host = host.to_lowercase();
        let phase = locked(&self.shared.held).phase_of(run, &host);
        let Some(phase) = phase else {
            return Err(
                if self
                    .recorded_run_state(run)
                    .is_some_and(|state| is_over(&state))
                {
                    format!("Run {run} has ended, and its allowed hosts ended with it.")
                } else {
                    format!("Run {run} holds no allow for {host}.")
                },
            );
        };
        let key = PhaseKey::new(run, &phase).map_err(|error| error.to_string())?;
        self.append_event(
            Actor {
                kind: ActorKind::Person,
                run: Some(run.to_string()),
                phase: Some(phase.clone()),
            },
            EventBody::GuardDecision {
                run: run.to_string(),
                phase,
                tool_call_id: String::new(),
                layer: GuardLayer::Person,
                verdict: GuardVerdict::Deny,
                rule: None,
                scope: GuardScope::Run,
                actor: ActorKind::Person,
                program: None,
                host: Some(host.clone()),
            },
        )
        .map_err(|error| format!("the revoke was not recorded: {error}"))?;
        // The event ended the hold when it was appended; this is for a phase that is not known to the table.
        locked(&self.shared.held).revoke(run, &host);
        self.log(&format!("phase {key}: the allow of {host} was revoked"));
        Ok(())
    }

    /// What `run` holds: the hosts a person allowed for it, and the role each is allowed for.
    pub fn held_hosts(&self, run: &str) -> Vec<HeldHost> {
        locked(&self.shared.held).of_run(run)
    }

    /// What `run` holds with the time each allow was given, for `run.record`.
    pub fn held_hosts_since(&self, run: &str) -> Vec<(HeldHost, u64)> {
        locked(&self.shared.held).of_run_since(run)
    }

    /// Whether `run` holds `host` for the role of the phase `key`.
    fn is_held(&self, key: &PhaseKey, host: &str) -> bool {
        let role = self.host_facts_of(key).role;
        locked(&self.shared.held).is_held(&key.run, host, &role)
    }

    /// The role and the git hosts of a phase, from the source the daemon was given.
    fn host_facts_of(&self, key: &PhaseKey) -> HostFacts {
        facts_of(self.shared.host_facts.as_ref(), key)
    }

    /// Sends the phase's session a user turn and writes what it answers to the child, waiting for the shim's answer to
    /// each write. The first turn of an agent phase is sent this way, once the phase is started.
    pub fn send_turn(&self, key: &PhaseKey, text: &str) -> Result<(), LinkError> {
        let entry = self
            .entry(key)
            .ok_or_else(|| LinkError::NoLink(key.clone()))?;
        let feed = entry
            .feed
            .as_ref()
            .ok_or_else(|| LinkError::NoLink(key.clone()))?;
        self.shared.metrics.turn_started(&key.run, &key.phase);
        let (step, events) = {
            let mut feed = locked(feed);
            let step = feed.send_turn(text);
            (step, feed.take_events())
        };
        self.record_events(key, &events);
        for bytes in step.writes {
            self.write(key, &String::from_utf8_lossy(&bytes))?;
        }
        Ok(())
    }

    /// Asks the agent of a running phase to pause once its current step has ended ([`AgentFeed::ask_pause`]). A phase
    /// with no agent runs to its end, and the run is held after it.
    pub fn ask_pause(&self, key: &PhaseKey) {
        let Some(entry) = self.entry(key) else {
            return;
        };
        let Some(feed) = &entry.feed else { return };
        let (writes, events) = {
            let mut feed = locked(feed);
            (feed.ask_pause(), feed.take_events())
        };
        self.record_events(key, &events);
        for bytes in writes {
            if let Err(error) = self.write(key, &String::from_utf8_lossy(&bytes)) {
                self.log(&format!("phase {key}: its pause was not sent: {error}"));
            }
        }
    }

    /// Writes a person's message to the agent of a running phase (`run.intervene`), in the session it is in. The agent
    /// takes it up after the tool call that runs, or as a turn of its own when it is finishing (`sp-0014-mt`). `Err`
    /// says in words why it was not sent.
    pub fn send_note(&self, key: &PhaseKey, text: &str) -> Result<(), String> {
        let over = || format!("phase {key} is over, so its agent reads no more messages");
        let entry = self
            .entry(key)
            .ok_or_else(|| format!("there is no phase {key}"))?;
        if !matches!(locked(&entry.inner).state, PhaseState::Running {}) {
            return Err(over());
        }
        let feed = entry
            .feed
            .as_ref()
            .ok_or_else(|| format!("phase {key} has no agent to message"))?;
        let (step, events) = {
            let mut feed = locked(feed);
            let step = feed.send_note(text).ok_or_else(over)?;
            (step, feed.take_events())
        };
        self.record_events(key, &events);
        if step.writes.is_empty() {
            return Err(format!(
                "the agent of phase {key} takes no message while it works"
            ));
        }
        for bytes in step.writes {
            self.write(key, &String::from_utf8_lossy(&bytes))
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// The phase's shim is gone. A record on disk ends the phase as it says; none makes it `lost`, whatever the agent
    /// reported (0.2), and a child that still runs is stopped. A phase that never ran fails. Returns whether the
    /// phase reached a final state now.
    fn settle_gone(&self, entry: &Arc<Entry>) -> bool {
        if locked(&entry.inner).take_over_pending {
            return false;
        }
        if is_settled(&locked(&entry.inner).state) {
            return false;
        }
        match read_exit_json(&entry.dir) {
            ExitJson::Record(record) => return self.settle_with_exit(entry, record).changed,
            ExitJson::Damaged(reason) => {
                let moved = move_damaged_exit(&entry.dir, self.now_ms());
                self.log(&format!(
                    "phase {}: exit.json is damaged ({reason}); {}",
                    entry.key,
                    match moved {
                        Ok(path) => format!("it was moved to {}", path.display()),
                        Err(error) => format!("it could not be moved aside: {error}"),
                    }
                ));
            }
            ExitJson::Missing => {}
        }
        let to = if matches!(locked(&entry.inner).state, PhaseState::Pending {}) {
            PhaseState::Failed { cause: None }
        } else {
            // No record and no `result` on a full volume is `failed` with cause `disk`: the record could not be
            // written. Anything else is lost (0.2, Durability).
            phase_ending(&PhaseEnding {
                exit_recorded: false,
                result_seen: false,
                volume_full: self.volume_full(entry),
            })
        };
        let lost = matches!(to, PhaseState::Lost {});
        let changed = match self.advance(entry, to, None) {
            Ok(advanced) => advanced.changed,
            Err(error) => {
                self.log(&format!("phase {}: {error}", entry.key));
                false
            }
        };
        if changed && lost {
            self.log(&format!(
                "phase {} is lost: its shim ended without writing exit.json",
                entry.key
            ));
            self.stop_lost_child(entry);
        }
        changed
    }

    /// Stops what a lost phase's child left running, in the order of [`crate::stop::ORDER`] and over the child's whole
    /// tree, on a thread of its own: the grace is seconds, and the watcher or the adoption that noticed must go on.
    /// The roots are the child by `child.json` (its pid and start time, so a reused pid is never signalled). The
    /// marker scan runs only when no other phase of the run is live, because it would reach that phase too.
    fn stop_lost_child(&self, entry: &Arc<Entry>) {
        self.stop_child_tree(entry, "lost child");
    }

    fn stop_child_tree(&self, entry: &Arc<Entry>, what: &'static str) {
        let Some(identity) = read_identity(&entry.dir.join(shim_files::CHILD)) else {
            return;
        };
        let other_phase_live = locked(&self.shared.table).values().any(|other| {
            other.key.run == entry.key.run
                && other.key != entry.key
                && !is_final(&locked(&other.inner).state)
        });
        let mut request = StopRequest::new(entry.key.run.clone());
        request.roots = vec![Root {
            pid: identity.pid,
            started_us: identity.started_unix_us,
        }];
        request.by_marker = !other_phase_live;
        request.run_start_us = self.run_start_us(&entry.key.run);
        request.grace = self.shared.options.lost_grace;
        request.poll = self.shared.options.poll;
        request.detached = self.detached_of(&entry.key.run).unwrap_or_default();
        let phases = self.clone();
        let key = entry.key.clone();
        let spawned = thread::Builder::new()
            .name(format!("collide-stop-{key}"))
            .spawn(move || {
                match stop_tree(
                    phases.shared.processes.as_ref(),
                    &request,
                    phases.cleanup_hook(),
                ) {
                    Ok(report) => phases.log(&format!(
                        "phase {key}: the stop of its {what} signalled {} process(es), killed {}, and left {} alive",
                        report.signalled.len(),
                        report.killed.len(),
                        report.survivors.len()
                    )),
                    Err(error) => phases.log(&format!(
                        "phase {key}: its {what} could not be stopped: {error}"
                    )),
                }
            });
        match spawned {
            Ok(handle) => locked(&self.shared.stoppers).push(handle),
            Err(error) => self.log(&format!(
                "phase {}: the thread that stops its {what} could not start: {error}",
                entry.key
            )),
        }
    }

    fn cleanup_hook(&self) -> Option<&dyn Cleanup> {
        self.shared
            .cleanup
            .as_ref()
            .map(|hook| hook.as_ref() as &dyn Cleanup)
    }

    /// The records the run's hooks made of what they detached.
    fn detached_of(&self, run: &str) -> io::Result<Vec<crate::stop::Detached>> {
        read_detached(&self.shared.runs_dir.join(run))
    }

    /// When the run began, for the scan, in microseconds since the epoch: the time of the run's first `run.transition`
    /// event, which is the run's record (ts-0059 decision 5). A run with no such event (one started with
    /// [`Phases::start_phase`] alone) falls back to the earliest `spec.json` of its phases. A process older than this
    /// cannot be the run's.
    pub fn run_start_us(&self, run: &str) -> Option<u64> {
        if let Ok(events) = self.shared.store.events_since(0) {
            let first = events.iter().find_map(|event| match &event.body {
                EventBody::RunTransition { run: named, .. } if named == run => Some(event.wall_ms),
                _ => None,
            });
            if let Some(wall_ms) = first {
                return wall_ms.checked_mul(1000);
            }
        }
        let entries: Vec<Arc<Entry>> = locked(&self.shared.table)
            .values()
            .filter(|e| e.key.run == run)
            .cloned()
            .collect();
        entries
            .iter()
            .filter_map(|e| {
                let modified = fs::metadata(e.dir.join(shim_files::SPEC))
                    .ok()?
                    .modified()
                    .ok()?;
                let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
                u64::try_from(since.as_micros()).ok()
            })
            .min()
    }

    // ---- stopping a run --------------------------------------------------------------------------------------

    /// Stops a run: every phase of it that is not final is marked, so that its exit settles it `stopped`; then the
    /// tree is found and stopped in the order of [`crate::stop::ORDER`] ([`stop_tree`]), with the run's id as the
    /// marker and each phase's child (by `child.json`) as a root; and each marked phase is waited for until it
    /// settles. `grace` is the time between SIGTERM and SIGKILL ([`crate::stop::DEFAULT_GRACE`] when `None`). It blocks
    /// for as long as that, so a caller serves it on a thread of its own.
    ///
    /// A run the daemon does not know is an error and nothing is signalled. A run whose phases are all final is
    /// swept too: what a finished run left running is what a stop is for.
    pub fn stop_run(&self, run: &str, grace: Option<Duration>) -> Result<StopReport, StopRunError> {
        self.stop_run_with(run, grace, Vec::new())
    }

    /// [`Phases::stop_run`] with more roots than the phases' own children: what runs for the run outside a phase.
    pub(crate) fn stop_run_with(
        &self,
        run: &str,
        grace: Option<Duration>,
        roots: Vec<Root>,
    ) -> Result<StopReport, StopRunError> {
        check_name("run", run).map_err(StopRunError::Name)?;
        let entries: Vec<Arc<Entry>> = locked(&self.shared.table)
            .values()
            .filter(|e| e.key.run == run)
            .cloned()
            .collect();
        if entries.is_empty() {
            return Err(StopRunError::Unknown(run.to_string()));
        }
        let mut request = StopRequest::new(run);
        request.run_start_us = self.run_start_us(run);
        request.poll = self.shared.options.poll;
        request.roots = roots;
        if let Some(grace) = grace {
            request.grace = grace;
        }
        let mut problems = Vec::new();
        match self.detached_of(run) {
            Ok(detached) => request.detached = detached,
            Err(error) => problems.push(format!("the record of detached processes: {error}")),
        }
        let mut marked = Vec::new();
        let mut paused = Vec::new();
        for entry in &entries {
            {
                let mut state = locked(&entry.inner);
                if matches!(state.state, PhaseState::Paused { .. }) {
                    // A paused phase has no child: stopping it is recording that it stopped.
                    paused.push(entry.clone());
                } else if !is_final(&state.state) {
                    state.stop_requested = true;
                    marked.push(entry.clone());
                }
            }
            if let Some(identity) = read_identity(&entry.dir.join(shim_files::CHILD)) {
                request.roots.push(Root {
                    pid: identity.pid,
                    started_us: identity.started_unix_us,
                });
            }
        }
        self.log(&format!(
            "run {run}: stopping {} phase(s), grace {} s",
            marked.len() + paused.len(),
            request.grace.as_secs_f64()
        ));
        for entry in &paused {
            match self.advance(entry, PhaseState::Stopped {}, None) {
                Ok(advanced) if advanced.changed => self.ended(entry),
                Ok(_) => {}
                Err(error) => problems.push(format!("phase {}: {error}", entry.key)),
            }
        }
        self.interrupt_then_close(&marked);
        let mut report = stop_tree(
            self.shared.processes.as_ref(),
            &request,
            self.cleanup_hook(),
        )
        .map_err(StopRunError::Refused)?;
        let until = Instant::now() + STOP_SETTLE_WAIT;
        for entry in &marked {
            while !is_final(&locked(&entry.inner).state) && Instant::now() < until {
                thread::sleep(self.shared.options.poll);
            }
            if !is_final(&locked(&entry.inner).state) {
                problems.push(format!("phase {} did not settle", entry.key));
            }
        }
        report.problems.extend(problems);
        self.log(&format!(
            "run {run}: stopped; {} signalled, {} killed, {} left alive",
            report.signalled.len(),
            report.killed.len(),
            report.survivors.len()
        ));
        Ok(report)
    }

    /// The first two steps of a stop, for the agent phases among `marked` (0.5): an `interrupt` control request, and
    /// when the phase has not ended after [`PhaseOptions::interrupt_wait`], the agent's stdin closed. An agent that
    /// ends its turn on the interrupt closes its own stdin through the feed and exits, and the stop signals nothing.
    /// A phase with no session goes straight to the signals.
    fn interrupt_then_close(&self, marked: &[Arc<Entry>]) {
        let agents: Vec<&Arc<Entry>> = marked.iter().filter(|e| e.feed.is_some()).collect();
        for entry in &agents {
            let Some(feed) = &entry.feed else { continue };
            let (step, events) = {
                let mut feed = locked(feed);
                let step = feed.interrupt();
                (step, feed.take_events())
            };
            self.record_events(&entry.key, &events);
            for bytes in step.writes {
                if let Err(error) = self.write(&entry.key, &String::from_utf8_lossy(&bytes)) {
                    self.log(&format!(
                        "phase {}: the interrupt was not sent: {error}",
                        entry.key
                    ));
                }
            }
        }
        self.wait_until_stopped(&agents, self.shared.options.interrupt_wait);
        let open: Vec<&Arc<Entry>> = agents
            .into_iter()
            .filter(|e| !entry_stopped(e))
            .collect();
        for entry in &open {
            if let Err(error) = self.close_stdin(&entry.key) {
                self.log(&format!(
                    "phase {}: stdin was not closed: {error}",
                    entry.key
                ));
            }
        }
        self.wait_until_stopped(&open, self.shared.options.close_wait);
    }

    /// Waits until every entry has stopped (final, or for a take-over switch, its shim exited/acknowledged/gone),
    /// or `wait` has passed on the uptime clock.
    fn wait_until_stopped(&self, entries: &[&Arc<Entry>], wait: Duration) {
        let started = self.shared.clocks.read(Clock::Uptime).nanos;
        let limit = u64::try_from(wait.as_nanos()).unwrap_or(u64::MAX);
        while entries.iter().any(|e| !entry_stopped(e)) {
            let waited = self
                .shared
                .clocks
                .read(Clock::Uptime)
                .nanos
                .saturating_sub(started);
            if waited >= limit {
                return;
            }
            thread::sleep(self.shared.options.poll);
        }
    }

    /// The run's state as its phases give it, until the run machine is the daemon's (Stage 4): `running` while a
    /// phase is not final; else `stopped` if a phase was stopped, `failed` if one failed or was lost, and `ended`
    /// otherwise. `None` for a run with no phases.
    pub fn run_state(&self, run: &str) -> Option<RunState> {
        let states: Vec<PhaseState> = locked(&self.shared.table)
            .values()
            .filter(|e| e.key.run == run)
            .map(|e| locked(&e.inner).state.clone())
            .collect();
        if states.is_empty() {
            // A run that has not started a phase (paused for disk before it did) has only its own record.
            return self.recorded_run_state(run);
        }
        // A run whose live phases are all paused is paused, for the first cause given.
        let pause = states.iter().find_map(|state| match state {
            PhaseState::Paused { cause } => Some(*cause),
            _ => None,
        });
        let running = states
            .iter()
            .any(|s| !is_final(s) && !matches!(s, PhaseState::Paused { .. }));
        Some(if running {
            RunState::Running {}
        } else if let Some(cause) = pause {
            RunState::Paused { cause }
        } else if states.iter().any(|s| matches!(s, PhaseState::Stopped {})) {
            RunState::Stopped {}
        } else if states
            .iter()
            .any(|s| matches!(s, PhaseState::Failed { .. } | PhaseState::Lost {}))
        {
            RunState::Failed {}
        } else {
            RunState::Ended {
                outcome: NonEmpty::new("every phase ended").expect("the text is not empty"),
            }
        })
    }

    /// The run's state for a reader that wants the run's record: [`Phases::run_state`], except that a run whose phases are
    /// all final is `running` until the run's own end is recorded. The record (the report, the metrics) is whole by then,
    /// and a reader that stops at the first `ended` would read it a moment too early.
    pub fn settled_run_state(&self, run: &str) -> Option<RunState> {
        let state = self.run_state(run)?;
        if matches!(
            state,
            RunState::Ended { .. } | RunState::Failed {} | RunState::Stopped {}
        ) {
            return Some(
                self.recorded_run_state(run)
                    .filter(|recorded| {
                        matches!(
                            recorded,
                            RunState::Ended { .. } | RunState::Failed {} | RunState::Stopped {}
                        )
                    })
                    .unwrap_or(RunState::Running {}),
            );
        }
        Some(state)
    }

    /// The `to` of the run's last `run.transition` event.
    fn recorded_run_state(&self, run: &str) -> Option<RunState> {
        self.shared.store.run_state(run).ok().flatten()
    }

    // ---- health ----------------------------------------------------------------------------------------------

    fn mark_unresponsive(&self, entry: &Arc<Entry>) {
        let mut state = locked(&entry.inner);
        if state.health == Health::Responsive {
            state.health = Health::Unresponsive {
                since_ms: self.now_ms(),
            };
            self.log(&format!("the shim of phase {} is not answering", entry.key));
        }
    }

    fn mark_responsive(&self, entry: &Arc<Entry>) {
        let mut state = locked(&entry.inner);
        if state.health != Health::Responsive {
            state.health = Health::Responsive;
            self.log(&format!("the shim of phase {} answers again", entry.key));
        }
    }

    /// Whether the phase's shim is known to be gone: the reaper has it, or its pid and start time name no running
    /// process. A shim whose identity is not known is not called gone here.
    fn shim_is_gone(&self, entry: &Arc<Entry>) -> bool {
        let known = {
            let state = locked(&entry.inner);
            if state.shim_gone {
                return true;
            }
            state.shim
        };
        let id = known.or_else(|| {
            let identity = read_identity(&entry.dir.join(shim_files::SHIM))?;
            let id = ShimId {
                pid: identity.pid,
                started_us: Some(identity.started_unix_us),
            };
            locked(&entry.inner).shim = Some(id);
            Some(id)
        });
        id.is_some_and(|id| !process_is_running(id.pid, id.started_us))
    }

    // ---- the watcher -----------------------------------------------------------------------------------------

    /// Starts the phase's watcher, if one is not running.
    fn watch(&self, entry: &Arc<Entry>) {
        {
            let mut state = locked(&entry.inner);
            if state.watching || self.stopping() {
                return;
            }
            state.watching = true;
        }
        let phases = self.clone();
        let watched = entry.clone();
        let started = thread::Builder::new()
            .name(format!("collide-watch-{}", entry.key))
            .spawn(move || {
                phases.watch_loop(&watched);
                locked(&watched.inner).watching = false;
            });
        match started {
            Ok(handle) => locked(&self.shared.watchers).push(handle),
            Err(error) => {
                locked(&entry.inner).watching = false;
                self.log(&format!(
                    "phase {}: its watcher thread could not start: {error}",
                    entry.key
                ));
            }
        }
    }

    /// Connects to the shim, reads what it says, and when the link goes down decides whether the shim is gone. It ends
    /// when the phase is final and the record is acknowledged, when the shim is gone, or when the daemon stops.
    fn watch_loop(&self, entry: &Arc<Entry>) {
        let options = self.shared.options;
        let socket = entry.socket();
        let mut unreachable_since: Option<Instant> = None;
        while !self.stopping() {
            let attempt = connect_shim(&socket, options.poll, options.reply_wait, |waited| {
                if self.stopping() {
                    return false;
                }
                if waited >= options.unresponsive_after {
                    self.mark_unresponsive(entry);
                }
                !self.shim_is_gone(entry)
            });
            match attempt {
                Ok(connection) => {
                    unreachable_since = None;
                    self.serve_link(entry, connection);
                    let state = locked(&entry.inner);
                    if is_settled(&state.state) && state.acknowledged {
                        return;
                    }
                }
                Err(failure) => {
                    if let Some(pid) = failure.shim_pid {
                        let mut state = locked(&entry.inner);
                        if state.shim.is_none() {
                            state.shim = Some(ShimId {
                                pid,
                                started_us: sysproc::start_time_us(pid),
                            });
                        }
                    }
                    let since = *unreachable_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= options.unresponsive_after && !self.shim_is_gone(entry) {
                        // Alive and not reachable: it is not answering.
                        if !is_final(&locked(&entry.inner).state) {
                            self.mark_unresponsive(entry);
                        }
                    }
                }
            }
            if self.stopping() {
                return;
            }
            // The link is down, or never came up. A shim that is gone settles the phase; one that is not is tried
            // again, and one that is not known to be there for `bind_wait` is called gone.
            let gone = self.shim_is_gone(entry)
                || unreachable_since.is_some_and(|since| {
                    since.elapsed() >= options.bind_wait && locked(&entry.inner).shim.is_none()
                });
            if locked(&entry.inner).take_over_pending {
                if locked(&entry.inner).acknowledged || gone {
                    return;
                }
                thread::sleep(options.poll);
                continue;
            }
            if gone {
                if self.settle_gone(entry) {
                    self.ended(entry);
                }
                return;
            }
            if is_settled(&locked(&entry.inner).state) && !entry.socket().exists() {
                return;
            }
            thread::sleep(options.poll);
        }
    }

    /// Serves one connection after the handshake: the answers to requests, the notices, and the exit record.
    fn serve_link(&self, entry: &Arc<Entry>, connection: ShimConnection) {
        let ShimConnection {
            writer,
            mut reader,
            shim_pid,
            ..
        } = connection;
        let link = Arc::new(Link {
            writer: Mutex::new(writer),
            pending: Mutex::new(VecDeque::new()),
        });
        {
            let mut state = locked(&entry.inner);
            if let Some(pid) = shim_pid
                && state.shim.is_none()
            {
                state.shim = Some(ShimId {
                    pid,
                    started_us: sysproc::start_time_us(pid),
                });
            }
            state.link = Some(link.clone());
        }
        self.mark_responsive(entry);
        // A session rebuilt from the journal may owe writes: they go before anything is read, so the agent that
        // waits for one is answered first, and a close of stdin that follows a turn's end finds nothing still owed.
        self.send_owed(entry, &link);
        self.refuse_pending(entry, &link);
        let mut stopped_since: Option<Instant> = None;
        loop {
            if self.stopping() {
                break;
            }
            match reader.read_next::<ShimMessage>() {
                Ok(Next::Message(message)) => {
                    if !self.take_message(entry, &link, message) {
                        break;
                    }
                }
                Ok(Next::Idle) => {}
                Ok(Next::Closed { .. }) => break,
                Err(error) => {
                    self.log(&format!(
                        "phase {}: the shim's link was closed: {error}",
                        entry.key
                    ));
                    break;
                }
            }
            self.pump_feed(entry, &link);
            self.refresh_health(entry, &link, &mut stopped_since);
        }
        locked(&entry.inner).link = None;
        // Whoever is still waiting for an answer is told there is none: their senders drop with the queue.
        locked(&link.pending).clear();
    }

    /// Handles one message. `false` ends the connection.
    fn take_message(&self, entry: &Arc<Entry>, link: &Arc<Link>, message: ShimMessage) -> bool {
        match message {
            ShimMessage::Hello { .. } => {}
            // A terminal is followed on a connection of its own; this one never attaches.
            ShimMessage::TerminalReplay { .. } | ShimMessage::TerminalOutput { .. } => {}
            ShimMessage::Wrote { seq } => {
                if let Some(waiting) = locked(&link.pending).pop_front() {
                    let _ = waiting.reply.send(Reply::Wrote(seq));
                }
            }
            ShimMessage::Failed { message } => {
                if let Some(notice) = message.strip_prefix(PROBLEM_PREFIX) {
                    self.log(&format!("phase {}: the shim reports: {notice}", entry.key));
                } else if let Some(waiting) = locked(&link.pending).pop_front() {
                    let _ = waiting.reply.send(Reply::Failed(message));
                } else {
                    self.log(&format!(
                        "phase {}: the shim could not do a request: {message}",
                        entry.key
                    ));
                }
            }
            ShimMessage::Exited { exit } => {
                let advanced = self.settle_with_exit(entry, exit);
                if advanced.changed {
                    self.ended(entry);
                }
                let (settled, take_over_pending) = {
                    let state = locked(&entry.inner);
                    (is_settled(&state.state), state.take_over_pending)
                };
                let recorded =
                    (settled || take_over_pending) && (advanced.durable || !advanced.changed);
                if recorded {
                    // The event is stored: the shim may stop serving the record.
                    match link.send(&DaemonMessage::AckExit {}) {
                        Ok(()) => locked(&entry.inner).acknowledged = true,
                        Err(error) => self.log(&format!(
                            "phase {}: the acknowledgement was not sent: {error}",
                            entry.key
                        )),
                    }
                }
            }
        }
        true
    }

    /// Reports the shim unresponsive or responsive from what is known: its process stopped for long enough, or a
    /// request without an answer for longer than the reply wait.
    fn refresh_health(&self, entry: &Arc<Entry>, link: &Link, stopped_since: &mut Option<Instant>) {
        let options = self.shared.options;
        let pid = locked(&entry.inner).shim.map(|s| s.pid);
        let stopped = pid.is_some_and(|pid| sysproc::is_stopped(pid) == Some(true));
        if stopped {
            stopped_since.get_or_insert_with(Instant::now);
        } else {
            *stopped_since = None;
        }
        let silent =
            stopped_since.is_some_and(|since| since.elapsed() >= options.unresponsive_after);
        let overdue = link
            .oldest_wait()
            .is_some_and(|waited| waited >= options.reply_wait);
        if silent || overdue {
            self.mark_unresponsive(entry);
        } else if !stopped {
            self.mark_responsive(entry);
        }
    }
}

/// Moves what the last attempt of a phase left in `dir` into `attempt-<n>` there, where `n` is the next number, so the
/// folder is clean for the next attempt. The attempts' own folders stay.
fn archive_attempt(dir: &Path) -> io::Result<()> {
    let taken = |name: &std::ffi::OsStr| name.to_string_lossy().starts_with(ATTEMPT_PREFIX);
    let mut next = 1;
    let mut moving = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        if taken(&item.file_name()) {
            next += 1;
        } else {
            moving.push(item.path());
        }
    }
    let target = dir.join(format!("{ATTEMPT_PREFIX}{next}"));
    fs::DirBuilder::new().mode(0o700).create(&target)?;
    for path in moving {
        if let Some(name) = path.file_name() {
            crate::os::fs::rename(&path, target.join(name))?;
        }
    }
    Ok(())
}

/// The folder of an earlier attempt of a phase, in the phase's folder: `attempt-1`, `attempt-2`.
pub const ATTEMPT_PREFIX: &str = "attempt-";

/// The id of the Queue item that holds a phase's permission request.
pub fn permission_item_id(key: &PhaseKey, request_id: &str) -> String {
    format!("{}-{}-perm-{request_id}", key.run, key.phase)
}

/// The role and the git hosts of a phase, from `source`: one role without a name and no git host but the fixed ones
/// when the daemon was given none.
fn facts_of(source: Option<&HostFactsOf>, key: &PhaseKey) -> HostFacts {
    source.map_or_else(HostFacts::default, |source| source(key))
}

/// Whether the item holds a request that a person answers: a permission request or a host's.
fn asks_a_person(item: &QueueItem) -> bool {
    matches!(item.kind, QueueKind::Permission | QueueKind::NetworkHost)
}

/// The Queue item for a request: a host's when the request is the sandbox asking for a host, a permission item for
/// any other.
fn request_item(
    key: &PhaseKey,
    request: &PermissionRequest,
    facts: &HostFacts,
    since_ms: u64,
) -> QueueItem {
    match request.network_host() {
        Some(host) => {
            let git = is_git_host(&host, &facts.git_hosts);
            let ask = HostAsk {
                host,
                role: facts.role.clone(),
                git,
            };
            host_item(key, request, ask, since_ms)
        }
        None => permission_item(key, request, since_ms),
    }
}

/// The Queue item for a request for a host (ts-0253-et). It takes one kind of answer, [`AnswerKind::Host`], which is
/// Allow for this run, Allow for this phase or Deny: there is no Allow once, and none that outlasts the run. Which of
/// the allows is offered is the card's to say (`HostAsk::git`); the daemon refuses the rest when it is answered.
pub fn host_item(
    key: &PhaseKey,
    request: &PermissionRequest,
    ask: HostAsk,
    since_ms: u64,
) -> QueueItem {
    QueueItem {
        title: format!("The run wants to reach {}", ask.host),
        kind: QueueKind::NetworkHost,
        permission: Some(request.clone()),
        host: Some(ask),
        answers: vec![AnswerKind::Host],
        ..permission_item(key, request, since_ms)
    }
}

/// The Queue item for a permission request. It takes one answer, [`AnswerKind::Permission`], which is allow or deny:
/// there is no "always" (0.3, Permissions). `untrusted_input` stays false because nothing in 3b tracks where the
/// request's arguments came from.
pub fn permission_item(key: &PhaseKey, request: &PermissionRequest, since_ms: u64) -> QueueItem {
    QueueItem {
        id: permission_item_id(key, &request.id),
        kind: QueueKind::Permission,
        run: Some(key.run.clone()),
        phase: Some(key.phase.clone()),
        task: None,
        since_ms,
        title: format!(
            "The agent asks to use {}",
            request.tool.as_deref().unwrap_or("a tool")
        ),
        permission: Some(request.clone()),
        untrusted_input: false,
        host: None,
        cache: None,
        reset_ms: None,
        show: Vec::new(),
        tokens: Vec::new(),
        answers: vec![AnswerKind::Permission],
        source: None,
        detail: None,
        status: None,
    }
}

/// Writes `bytes` to the child through the link without waiting for the shim's answer (the watcher is the thread that
/// reads it). A request nobody waits on still takes the answer, so the answers stay in step with the requests.
fn send_unawaited(link: &Link, bytes: &[u8]) -> io::Result<()> {
    let data = String::from_utf8_lossy(bytes).into_owned();
    let (reply, _unwanted) = mpsc::channel();
    let mut writer = locked(&link.writer);
    locked(&link.pending).push_back(Pending {
        sent: Instant::now(),
        reply,
    });
    let sent = send(&mut writer, &DaemonMessage::Write { data });
    if sent.is_err() {
        locked(&link.pending).pop_back();
    }
    sent
}

/// Makes the Queue's permission items of a phase the requests the session holds: one that is missing is added and one
/// the session no longer holds is taken out.
fn keep_permission_items(
    queue: &Queue,
    key: &PhaseKey,
    pending: &[PermissionRequest],
    facts: &HostFacts,
    since_ms: u64,
) {
    let held: Vec<String> = pending
        .iter()
        .map(|request| permission_item_id(key, &request.id))
        .collect();
    for item in queue.list(Some(&key.run)) {
        if asks_a_person(&item)
            && item.phase.as_deref() == Some(key.phase.as_str())
            && !held.contains(&item.id)
        {
            queue.take(&item.id);
        }
    }
    for request in pending {
        if queue.get(&permission_item_id(key, &request.id)).is_none() {
            queue.push(request_item(key, request, facts, since_ms));
        }
    }
}

impl EntryState {
    fn new(state: PhaseState) -> EntryState {
        EntryState {
            state,
            exit: None,
            shim: None,
            shim_exit: None,
            shim_gone: false,
            link: None,
            health: Health::Responsive,
            acknowledged: false,
            watching: false,
            stop_requested: false,
            take_over_pending: false,
            end_take_over_requested: false,
            is_take_over: false,
            starting: false,
            pause: None,
            retry_since_ns: None,
            retry_failure: None,
            retry_stopping: false,
        }
    }

    /// The state of a phase whose shim this daemon is about to start.
    fn starting(state: PhaseState) -> EntryState {
        EntryState {
            starting: true,
            ..EntryState::new(state)
        }
    }
}

// ---- reading what a shim left ---------------------------------------------------------------------------------

/// What `exit.json` holds.
pub enum ExitJson {
    Record(ExitRecord),
    /// The file is there and is not a record: the reason, as `core` words it.
    Damaged(String),
    Missing,
}

/// Reads `dir/exit.json`.
pub fn read_exit_json(dir: &Path) -> ExitJson {
    match fs::read(dir.join(shim_files::EXIT_RECORD)) {
        Ok(bytes) => match collide_core::shim::parse_exit_record(&bytes) {
            Ok(record) => ExitJson::Record(record),
            Err(error) => ExitJson::Damaged(error.to_string()),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => ExitJson::Missing,
        Err(error) => ExitJson::Damaged(format!("it could not be read: {error}")),
    }
}

/// Moves a damaged `exit.json` aside, to a name that is not taken, so it is never read twice and never written over.
pub fn move_damaged_exit(dir: &Path, wall_ms: u64) -> io::Result<PathBuf> {
    let from = dir.join(shim_files::EXIT_RECORD);
    for attempt in 0u32.. {
        let name = if attempt == 0 {
            format!("{}.damaged-{wall_ms}", shim_files::EXIT_RECORD)
        } else {
            format!("{}.damaged-{wall_ms}-{attempt}", shim_files::EXIT_RECORD)
        };
        let to = dir.join(name);
        if !to.exists() {
            crate::os::fs::rename(&from, &to)?;
            return Ok(to);
        }
    }
    unreachable!("the loop ends by returning")
}

/// The file a shim records its child's identity in, under its run directory.
pub(crate) const CHILD_FILE: &str = shim_files::CHILD;

/// Reads a pid-and-start-time file ([`ChildIdentity`]'s shape): `child.json` or `shim.json`.
pub fn read_identity(path: &Path) -> Option<ChildIdentity> {
    let text = fs::read_to_string(path).ok()?;
    ChildIdentity::from_json(&serde_json::from_str(&text).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_a_safe_directory_name() {
        for bad in [
            "",
            ".",
            "..",
            "a/b",
            "a\\b",
            ".hidden",
            "with space",
            "nul\0",
        ] {
            assert!(PhaseKey::new(bad, "p").is_err(), "{bad:?}");
        }
        assert!(PhaseKey::new(&"x".repeat(MAX_NAME_BYTES + 1), "p").is_err());
        assert!(PhaseKey::new(&"x".repeat(MAX_NAME_BYTES), "p").is_ok());
        assert_eq!(
            PhaseKey::new("run-1", "p.2").unwrap().to_string(),
            "run-1/p.2"
        );
    }

    #[test]
    fn a_pid_that_is_gone_is_not_running() {
        // A pid far above any a test machine hands out.
        assert!(!process_is_running(4_000_000, None));
    }

    #[test]
    fn this_process_is_running_with_its_own_start_time() {
        let me = std::process::id();
        let started = sysproc::start_time_us(me);
        assert!(process_is_running(me, started));
        assert!(!process_is_running(me, started.map(|t| t + 1)));
    }

    #[test]
    fn a_damaged_record_is_moved_to_a_name_that_is_not_taken() {
        let dir = std::env::temp_dir().join(format!("collide-phases-unit-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let record = dir.join(shim_files::EXIT_RECORD);
        fs::write(&record, "{").unwrap();
        let first = move_damaged_exit(&dir, 7).unwrap();
        fs::write(&record, "{").unwrap();
        let second = move_damaged_exit(&dir, 7).unwrap();
        assert_ne!(first, second);
        assert!(!record.exists());
        for path in [&first, &second] {
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn an_attempt_is_archived_into_the_next_numbered_folder_and_the_earlier_ones_stay() {
        let dir =
            std::env::temp_dir().join(format!("collide-phases-archive-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("journal"), "one").unwrap();
        archive_attempt(&dir).unwrap();
        assert!(!dir.join("journal").exists());
        assert_eq!(
            fs::read_to_string(dir.join("attempt-1/journal")).unwrap(),
            "one"
        );
        fs::write(dir.join("journal"), "two").unwrap();
        archive_attempt(&dir).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("attempt-2/journal")).unwrap(),
            "two"
        );
        assert_eq!(
            fs::read_to_string(dir.join("attempt-1/journal")).unwrap(),
            "one"
        );
        for path in [dir.join("attempt-1/journal"), dir.join("attempt-2/journal")] {
            fs::remove_file(path).unwrap();
        }
        for path in [dir.join("attempt-1"), dir.join("attempt-2"), dir.clone()] {
            fs::remove_dir(path).unwrap();
        }
    }

    #[test]
    fn an_exit_is_worded_by_its_code_or_its_signal() {
        let mut record = ExitRecord {
            protocol: 1,
            end: ExitEnd::Exited { code: 7 },
            cpu_user_us: 0,
            cpu_system_us: 0,
            max_rss_bytes: 0,
        };
        assert_eq!(exit_text(&record), "exited with code 7");
        record.end = ExitEnd::Signaled { signal: 9 };
        assert_eq!(exit_text(&record), "ended by signal 9");
    }
}
