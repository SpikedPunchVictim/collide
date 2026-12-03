//! What a run's sandbox is told (0.3, How a Claude run is guarded; Stage 3e, "The snapshot's sandbox settings";
//! ts-0249-zx): one value that holds the guard mode, the real paths the sandbox names, the hosts and the hook
//! program's path. The host builds it from what it knows of the run; an adapter renders it into its tool's own
//! settings. Nothing here reads a file: every path is already a real path (`/tmp` and `/var` are links into
//! `/private`).

use crate::guard_mode::GuardMode;
use std::path::PathBuf;

/// What the toolchains of a board's runs may write (ts-0257-gs; Stage 3e, "The snapshot's sandbox settings"): the
/// board's private cache, and the folders outside it that pnpm locks in. Each is a real path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolchainWrites {
    /// The board's private toolchain cache, which the run writes and reads again.
    pub cache: PathBuf,
    /// pnpm's two lock folders in the shared temp folder.
    pub lock_folders: Vec<PathBuf>,
}

/// The plan for one phase of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxPlan {
    /// `contained` or `ask_everything`.
    pub mode: GuardMode,
    /// The run's worktree.
    pub worktree: PathBuf,
    /// The main checkout's `.git` folder: the one the worktree's own git folder is under.
    pub git_dir: PathBuf,
    /// The worktree's folder name under `<git_dir>/worktrees`.
    pub worktree_name: String,
    /// The run's own temp folder, which the agent's `TMPDIR` names.
    pub run_temp: PathBuf,
    /// The board's toolchain cache and pnpm's lock folders; `None` for a run with no board.
    pub toolchain: Option<ToolchainWrites>,
    /// The board's extra write paths, each already resolved: a real folder, then the glob (`/private/tmp/cdt-**`).
    pub write_paths: Vec<String>,
    /// The hosts the run may reach without asking: the pack's and the board's, and no others.
    pub hosts: Vec<String>,
    /// The program of the `PreToolUse` hook (`collide-guard`).
    pub guard_hook: PathBuf,
    /// The daemon's socket, which the agent's `collide` connects to.
    pub daemon_socket: PathBuf,
    /// The person's real home as the daemon knows it.
    pub home: PathBuf,
    /// The user id of the daemon, which names Claude's shared temp folder (`/private/tmp/claude-<uid>`).
    pub uid: u32,
    /// Collide's data folder: the runs, the store and the log, and by default the workspaces.
    pub data_dir: PathBuf,
    /// The folder the runs' worktrees are made in: every worktree but the run's own is out of reach.
    pub workspaces_dir: PathBuf,
    /// The run's own folder under the data folder, which the run keeps reading.
    pub run_dir: PathBuf,
    /// The owner's CLI token file.
    pub token_file: PathBuf,
}
