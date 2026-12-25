//! Copy-on-write template worktree seeding and optional warm standby pool (ts-0321-cf).
//!
//! Eliminates multi-minute cold `node_modules/` installs and `target/` compiles on new run worktrees by:
//! 1. Maintaining a trusted base-synced template worktree per board (`<pool_root>/<board>/template/`).
//! 2. Seeding declared ignored build-artifact directories strictly one-way from the template into a new run worktree
//!    via a copy-on-write clone ([`CloneTree`]). Volumes without clones and cross-volume targets fall back gracefully without doing a
//!    slow byte-by-byte copy, and symlinks are always refused.
//! 3. Optionally maintaining a 1–2 slot warm standby pool of clean detached worktrees synced near the base commit so a
//!    run launch can claim a pre-seeded worktree immediately via `git worktree move` and switch onto `collide/<run>`.
//!
//! Containment guarantee: templates and warm slots are created and refreshed only from trusted base commits — never
//! from agent-modified branches — and mutations in a run worktree never flow back into the template or user checkout.

use crate::disk::{Before, DiskError, DiskGuard};
use crate::toolchain_cache::CloneTree;
use crate::workspace::{Git, WorkspaceError};
use collide_core::resolve::is_safe_token;
use std::collections::VecDeque;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

/// Maximum warm standby slots kept per board by default.
pub const DEFAULT_MAX_WARM_SLOTS: usize = 2;

/// Configuration for seeding ignored build-artifact directories into run worktrees.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeedConfig {
    /// Relative directory paths inside the repository to seed from the base template (e.g. `target`, `node_modules`).
    pub paths: Vec<String>,
}

/// Errors returned by template seeding and warm-pool operations.
#[derive(Debug)]
pub enum PoolError {
    /// Board id is not a safe directory token.
    BadBoardId(String),
    /// A declared seed path is invalid (absolute, empty, traversal, or inside `.git`).
    BadSeedPath { path: String, reason: &'static str },
    /// A seed source or destination path is a symlink, which is refused for containment.
    SymlinkRefused { path: PathBuf },
    /// Free disk space is below the floor.
    Disk(DiskError),
    /// A git worktree operation failed.
    Git(WorkspaceError),
    /// Filesystem I/O failed.
    Io { context: String, source: io::Error },
}

impl fmt::Display for PoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PoolError::BadBoardId(id) => write!(f, "invalid board id `{id}` for workspace pool"),
            PoolError::BadSeedPath { path, reason } => {
                write!(f, "invalid seed path `{path}`: {reason}")
            }
            PoolError::SymlinkRefused { path } => write!(
                f,
                "refused to clone symlink `{}`: seed paths must be real directories",
                path.display()
            ),
            PoolError::Disk(err) => write!(f, "{err}"),
            PoolError::Git(err) => write!(f, "{err}"),
            PoolError::Io { context, source } => write!(f, "{context}: {source}"),
        }
    }
}

impl std::error::Error for PoolError {}

impl From<DiskError> for PoolError {
    fn from(err: DiskError) -> Self {
        PoolError::Disk(err)
    }
}

impl From<WorkspaceError> for PoolError {
    fn from(err: WorkspaceError) -> Self {
        PoolError::Git(err)
    }
}

/// Outcome of seeding one declared artifact path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeedOutcome {
    /// Cloned via copy-on-write (`clonefile` on macOS, reflinks on Linux).
    Cloned,
    /// Template does not contain this directory yet; skipped.
    MissingInTemplate,
    /// Destination already exists; skipped without overwriting.
    AlreadyPresent,
    /// Volume does not support copy-on-write clones (e.g. non-APFS, ext4 or cross-volume); skipped without byte copy.
    UnsupportedVolume { reason: String },
}

/// Per-path report from [`seed_artifacts`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedEntry {
    pub path: String,
    pub outcome: SeedOutcome,
}

/// Summary of a [`seed_artifacts`] call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeedReport {
    pub entries: Vec<SeedEntry>,
}

