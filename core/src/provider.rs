//! The provider protocol v0 (0.10, Protocol): the messages between core and a task source, which is a process that
//! speaks JSON-RPC 2.0 over stdio.
//!
//! **Framing.** Newline-delimited JSON: each message is one JSON value on one line, ended by `\n`. JSON escapes the
//! newlines inside strings, so a line never splits a message. It is the framing the observer protocol already uses,
//! and a provider in any language reads it with no length parser. Stdout carries messages only; a provider logs
//! to stderr.
//!
//! **Envelope.** These types are the `params` of each request, the `result` of each response and the `params` of
//! each notification. The JSON-RPC envelope (`jsonrpc`, `id`, `method`, `error`) is the same for every method and
//! is the transport's, so it is not typed here.
//!
//! | method | params | result |
//! |---|---|---|
//! | `initialize` | [`InitializeParams`] | [`InitializeResult`] |
//! | `list` | [`ListParams`] | [`ListResult`] |
//! | `get` | [`GetParams`] | [`GetResult`] |
//! | `watch` | [`WatchParams`] | [`WatchResult`] |
//! | `apply` | [`ApplyParams`] | [`ApplyResult`] |
//! | `preview` (if declared) | [`ApplyParams`] | [`PreviewResult`] |
//!
//! | notification (from `watch`) | params |
//! |---|---|
//! | `task.collision` | [`TaskCollision`] |
//! | `source.stale` | [`SourceStale`] |
//! | `source.redeclare` | [`SourceRedeclare`] |
//! | `task.changed` | [`TaskChanged`] |
//! | `task.renamed` | [`Rename`](crate::change::Rename) |
//! | `task.removed` | [`TaskRemoved`] |
//! | `task.invalid` | [`TaskInvalid`] |
//! | `collections.changed` (if `collections`) | [`CollectionsChanged`] |
//!
//! `collections.changed` is for a collection that changes while its member's file does not: an epic file, or a queue
//! that follows another item. `members` names the tasks core holds that are now in other collections; a task that is
//! new or renamed is left to its own notification. It records no event and changes no item's state or version.

use crate::board::{GithubProject, GithubStatusMapping};
use crate::change::{Effect, FieldDiff, ItemState, Rename};
use crate::item::{
    Assumption, Category, Checklist, Claim, Coverage, Decision, Feature, FeatureProblem, Finding,
    KindDecl, Link, LinkTypeDecl, OpDecl, PartProblem, Preregistration, StatusDecl,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

/// Op names that a provider may not declare. None now: `move` was held back for Share until Keep (ts-0139-wq; 0.10,
/// Follow-ups) defined it, as the op that moves one private item to the shared root. A provider that has a private
/// root declares it; plan's `move --epic` is declared `rehome`.
const RESERVED_OPS: &[&str] = &[];

/// `initialize` params: the pack's settings (`config`, 0.7), already checked against the pack's own schema, and
/// `root`, the main checkout's absolute path (owner, 2026-11-14). A provider never infers the root from its working
/// directory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InitializeParams {
    #[serde(default)]
    pub config: BTreeMap<String, Value>,
    pub root: String,
    /// What the board says about itself, for a provider that reads a remote (Stage 5). Left out by a host that has
    /// none; every provider is sent it, and a pack that does not need it ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardInfo>,
}

/// The board facts a provider is told at `initialize`. `repos` is `sources.github.repos` of the line's `board.yaml`
/// (`<owner>/<repo>`), empty when the board has none. `origin` is the GitHub repo the checkout's `origin` remote
/// names, or null when there is no remote or it is on another host. `projects` is `sources.github.projects` and
/// `status_mapping` is `status_mapping.github` (Stage 6c), both as the board wrote them. The mapping is board-wide,
/// not per project. A board with none of either leaves both keys out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardInfo {
    #[serde(default)]
    pub repos: Vec<String>,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<GithubProject>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_mapping: Option<GithubStatusMapping>,
}

/// Who a task came from, as the provider read it. The corpus caps both strings. `association` is the author's
/// relation to the repo (GitHub's `authorAssociation`); core turns it into a trust level (`trust_of`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskProvenance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub association: Option<String>,
}

/// Whether one task has one state (`global`) or one state per checkout (`ref`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Global,
    Ref,
}

