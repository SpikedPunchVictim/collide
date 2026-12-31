//! The `queue.*` methods: every decision waiting on the user (0.11, Queue), its context view, and the answer. A
//! finished run to review is a Queue item too, so accept, discard and re-prompt are answers here and not methods of
//! their own.
//!
//! A person-only answer from a run's agent is refused with [`crate::owner::code::NOT_PERMITTED`] (Stage 3a's
//! enforcement; ts-0033-zj).

use crate::agent::{Money, PermissionReply, PermissionRequest};
use crate::presence::Presence;
use crate::provider::StaleCause;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a Queue item waits for: the list of 0.11, Queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QueueKind {
    /// A permission request: a command, an edit or any other tool call.
    Permission,
    /// An `ask_human` of a run: its cause is in the title.
    AskHuman,
    /// A `human` phase with its `show:` list.
    HumanPhase,
    BudgetExceeded,
    /// A usage limit, with its reset time.
    UsageLimit,
    /// A prompt blocked by a user hook, with the hook's message.
    BlockedPrompt,
    /// A take-over or New session past its phase budget: a warning, and nothing is stopped.
    BudgetWarning,
    /// An `unverified` gate or `wait` result: retry, proceed or stop.
    Unverified,
    FailedGate,
    /// A write conflict, a merge conflict found before `integrate`, a queued write, a busy line root or unrecorded
    /// edits.
    Conflict,
    /// An integrate or take-over waiting because its range edits the agent tool's config, or a run waiting because an
    /// integrate changed a working-copy pack it loads.
    Acknowledge,
    ObserverDisabled,
    /// A finished run to review.
    Review,
    /// A step whose outcome is unknown after a restart (0.2): a person says.
    OutcomeUnknown,
    /// A run paused because free space is under the floor (0.2, Durability): free some space, then resume, or stop.
    DiskFull,
    /// An open question of the planning pack (`Decisions needed`, 0.11).
    Question,
    /// A phase the agent tool's setup stopped: a version outside the tested range whose smoke check failed, or settings
    /// the tool ignored (0.3). The title says which, in Collide's words.
    AgentSetup,
    /// A person-only write the CLI asked for: a person answers Accept or Dismiss.
    Confirmation,
    /// A host the agent's sandbox wants to reach (0.11, the "network host" row): allow it for this run, or for this
    /// phase when it serves git, or deny it. The item's `host` says which host, the role and whether it serves git.
    NetworkHost,
    /// A source that could not check (an expired sign-in, no network, a repository that moved): one item for each such
    /// source of a board, derived from the corpus and gone when the source is fresh (0.2, A check that cannot finish).
    /// The item's `source` names it and its `detail` is the reason the source gave.
    SourceCheck,
    /// A status that a source declared and `board.yaml` does not map: one item for each such status, derived from the
    /// corpus and gone when the status is mapped or the option is removed from the source (0.10, "A status no one
    /// mapped"). The item's `source` and `status` name it and its `detail` is the fix.
    StatusCheck,
    /// A source whose pack declares `questions: ask` with no value in the user's or repo's settings yet: one item per
    /// board and source, answered with `notes`, `items`, `local`, or `none` (0.7, 0.8; ts-0392-wd).
    QuestionsKeep,
    /// A board's Up next list paused because a run failed, was stopped, or was refused (0.11, Up next; revision 21;
    /// ts-0469-gy). Answered with `resume`, `proceed` (skip), or `discard` (remove).
    UpNextPaused,
}

/// What an answer is, as a tag. A Queue item lists the kinds it takes in `answers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnswerKind {
    Permission,
    Text,
    Proceed,
    Stop,
    Retry,
    RaiseCap,
    Accept,
    Discard,
    Reprompt,
    Acknowledge,
    Resume,
    Dismiss,
    /// A network host: [`HostReply`].
    Host,
}

/// How long a live phase's prompt cache stays warm and what answering later costs (0.3, 0.11): "warm for 12 min,
/// then $1.30 to resume". It is a duration at the time of the answer, from the continuous clock (0.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CacheWindow {
    pub warm_secs_left: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_cost: Option<Money>,
}

/// What a [`QueueKind::NetworkHost`] item asks about: the host, the role of the phase that asked, and whether the host
/// serves git (the board's remotes, `github.com`, `gitlab.com`, and any name under one). A git host takes Allow for
/// this phase and Deny only: the daemon refuses Allow for this run for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostAsk {
    /// Lowercase.
    pub host: String,
    /// The role of the phase that asked. A held allow belongs to it.
    pub role: String,
    pub git: bool,
}