impl SeedReport {
    pub fn cloned_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.outcome == SeedOutcome::Cloned)
            .count()
    }
}

/// Validates a relative artifact seed path so it cannot escape the worktree or touch `.git`.
pub fn validate_seed_path(raw: &str) -> Result<PathBuf, PoolError> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(PoolError::BadSeedPath {
            path: raw.to_string(),
            reason: "path must be non-empty and contain no NUL bytes",
        });
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Err(PoolError::BadSeedPath {
            path: raw.to_string(),
            reason: "path must be relative to the worktree root",
        });
    }
    let mut normalized = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(seg) => {
                if seg == ".git" {
                    return Err(PoolError::BadSeedPath {
                        path: raw.to_string(),
                        reason: "path must not reference `.git`",
                    });
                }
                normalized.push(seg);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(PoolError::BadSeedPath {
                    path: raw.to_string(),
                    reason: "path must not traverse parent directories",
                });
            }
        }
    }
    if normalized.as_os_str().is_empty() {
        return Err(PoolError::BadSeedPath {
            path: raw.to_string(),
            reason: "path must name a subdirectory",
        });
    }
    Ok(normalized)
}

fn check_board_id(board_id: &str) -> Result<(), PoolError> {
    if !is_safe_token(board_id) {
        return Err(PoolError::BadBoardId(board_id.to_string()));
    }
    Ok(())
}

/// Returns the template worktree path for `board_id` under `pool_root`.
pub fn template_dir(pool_root: &Path, board_id: &str) -> Result<PathBuf, PoolError> {
    check_board_id(board_id)?;
    Ok(pool_root.join(board_id).join("template"))
}

/// Creates or updates the board's trusted base-synced template worktree at `base_commit`.
///
/// Updating an existing template uses `git reset --hard <base_commit>` so ignored build-artifact directories
/// (`target/`, `node_modules/`, etc.) stay warm across base-commit updates.
pub fn ensure_template(
    repo: &Path,
    pool_root: &Path,
    board_id: &str,
    base_commit: &str,
    git_env: &[(String, String)],
    disk: &DiskGuard,
) -> Result<PathBuf, PoolError> {
    let git = Git::with_env(git_env.to_vec());
    let dir = template_dir(pool_root, board_id)?;
    let parent = dir.parent().expect("template dir has board parent");
    fs::create_dir_all(parent).map_err(|source| PoolError::Io {
        context: format!("creating template parent {}", parent.display()),
        source,
    })?;
    disk.check(parent, Before::Cache)?;

    if dir.exists() {
        git.run(&dir, &["reset", "--hard", base_commit])?;
    } else {
        git.run(
            repo,
            &[
                "worktree",
                "add",
                "--detach",
                dir.to_string_lossy().as_ref(),
                base_commit,
            ],
        )?;
    }
    Ok(dir)
}

/// Ensures neither `path` nor any ancestor between `root` and `path` is a symlink.
fn reject_symlinks_under(root: &Path, rel: &Path) -> Result<(), PoolError> {
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(PoolError::SymlinkRefused { path: cur });
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => break,
            Err(source) => {
                return Err(PoolError::Io {
                    context: format!("inspecting {}", cur.display()),
                    source,
                });
            }
        }
    }
    Ok(())
}

/// Returns true when a clone error indicates the filesystem or cross-volume setup cannot CoW-clone.
fn is_unsupported_clone_error(err: &io::Error) -> bool {
    #[cfg(unix)]
    let refused = err.raw_os_error().is_some_and(|code| {
        // The first two are one number on Linux.
        [libc::ENOTSUP, libc::EOPNOTSUPP, libc::EXDEV, libc::ENOSYS].contains(&code)
    });
    // ERROR_INVALID_FUNCTION, ERROR_NOT_SAME_DEVICE and ERROR_NOT_SUPPORTED.
    #[cfg(windows)]
    let refused = matches!(err.raw_os_error(), Some(1 | 17 | 50));
    refused || err.kind() == io::ErrorKind::Unsupported
}