/// A field that templates may use (0.5): its name and the regex every value must match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TemplateFieldDecl {
    pub name: String,
    pub pattern: String,
}

/// A source field. `type` is the provider's own name for the type, such as `string` or `checklist`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldDecl {
    pub id: String,
    #[serde(rename = "type")]
    pub field_type: String,
    #[serde(default)]
    pub filterable: bool,
    /// What the drawer calls the field (0.10, revision 25). Left out, the app reads the id in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// What the provider can do beyond `initialize`, `list`, `get` and `apply`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    #[serde(default)]
    pub watch: bool,
    #[serde(default)]
    pub create: bool,
    #[serde(default)]
    pub collections: bool,
    #[serde(default)]
    pub preview: bool,
}

/// `initialize` result. `kinds` and `links` may be left out: a provider with one kind and no links validates
/// without them. `categoryStatus` gives, for each category, the status that a category write produces (plan:
/// `active` is `doing`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InitializeResult {
    pub scope: Scope,
    pub id_pattern: String,
    pub short_id_pattern: String,
    #[serde(default)]
    pub template_fields: Vec<TemplateFieldDecl>,
    pub statuses: Vec<StatusDecl>,
    #[serde(default)]
    pub category_status: BTreeMap<Category, String>,
    #[serde(default)]
    pub fields: Vec<FieldDecl>,
    #[serde(default)]
    pub ops: Vec<OpDecl>,
    pub capabilities: Capabilities,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<KindDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LinkTypeDecl>,
}

/// One task as a provider reports it. `key` is `source:shortId`; `id` is the long form that `get` and `apply`
/// take. `checkout` and `path` are set by a ref-scoped source. `kind` may be left out when the provider has one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Task {
    pub key: String,
    pub id: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    pub state: ItemState,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default)]
    pub links: Vec<Link>,
    #[serde(default)]
    pub owners: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checklist: Option<Checklist>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub collections: Vec<String>,
    #[serde(default)]
    pub template_fields: BTreeMap<String, String>,
    #[serde(default)]
    pub fields: BTreeMap<String, Value>,
    /// A proposal's features, read from its Features part (0.8). Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<Feature>,
    /// The lines of that part that did not parse. Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feature_problems: Vec<FeatureProblem>,
    /// A proposal's Decision log (0.10). Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decisions: Vec<Decision>,
    /// A proposal's Assumptions part. Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<Assumption>,
    /// A proposal's Findings part. Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<Finding>,
    /// The lines of those parts that are not right. Left out when there are none. They never refuse a move.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub part_problems: Vec<PartProblem>,
    /// What a proposal's features and included tasks cover, derived (0.10). Left out when it has neither.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<Coverage>,
    /// Who the task came from. Left out when the provider does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<TaskProvenance>,
    /// A spike's claims, read from the fenced `claim` blocks of its record (0.10). Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<Claim>,
    /// A spike's Pre-registration part (0.10). Left out when its record has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preregistration: Option<Preregistration>,
    /// How many open tasks wait on this one, directly or through other open tasks, each counted once (0.10, Views;
    /// note 41). Core derives it and sets it on the tasks `task.list` and `task.get` give. A source does not report it,
    /// and one it reports is replaced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unblocks: Option<u32>,
}

impl Task {
    /// The id of the epic this task is part of: the target of its `part-of` link, which the markdown provider
    /// reports from the task's folder. An epic has none.
    pub fn epic(&self) -> Option<&str> {
        self.links
            .iter()
            .find(|link| link.link_type == "part-of")
            .map(|link| link.to.as_str())
    }
}

/// One ordered group of a collection, such as a slice of an epic: the keys of its tasks, in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollectionGroup {
    pub name: String,
    pub tasks: Vec<String>,
}

/// A grouping the source holds itself, such as an epic or a milestone (0.10). Each task names the collections it
/// belongs to in `Task.collections`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Collection {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub groups: Vec<CollectionGroup>,
    /// The file the source keeps the collection in, relative to the line as `Task.path` is, when it has one. An epic
    /// of the plan is `epic.md`; a milestone of a tracker has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// `list` result. `nextCursor` is set when there is another page. `invalid` holds each item the source could not