/// One decision waiting on the user. `title` is Collide's own words: task titles are not in it unless the setting
/// allows (0.9, 0.11). `since_ms` is the wall clock when it began blocking work, and the list is ordered by it,
/// oldest first. `permission` is set for a [`QueueKind::Permission`] item and carries the agent's request as it came;
/// `untrusted_input` says its arguments came from text Collide does not trust, and the UI flags them (0.9).
/// `reset_ms` is a usage limit's reset time on the wall clock. `show` is the phase's `show:` list. `answers` are the
/// kinds of answer the item takes. `host` is set for a [`QueueKind::NetworkHost`] item, which also carries the request
/// as it came in `permission`. `source` and `detail` are set only by a [`QueueKind::SourceCheck`] item: the source's
/// name, and the reason it gave in plain text (it names the fix). A [`QueueKind::StatusCheck`] item sets them too, and
/// `status`: the status name the source declared and `board.yaml` does not map; its `detail` is the fix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueItem {
    pub id: String,
    pub kind: QueueKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    pub since_ms: u64,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<PermissionRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<HostAsk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default)]
    pub untrusted_input: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<CacheWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_ms: Option<u64>,
    #[serde(default)]
    pub show: Vec<String>,
    /// The tokens a `human` phase or an `ask_human` takes as its Text answer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens: Vec<String>,
    #[serde(default)]
    pub answers: Vec<AnswerKind>,
}

/// The title of a [`QueueKind::SourceCheck`] item, in Collide's words for the cause. It names the source and no task.
pub fn source_check_title(cause: Option<StaleCause>, source: &str) -> String {
    match cause {
        Some(StaleCause::Auth) => format!("Sign in again to check {source}"),
        Some(StaleCause::Network) => format!("Could not reach {source}"),
        Some(StaleCause::RateLimit) => format!("{source} is rate limited"),
        Some(StaleCause::Missing) => format!("Locate the repository of {source}"),
        Some(StaleCause::Other) | None => format!("{source} could not be checked"),
    }
}

/// The title of a [`QueueKind::StatusCheck`] item. It names the status and the source and no task.
pub fn status_check_title(source: &str, status: &str) -> String {
    format!("{status} is not mapped in {source}")
}

/// The fix a [`QueueKind::StatusCheck`] item gives: where to map the status.
pub fn status_check_detail(status: &str) -> String {
    format!("Map `{status}` in `status_mapping.github` of `board.yaml`.")
}

/// `queue.list` params. With no `board` the items of every board, because a decision waits on the person and not on
/// a board. `kinds` keeps the listed kinds, or all of them when empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(default)]
    pub kinds: Vec<QueueKind>,
}

/// `queue.list` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueListResult {
    pub items: Vec<QueueItem>,
}

/// `queue.context` params: Why is this asked? (`i`, 0.11). Its result is [`crate::context::ContextRecord`], built
/// from what the owner holds with no model call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueContextParams {
    pub item: String,
}

/// The answer to a [`QueueKind::NetworkHost`] item. There is no "allow once": Claude keeps an allow for a host until
/// its session ends and asks again after a deny, so a once cannot be kept (0.3). `allow_run` holds the host for the run
/// and the role of the phase; `allow_phase` allows it for this phase and holds nothing, so the next phase asks again.
/// The daemon refuses `allow_run` for a host that serves git. Claude is told `allow` or `deny` and never given a rule
/// to keep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum HostReply {
    AllowRun {},
    AllowPhase {},
    Deny {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
}

/// An answer to a Queue item. The keys `a`, `d` and `r` of 0.11's triage table are `permission` (allow or deny),
/// `proceed`, `stop`, `retry`, `raise_cap`, `accept`, `discard` and `reprompt`. `a` is never "always allow": the
/// permission replies are [`PermissionReply`], which has no such variant (0.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum QueueAnswer {
    Permission {
        reply: PermissionReply,
    },
    /// The words that answer an `ask_human`, a `human` phase or a question.
    Text {
        text: String,
    },
    Proceed {},
    Stop {},
    Retry {},
    /// Raise the budget that was exceeded by `amount`.
    RaiseCap {
        amount: Money,
    },
    /// Accept a finished run: the integrate of 0.4 runs.
    Accept {},
    Discard {},
    /// Send a finished prompt run back to its agent with new words. `budget_usd` caps what the send-back may spend, in
    /// US dollars; without it the send-back keeps the cap of the run it follows, if that had one. `presence` is the
    /// send-back's own, as the launch's is; without it the send-back keeps the presence of the run it follows.
    Reprompt {
        prompt: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        budget_usd: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        presence: Option<Presence>,
    },
    Acknowledge {},
    /// Resume a paused phase now, instead of at the limit's reset time.
    Resume {},
    /// Clear a warning.
    Dismiss {},
    /// The answer to a network host: allow it for this run or this phase, or deny it.
    Host {
        reply: HostReply,
    },
}

/// `queue.answer` params. The item takes the kinds its `answers` lists, and an answer of another kind is refused with
/// invalid params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueAnswerParams {
    pub item: String,
    pub answer: QueueAnswer,
}

/// What the answer did. An accept that cannot merge answers `queued` with the new item (a conflict goes to the Queue
/// and no checkout changes, 9a), `integrating` is a pull request that is not merged yet (0.4), and `refused` is an
/// answer the owner declined, in Collide's words. A discard that went through is `done`, or `discarded` when there is
/// something to tell the person (ts-0160-th: the repository was gone, so the branch went with it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub enum QueueAnswerResult {
    Done {},
    /// A discard that deleted the work and has a `note` for the person, in Collide's words.
    Discarded {
        note: String,
    },
    Merged {
        commit: String,
    },
    Integrating {
        url: String,
        head: String,
    },
    Queued {
        item: String,
    },
    Refused {
        message: String,
    },
}