/// Clones declared ignored build-artifact directories strictly one-way from `template_root` into `dest_worktree`
/// using copy-on-write (`cloner.clone_tree`). Never performs a byte-by-byte copy fallback.
pub fn seed_artifacts(
    template_root: &Path,
    dest_worktree: &Path,
    paths: &[String],
    cloner: &dyn CloneTree,
    disk: &DiskGuard,
) -> Result<SeedReport, PoolError> {
    let mut report = SeedReport::default();
    if paths.is_empty() {
        return Ok(report);
    }
    disk.check(dest_worktree, Before::Cache)?;

    for raw in paths {
        let rel = validate_seed_path(raw)?;
        reject_symlinks_under(template_root, &rel)?;
        reject_symlinks_under(dest_worktree, &rel)?;

        let src = template_root.join(&rel);
        let dst = dest_worktree.join(&rel);

        let src_meta = match fs::symlink_metadata(&src) {
            Ok(meta) => meta,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                report.entries.push(SeedEntry {
                    path: raw.clone(),
                    outcome: SeedOutcome::MissingInTemplate,
                });
                continue;
            }
            Err(source) => {
                return Err(PoolError::Io {
                    context: format!("reading template artifact {}", src.display()),
                    source,
                });
            }
        };
        if src_meta.file_type().is_symlink() {
            return Err(PoolError::SymlinkRefused { path: src });
        }
        if !src_meta.is_dir() {
            return Err(PoolError::BadSeedPath {
                path: raw.clone(),
                reason: "seed source must be a directory",
            });
        }

        if fs::symlink_metadata(&dst).is_ok() {
            report.entries.push(SeedEntry {
                path: raw.clone(),
                outcome: SeedOutcome::AlreadyPresent,
            });
            continue;
        }

        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|source| PoolError::Io {
                context: format!("creating destination parent {}", parent.display()),
                source,
            })?;
        }

        match cloner.clone_tree(&src, &dst) {
            Ok(()) => report.entries.push(SeedEntry {
                path: raw.clone(),
                outcome: SeedOutcome::Cloned,
            }),
            Err(err) if is_unsupported_clone_error(&err) => report.entries.push(SeedEntry {
                path: raw.clone(),
                outcome: SeedOutcome::UnsupportedVolume {
                    reason: err.to_string(),
                },
            }),
            Err(source) => {
                return Err(PoolError::Io {
                    context: format!("cloning {} -> {}", src.display(), dst.display()),
                    source,
                });
            }
        }
    }

    Ok(report)
}

/// One warm standby worktree waiting for a run to claim it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WarmSlot {
    path: PathBuf,
    base_commit: String,
}

/// Optional per-board warm standby pool keeping up to `max_slots` (default 1–2) clean detached worktrees pre-seeded
/// from the board's base template so run launches start immediately.
pub struct WarmPool {
    pool_root: PathBuf,
    max_slots: usize,
    next_id: Mutex<u64>,
    slots: Mutex<std::collections::HashMap<String, VecDeque<WarmSlot>>>,
}

