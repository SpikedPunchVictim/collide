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
    /// The names of the person's own Claude settings `env` entries that look secret (ts-0256-jw): the snapshot writes
    /// each as an empty string, so the agent's Bash gets it blank. Names only, sorted.
    pub blank_env: Vec<String>,
}

/// What a writable entry of the sandbox is for, so the run's rules in the prompt can say it in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteKind {
    Worktree,
    RunTemp,
    /// An entry of the main checkout's `.git` that a commit in a linked worktree writes.
    Git,
    ToolchainCache,
    ToolchainLock,
    /// One of the board's extra write paths.
    Extra,
}

/// One place the sandbox lets the run write, with what it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writable {
    pub kind: WriteKind,
    pub path: PathBuf,
}

/// Which OS sandbox holds a run's process (0.1, Same-user reality; Stage 3f).
///
/// macOS Seatbelt cannot nest (S15 E3, P6, measured), so a process runs under at most one sandbox:
/// - [`SandboxKind::ClaudeOwned`]: Stage 3e — Claude Code's built-in Seatbelt sandbox wraps its Bash calls.
/// - [`SandboxKind::WholeProcess`]: Stage 3f — Collide's `collide shim` wraps the entire process tree in a Seatbelt
///   profile and routes outbound traffic through a per-run egress proxy. Used for hooks, gates, workspace
///   provisioning, and non-Claude agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxKind {
    ClaudeOwned,
    WholeProcess,
}

impl SandboxPlan {
    /// The worktree's own folder under the main checkout's `.git/worktrees`.
    pub fn linked_git_dir(&self) -> PathBuf {
        self.git_dir.join("worktrees").join(&self.worktree_name)
    }

    /// The git pointer and configuration files inside the worktree and `.git` that a contained process must never
    /// overwrite, because repointing them (`core.fsmonitor`, `core.hooksPath`, `diff.external`, `.git` file) executes
    /// code outside the sandbox on the next host git call (Stage 3e, Stage 3f).
    pub fn git_protected_files(&self) -> Vec<PathBuf> {
        let linked = self.linked_git_dir();
        vec![
            self.worktree.join(".git"),
            linked.join("commondir"),
            linked.join("gitdir"),
            linked.join("config.worktree"),
            self.git_dir.join("config"),
        ]
    }

    /// The git directories under the main checkout's `.git` that must stay non-writable (`hooks`, `info`).
    pub fn git_protected_dirs(&self) -> Vec<PathBuf> {
        vec![self.git_dir.join("hooks"), self.git_dir.join("info")]
    }

    /// Every place the run may write, in the order the settings list them. The snapshot's `allowWrite` and the run's
    /// rules in the prompt are both made from this, so the two cannot disagree.
    pub fn writable(&self) -> Vec<Writable> {
        let entry = |kind, path: PathBuf| Writable { kind, path };
        let mut all = vec![
            entry(WriteKind::Worktree, self.worktree.clone()),
            entry(WriteKind::RunTemp, self.run_temp.clone()),
        ];
        for below_git in ["objects", "refs", "logs"] {
            all.push(entry(WriteKind::Git, self.git_dir.join(below_git)));
        }
        all.push(entry(WriteKind::Git, self.linked_git_dir()));
        for below_git in ["packed-refs", "packed-refs.lock"] {
            all.push(entry(WriteKind::Git, self.git_dir.join(below_git)));
        }
        if let Some(toolchain) = &self.toolchain {
            all.push(entry(WriteKind::ToolchainCache, toolchain.cache.clone()));
            for folder in &toolchain.lock_folders {
                all.push(entry(WriteKind::ToolchainLock, folder.clone()));
            }
        }
        for path in &self.write_paths {
            all.push(entry(WriteKind::Extra, PathBuf::from(path)));
        }
        all
    }
}