/// The params of the `queue.changed` notification: the Queue's size after a change and the items that came and went,
/// so a badge or a menu needs no other message. A client lists the Queue with `queue.list` for the rest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueChanged {
    pub count: u32,
    #[serde(default)]
    pub added: Vec<String>,
    #[serde(default)]
    pub removed: Vec<String>,
}

/// Status of an entry in an interactive session's daemon-held queue (0.11, Session queues; revision 35).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SessionQueueStatus {
    Queued,
    InProgress,
    Done,
}

/// One entry in an interactive session's daemon-held queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionQueueEntry {
    pub id: String,
    pub session: String,
    pub position: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    pub text: String,
    pub status: SessionQueueStatus,
    pub created_ms: u64,
    pub updated_ms: u64,
}

/// `session_queue.add` params. Always targets the caller's own session; cannot name another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionQueueAddParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default)]
    pub text: String,
}

/// `session_queue.next` params. Always targets the caller's own session; cannot name another.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionQueueNextParams {}

/// `session_queue.done` params. Always targets the caller's own session; cannot name another.
/// When `id` is omitted, marks the caller session's current `in_progress` entry done.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionQueueDoneParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

/// `session_queue.list` params. Always targets the caller's own session; cannot name another.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionQueueListParams {}

/// Result for `session_queue.add` and `session_queue.done`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionQueueEntryResult {
    pub entry: SessionQueueEntry,
}

/// Result for `session_queue.next`: `None` when the queue has no queued entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionQueueNextResult {
    pub entry: Option<SessionQueueEntry>,
}

/// Result for `session_queue.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionQueueListResult {
    pub session: String,
    pub entries: Vec<SessionQueueEntry>,
}

/// Who added an entry to a board's Up next list (0.11, Up next; revision 25; ts-0469-gy).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UpNextAddedBy {
    Person,
    Autopilot,
    Agent,
}

/// Whether an Up next entry is a single task or a group of tasks (0.11, Up next; ts-0469-gy).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UpNextKind {
    Task,
    Group,
}

/// How a group entry in Up next runs (0.11, Up next; revision 25; ts-0469-gy).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UpNextGroupMode {
    PerTask,
    Whole,
    Tested,
}

/// Current state of one Up next entry (0.11, Up next; ts-0469-gy).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UpNextStatus {
    Pending,
    Running,
    Landed,
    Paused,
    Skipped,
}

/// One entry in a board's daemon-held Up next list (0.11, Up next; revision 21; ts-0469-gy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextEntry {
    pub id: String,
    pub board: String,
    pub position: u32,
    pub kind: UpNextKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub tasks: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<UpNextGroupMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<String>,
    pub added_by: UpNextAddedBy,
    pub status: UpNextStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_reason: Option<String>,
    pub created_ms: u64,
    pub updated_ms: u64,
}

/// Full state of one board's Up next list (0.11, Up next; ts-0469-gy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextList {
    pub board: String,
    pub overlap: bool,
    pub cap: u32,
    pub paused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_entry: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_since_ms: Option<u64>,
    pub entries: Vec<UpNextEntry>,
}

/// `up_next.add` params (0.11, Up next; ts-0469-gy). The daemon records who added the entry from the connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextAddParams {
    pub board: String,
    pub tasks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<UpNextKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<UpNextGroupMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<String>,
}

/// `up_next.list` params (0.11, Up next; ts-0469-gy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextListParams {
    pub board: String,
}

/// `up_next.move` params (0.11, Up next; ts-0469-gy): moves a pending entry to 0-based `position`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextMoveParams {
    pub board: String,
    pub id: String,
    pub position: u32,
}

/// `up_next.remove` params (0.11, Up next; ts-0469-gy). Removes a pending or paused entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextRemoveParams {
    pub board: String,
    pub id: String,
}

/// `up_next.set_options` params (0.11, Up next; ts-0469-gy): toggles independent entry overlap and/or sets the cap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextSetOptionsParams {
    pub board: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlap: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap: Option<u32>,
}

/// `up_next.resume` params (0.11, Up next; ts-0469-gy): clears the pause and puts the paused entry back to pending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextResumeParams {
    pub board: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

/// `up_next.skip` params (0.11, Up next; ts-0469-gy): clears the pause and marks the paused entry skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextSkipParams {
    pub board: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

/// `up_next.advance` params (0.11, Up next; ts-0469-gy): reconciles running entries and starts ready ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextAdvanceParams {
    pub board: String,
}

/// Result for `up_next.add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextEntryResult {
    pub entry: UpNextEntry,
}

/// Result for `up_next.list`, `up_next.move`, `up_next.remove`, `up_next.set_options`, `up_next.resume`,
/// `up_next.skip`, and `up_next.advance`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpNextListResult {
    pub list: UpNextList,
}