impl WarmPool {
    pub fn new(pool_root: PathBuf, max_slots: usize) -> Self {
        Self {
            pool_root,
            max_slots,
            next_id: Mutex::new(0),
            slots: Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// Number of currently ready standby slots for `board_id`.
    pub fn available(&self, board_id: &str) -> usize {
        self.slots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(board_id)
            .map(VecDeque::len)
            .unwrap_or(0)
    }

    /// Refills `board_id`'s standby pool up to `max_slots` clean detached worktrees at `base_commit`, seeding each
    /// with one-way `clonefile` from the board's base template. Returns how many new slots were created.
    #[allow(clippy::too_many_arguments)]
    pub fn refill(
        &self,
        repo: &Path,
        board_id: &str,
        base_commit: &str,
        seed_paths: &[String],
        git_env: &[(String, String)],
        cloner: &dyn CloneTree,
        disk: &DiskGuard,
    ) -> Result<usize, PoolError> {
        check_board_id(board_id)?;
        if self.max_slots == 0 {
            return Ok(0);
        }

        let current = self.available(board_id);
        if current >= self.max_slots {
            return Ok(0);
        }

        let git = Git::with_env(git_env.to_vec());
        let template =
            ensure_template(repo, &self.pool_root, board_id, base_commit, git_env, disk)?;
        let warm_root = self.pool_root.join(board_id).join("warm");
        fs::create_dir_all(&warm_root).map_err(|source| PoolError::Io {
            context: format!("creating warm pool root {}", warm_root.display()),
            source,
        })?;

        let needed = self.max_slots - current;
        let mut created = 0;
        for _ in 0..needed {
            disk.check(&warm_root, Before::Cache)?;
            let id = {
                let mut next = self.next_id.lock().unwrap_or_else(|e| e.into_inner());
                *next += 1;
                *next
            };
            let slot_path = warm_root.join(format!("slot-{id}"));
            git.run(
                repo,
                &[
                    "worktree",
                    "add",
                    "--detach",
                    slot_path.to_string_lossy().as_ref(),
                    base_commit,
                ],
            )?;
            if !seed_paths.is_empty()
                && let Err(err) = seed_artifacts(&template, &slot_path, seed_paths, cloner, disk)
            {
                let _ = fs::remove_dir_all(&slot_path);
                let _ = git.run(repo, &["worktree", "prune"]);
                return Err(err);
            }
            let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            slots
                .entry(board_id.to_string())
                .or_default()
                .push_back(WarmSlot {
                    path: slot_path,
                    base_commit: base_commit.to_string(),
                });
            created += 1;
        }
        Ok(created)
    }

    /// Claims one warm standby slot for `board_id`, moves it to `dest_path`, and checks out a new `branch` at
    /// `base_commit`. Returns `Ok(Some(git_dir))` on hit, or `Ok(None)` when the pool has no ready slot.
    pub fn checkout(
        &self,
        repo: &Path,
        board_id: &str,
        dest_path: &Path,
        branch: &str,
        base_commit: &str,
        git_env: &[(String, String)],
    ) -> Result<Option<PathBuf>, PoolError> {
        check_board_id(board_id)?;
        let git = Git::with_env(git_env.to_vec());
        let slot = {
            let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            slots.get_mut(board_id).and_then(VecDeque::pop_front)
        };
        let Some(slot) = slot else {
            return Ok(None);
        };
        if !slot.path.is_dir() {
            let _ = git.run(repo, &["worktree", "prune"]);
            return Ok(None);
        }
        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent).map_err(|source| PoolError::Io {
                context: format!("creating worktree parent {}", parent.display()),
                source,
            })?;
        }
        git.run(
            repo,
            &[
                "worktree",
                "move",
                slot.path.to_string_lossy().as_ref(),
                dest_path.to_string_lossy().as_ref(),
            ],
        )?;
        // Switch onto the new run branch at the requested base commit (even if base advanced slightly since refill).
        git.run(dest_path, &["checkout", "-q", "-b", branch, base_commit])?;
        let git_dir = git.text(dest_path, &["rev-parse", "--git-dir"])?;
        let git_dir_path = PathBuf::from(git_dir);
        let resolved = if git_dir_path.is_absolute() {
            git_dir_path
        } else {
            dest_path.join(git_dir_path)
        };
        let _ = slot.base_commit;
        Ok(Some(resolved))
    }

    /// Removes all standby slots for `board_id` and prunes git's worktree records.
    pub fn prune_board(
        &self,
        repo: &Path,
        board_id: &str,
        git_env: &[(String, String)],
    ) -> Result<(), PoolError> {
        check_board_id(board_id)?;
        let git = Git::with_env(git_env.to_vec());
        let drained: Vec<WarmSlot> = {
            let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            slots
                .remove(board_id)
                .map(|q| q.into_iter().collect())
                .unwrap_or_default()
        };
        for slot in drained {
            if slot.path.exists() {
                let _ = fs::remove_dir_all(&slot.path);
            }
        }
        let _ = git.run(repo, &["worktree", "prune"]);
        Ok(())
    }
}