/// read as a task, in the shape of `task.invalid` (owner, 2026-11-14).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListResult {
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub collections: Vec<Collection>,
    #[serde(default)]
    pub invalid: Vec<TaskInvalid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetParams {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
}

/// `get` result. `task` is absent when no item has the id: a missing id is an answer, not an error (owner,
/// 2026-11-14).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<Task>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchParams {
    pub checkouts: Vec<String>,
}

/// `watch` is answered with an empty object, and the notifications follow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchResult {}

/// `apply` params, and `preview`'s. `id` is left out for an op that makes a task, and `version` is the version the
/// caller last read: the source answers `conflict` when it has moved on. Only `args` is op-specific; its schema is
/// the op's `args` in `initialize`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyParams {
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default)]
    pub args: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
    /// Who asked. The daemon sets it from the connection. None is read as a person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<ApplyActor>,
}

impl ApplyParams {
    /// The kind of who asked: the actor's, or a person when the call has none.
    pub fn actor_kind(&self) -> ApplyActorKind {
        self.actor
            .as_ref()
            .map_or(ApplyActorKind::Person, |actor| actor.kind)
    }
}

/// A person, or the agent of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ApplyActorKind {
    Person,
    Agent,
}

/// Who asked for an `apply`. `at` is the daemon's local date, `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyActor {
    pub kind: ApplyActorKind,
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

/// `apply` result. `ok` carries the new task and its version, the `files` the write touched (what `record`
/// commits) and `items[]`: every item the op changed, with its version, from and to. `conflict` carries the
/// current task. `refused` carries the source's own message, such as plan's "illegal transition".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "lowercase", deny_unknown_fields)]
pub enum ApplyResult {
    Ok {
        task: Task,
        version: String,
        files: Vec<String>,
        items: Vec<Effect>,
    },
    Conflict {
        current: Task,
    },
    Refused {
        message: String,
    },
}

/// `preview` result: the same three outcomes as [`ApplyResult`], with nothing written. `ok` carries the `items[]`
/// and `files` that `apply` would return. `conflict` and `refused` are `apply`'s, and a test pins them in step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "lowercase", deny_unknown_fields)]
pub enum PreviewResult {
    Ok {
        items: Vec<Effect>,
        files: Vec<String>,
    },
    Conflict {
        current: Box<Task>,
    },
    Refused {
        message: String,
    },
}

/// Where one copy of a task is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Location {
    pub checkout: String,
    pub path: String,
}

/// `task.collision`: one short id at different paths in several checkouts. It is a collision, never a divergence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskCollision {
    pub short_id: String,
    pub locations: Vec<Location>,
}

/// `source.stale`: the source could not refresh, and what core holds may be out of date. `checkout` names the one
/// checkout that could not be read, for a ref-scoped source; absent when the whole source could not refresh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceStale {
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
    /// Why, in a word the app can act on. Absent when the provider does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<StaleCause>,
    /// The source is stale and keeps its tasks, and the app need not make a fuss. False when absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
}

/// `source.redeclare`: what the source would declare at `initialize` has changed, so the host starts its provider
/// again, which declares and lists again. It has no params. It is not a crash and does not count toward the limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceRedeclare {}

/// Why a source is stale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StaleCause {
    Auth,
    Network,
    RateLimit,
    Missing,
    Other,
}

/// What made a `task.changed`: a source's `journal`, or Collide's `store` (scratch).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChangeCause {
    Head,
    Worktree,
    Remote,
    Journal,
    Store,
    Startup,
}

/// `task.changed`. `from` is null at create and `to` is null at delete, as in `change`. `actor` is the source's
/// own, when it knows it (GitHub events, the beads journal); `automated` is GitHub's `wasAutomated`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskChanged {
    pub key: String,
    pub version: String,
    pub from: Option<ItemState>,
    pub to: Option<ItemState>,
    #[serde(default)]
    pub diff: BTreeMap<String, FieldDiff>,
    pub cause: ChangeCause,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automated: Option<bool>,
    /// The checkout whose copy changed, for a ref-scoped source; absent for a global source (such as GitHub).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
}

/// What one task is now in: the ids of its collections, as `list` gives them in `Task.collections`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollectionMember {
    pub key: String,
    pub collections: Vec<String>,
}

