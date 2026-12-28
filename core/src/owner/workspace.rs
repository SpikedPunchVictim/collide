//! The `workspace.*` methods: the git checkouts the owner made for runs (0.8, Workspace). A client lists them and
//! removes one; the engine makes them. `workspace.disk` and `workspace.clear` are a board's use of the disk
//! (ts-0560-cc): its toolchain cache, and the folders of its runs that are over.

use crate::hook::WorkspaceKind;
use crate::state::WorkspaceState;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A workspace: a git checkout that lives longer than a run (0.8). The domain record is plain Rust, so this is its
/// wire form, without the state a hook kept in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceSummary {
    pub id: String,
    pub kind: WorkspaceKind,
    pub path: String,
    pub git_dir: String,
    pub state: WorkspaceState,
    /// The live run that uses it, when one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

/// `workspace.list` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceListParams {
    pub board: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<WorkspaceState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<WorkspaceKind>,
}

/// `workspace.list` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceListResult {
    pub workspaces: Vec<WorkspaceSummary>,
}

/// `workspace.remove` params: remove a workspace nobody uses. There is no force: the built-in workspace refuses a
/// dirty or unmerged one (Stage 3a), and the way past is to deal with the work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceRemoveParams {
    pub id: String,
}

/// Why a workspace was not removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RemoveRefusal {
    /// It has changes that are not committed.
    Dirty,
    /// Its branch has commits that are not merged.
    Unmerged,
    /// A live run is using it.
    InUse,
}

/// `workspace.remove` result: removed, or refused with the reason and Collide's words for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkspaceRemoveResult {
    Removed {},
    Refused {
        reason: RemoveRefusal,
        message: String,
    },
}

/// `workspace.resume` params: resume a `failed` workspace through its implementation's `resume` hook (0.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceResumeParams {
    pub id: String,
}

/// `workspace.resume` result: the workspace after the hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceResumeResult {
    pub workspace: WorkspaceSummary,
}

/// `workspace.disk` params: how much disk a board uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceDiskParams {
    pub board: String,
}

/// A board's private toolchain cache.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiskCache {
    /// The bytes allocated to it. A clone shares blocks with its source, so clearing it may free less.
    pub bytes: u64,
    /// Why it cannot be cleared now, in Collide's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<String>,
}

/// The folders of one run that is over: its logs and temporary files, and its worktree when it still has one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiskRun {
    pub run: String,
    pub workflow: String,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
    /// Why it cannot be cleared, in Collide's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<String>,
}

/// `workspace.disk` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceDiskResult {
    /// `None` when the board has no cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<DiskCache>,
    /// Newest first. A run that has no folder left is not here.
    pub runs: Vec<DiskRun>,
}

/// `workspace.clear` params: deletes the folders of the run `run`, or the board's toolchain cache when no run is named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceClearParams {
    pub board: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

/// `workspace.clear` result: cleared, or refused with the reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkspaceClearResult {
    Cleared {},
    Refused { message: String },
}
