//! Atomic `record` commits on a line root with a per-line file lock and ref verification (0.4, 0.5; Stage 7).
//!
//! - Serializes concurrent `record` calls on one line root using an exclusive `flock` on
//!   `<git-common-dir>/collide-line.lock`.
//! - Refuses while the line root is in the middle of a rebase, merge, cherry-pick, revert or bisect. It does not
//!   wait: a caller that must (the daemon) keeps the write and its commit in the Queue (0.4, Root busy).
//! - Refuses when the line root is detached or off `expected_ref` (if specified), so a commit never lands on the wrong
//!   branch.
//! - Commits only the exact touched files via [`crate::commit::commit_files`], leaving unrelated working-tree edits
//!   and staged changes intact.

use crate::checkout::root_busy;
use crate::commit::commit_files;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

/// How many times `record_touched` retries when git reports `index.lock` is held.
const INDEX_LOCK_RETRIES: usize = 20;
const INDEX_LOCK_BACKOFF: Duration = Duration::from_millis(25);

fn is_index_lock_error(msg: &str) -> bool {
    msg.contains("index.lock")
        && (msg.contains("Unable to create")
            || msg.contains("File exists")
            || msg.contains("Another git process"))
}

/// Errors returned by [`record_touched`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordError {
    /// The line root is in the middle of `what` (`a rebase`, `a merge`, ...).
    Busy { what: &'static str },
    /// The line root is not on the expected branch/ref.
    WrongRef {
        expected: String,
        actual: Option<String>,
    },
    /// Lock acquisition or git inspection failed.
    Failed(String),
}

impl std::fmt::Display for RecordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecordError::Busy { what } => write!(
                f,
                "cannot record: {what} is in progress in the line root; finish or abort it, then record again"
            ),
            RecordError::WrongRef { expected, actual } => match actual {
                Some(branch) => write!(
                    f,
                    "cannot record: line root is on `{branch}`, expected `{expected}`"
                ),
                None => write!(
                    f,
                    "cannot record: line root HEAD is detached, expected `{expected}`"
                ),
            },
            RecordError::Failed(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for RecordError {}

/// An exclusive per-line lock held across a `record` commit (released on drop).
pub struct LineLock {
    _file: File,
}

impl LineLock {
    /// Acquires an exclusive blocking `flock` on `<git-common-dir>/collide-line.lock` for `line_root`.
    pub fn acquire(line_root: &Path) -> Result<Self, RecordError> {
        let common = git_common_dir(line_root)?;
        let lock_path = common.join("collide-line.lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(|e| {
                RecordError::Failed(format!(
                    "could not open line lock `{}`: {e}",
                    lock_path.display()
                ))
            })?;
        if let Err(error) = file.lock() {
            return Err(RecordError::Failed(format!(
                "could not acquire line lock `{}`: {error}",
                lock_path.display(),
            )));
        }
        Ok(Self { _file: file })
    }
}

fn git_common_dir(dir: &Path) -> Result<PathBuf, RecordError> {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["rev-parse", "--git-common-dir"])
        .output()
        .map_err(|e| RecordError::Failed(format!("could not run `git`: {e}")))?;
    if !out.status.success() {
        return Err(RecordError::Failed(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let p = PathBuf::from(raw);
    Ok(if p.is_absolute() { p } else { dir.join(p) })
}

fn current_branch(dir: &Path) -> Result<Option<String>, RecordError> {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["symbolic-ref", "--quiet", "--short", "HEAD"])
        .output()
        .map_err(|e| RecordError::Failed(format!("could not run `git`: {e}")))?;
    if out.status.success() {
        let branch = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if branch.is_empty() {
            None
        } else {
            Some(branch)
        })
    } else {
        Ok(None)
    }
}

/// Refuses when `line_root` is not on the branch `expected`, or is on none.
pub fn check_ref(line_root: &Path, expected: &str) -> Result<(), RecordError> {
    let actual = current_branch(line_root)?;
    if actual.as_deref() == Some(expected) {
        return Ok(());
    }
    Err(RecordError::WrongRef {
        expected: expected.to_string(),
        actual,
    })
}

/// Acquires the line lock on `line_root`, checks that `line_root` is not busy and is on `expected_ref` (if `Some`), and commits
/// exactly `touched_files` with `message`, returning the short commit hash.
pub fn record_touched(
    line_root: &Path,
    expected_ref: Option<&str>,
    touched_files: &[String],
    message: &str,
) -> Result<String, RecordError> {
    let _lock = LineLock::acquire(line_root)?;
    // Busy comes first: a rebase or a bisect also detaches `HEAD`.
    if let Some(what) =
        root_busy(&[], line_root).map_err(|error| RecordError::Failed(error.to_string()))?
    {
        return Err(RecordError::Busy { what });
    }
    if let Some(expected) = expected_ref {
        check_ref(line_root, expected)?;
    }
    let mut attempt = 0;
    loop {
        match commit_files(line_root, touched_files, message) {
            Ok(hash) => return Ok(hash),
            Err(msg) if is_index_lock_error(&msg) && attempt < INDEX_LOCK_RETRIES => {
                attempt += 1;
                thread::sleep(INDEX_LOCK_BACKOFF);
            }
            Err(msg) => return Err(RecordError::Failed(msg)),
        }
    }
}