/// `collections.changed`: collections, or what a task is in, changed with no change to the task's file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollectionsChanged {
    /// Every collection of the checkout now, as `list` gives them. It replaces what core holds.
    pub collections: Vec<Collection>,
    /// Each task whose collections differ from the last time the source said.
    #[serde(default)]
    pub members: Vec<CollectionMember>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
}

/// Why a task is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RemovedCause {
    Deleted,
    Transferred,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskRemoved {
    pub key: String,
    pub cause: RemovedCause,
    /// The checkout whose copy was removed, for a ref-scoped source; absent for a global source (such as GitHub).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
}

/// `task.invalid`: something the source could not read as a task. Core turns it into a Queue item. `checkout` is
/// null for a source that is not ref-scoped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskInvalid {
    pub path: String,
    pub checkout: Option<String>,
    pub reason: String,
}

/// A notification that `watch` starts, read into its type. The provider sends each as a JSON-RPC message with no `id`;
/// this is what the host does with the `method` and the `params`.
#[derive(Debug, Clone, PartialEq)]
pub enum ProviderEvent {
    Changed(TaskChanged),
    Renamed(Rename),
    Removed(TaskRemoved),
    Invalid(TaskInvalid),
    Collision(TaskCollision),
    Stale(SourceStale),
    Redeclare(SourceRedeclare),
    Collections(CollectionsChanged),
    /// A notification of a method that is not one of the eight, or whose params do not read as that method's type. It
    /// is kept, with what was wrong, and never dropped.
    Unreadable {
        method: String,
        detail: String,
    },
}

impl ProviderEvent {
    /// Reads one notification. It does not fail: what does not read is an [`ProviderEvent::Unreadable`].
    pub fn from_notification(method: &str, params: Value) -> ProviderEvent {
        let read = match method {
            "task.changed" => read(params, ProviderEvent::Changed),
            "task.renamed" => read(params, ProviderEvent::Renamed),
            "task.removed" => read(params, ProviderEvent::Removed),
            "task.invalid" => read(params, ProviderEvent::Invalid),
            "task.collision" => read(params, ProviderEvent::Collision),
            "collections.changed" => read(params, ProviderEvent::Collections),
            "source.stale" => read(params, ProviderEvent::Stale),
            "source.redeclare" => read(params, ProviderEvent::Redeclare),
            _ => Err(format!("`{method}` is not a notification of protocol v0")),
        };
        read.unwrap_or_else(|detail| ProviderEvent::Unreadable {
            method: method.to_string(),
            detail,
        })
    }
}

fn read<T: serde::de::DeserializeOwned>(
    params: Value,
    event: fn(T) -> ProviderEvent,
) -> Result<ProviderEvent, String> {
    serde_json::from_value(params)
        .map(event)
        .map_err(|error| error.to_string())
}

/// Why an `initialize` result is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderError {
    /// An op named `move`, in the provider's `ops` (`kind` is `None`) or in a kind's.
    ReservedOp { op: String, kind: Option<String> },
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProviderError::ReservedOp { op, kind: None } => {
                write!(
                    f,
                    "op `{op}` is reserved for Share; declare it under another name"
                )
            }
            ProviderError::ReservedOp {
                op,
                kind: Some(kind),
            } => write!(
                f,
                "op `{op}` of kind `{kind}` is reserved for Share; declare it under another name"
            ),
        }
    }
}

impl std::error::Error for ProviderError {}

/// The refusals serde cannot express in an `initialize` result: every op, the provider's and each kind's, must
/// avoid the reserved names. Returns all of them.
pub fn check_initialize(result: &InitializeResult) -> Result<(), Vec<ProviderError>> {
    let reserved = |op: &OpDecl, kind: Option<&str>| {
        RESERVED_OPS
            .contains(&op.name.as_str())
            .then(|| ProviderError::ReservedOp {
                op: op.name.clone(),
                kind: kind.map(str::to_string),
            })
    };
    let mut errors: Vec<ProviderError> = result
        .ops
        .iter()
        .filter_map(|op| reserved(op, None))
        .collect();
    for kind in &result.kinds {
        errors.extend(
            kind.ops
                .iter()
                .filter_map(|op| reserved(op, Some(&kind.name))),
        );
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
