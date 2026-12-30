//! Turn-end check of the main checkout for the Desk (ts-0460-db; 0.11, The Desk).
//!
//! At the start of a turn (and when the Desk opens), [`DeskWatch`] records a read-only snapshot of the checkout's
//! `HEAD` and dirty files. At the end of the turn, [`DeskWatch::end_turn`] compares the checkout against that
//! baseline, minus Collide's own commits (`record`, `integrate`) and uncommitted provider writes recorded during the
//! turn, and returns every changed file with its unified diff. It leaves every file, the index, and `.git/` untouched.
//!
//! Commit exclusions match by exact commit object id recorded by Collide, never by commit message text.
//!
//! Collide cannot tell a person's own edits made during the turn apart from the Desk's, and [`DeskTurnReport::note`]
//! says so.

use crate::run_diff::{MAX_FILES, MAX_PATCH_BYTES};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// Explanation carried on every non-empty [`DeskTurnReport`].
pub const TURN_CHECK_NOTE: &str =
    "Collide cannot tell your own edits made during the turn apart, and reverted nothing.";

/// Bytes scanned for NUL to classify a file as binary (matching git's heuristic).
const BINARY_SCAN_BYTES: usize = 8000;

/// Maximum paths passed to a single `git` invocation to stay well below argv limits.
const PATH_CHUNK: usize = 100;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Kind of change detected for one file during a Desk turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeskChangeKind {
    Added,
    Modified,
    Deleted,
    TypeChanged,
}

impl DeskChangeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DeskChangeKind::Added => "added",
            DeskChangeKind::Modified => "modified",
            DeskChangeKind::Deleted => "deleted",
            DeskChangeKind::TypeChanged => "type changed",
        }
    }
}

/// One file changed in the main checkout during a Desk turn, with its unified diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskFileDiff {
    pub path: String,
    pub status: DeskChangeKind,
    pub diff: String,
    pub truncated: bool,
}

/// Result of checking the main checkout at the end of a Desk turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskTurnReport {
    pub files: Vec<DeskFileDiff>,
    /// Number of additional changed files beyond [`MAX_FILES`].
    pub more: u32,
    pub note: String,
}

impl DeskTurnReport {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.more == 0
    }

    /// Formats the report as a Markdown body bounded by [`crate::events_feed::MAX_BODY_BYTES`].
    pub fn format_markdown(&self) -> String {
        self.format_markdown_within(crate::events_feed::MAX_BODY_BYTES)
    }

    /// Formats the report as a Markdown body that never exceeds `max_bytes` (on valid UTF-8 boundaries).
    ///
    /// When the full diffs exceed `max_bytes`, the note, changed file listing, and an explicit truncation indicator
    /// are preserved, followed by as much diff content as fits.
    pub fn format_markdown_within(&self, max_bytes: usize) -> String {
        let mut full = String::new();
        full.push_str(&self.note);
        for file in &self.files {
            full.push_str(&format!("\n\n### `{}` ({})\n\n", file.path, file.status.as_str()));
            full.push_str("```diff\n");
            full.push_str(&file.diff);
            if !file.diff.ends_with('\n') {
                full.push('\n');
            }
            full.push_str("```");
            if file.truncated {
                full.push_str("\n\n_Diff truncated._");
            }
        }
        if self.more > 0 {
            full.push_str(&format!("\n\nAnd {} more changed file(s).", self.more));
        }
        if full.len() <= max_bytes {
            return full;
        }

        const TRUNC_NOTICE: &str = "\n\n_Output truncated to fit event body limit._";
        const DIFF_TRUNC_SUFFIX: &str = "\n```\n\n_Diff truncated._";

        let mut footer = String::new();
        if self.more > 0 {
            footer.push_str(&format!("\n\nAnd {} more changed file(s).", self.more));
        }
        footer.push_str(TRUNC_NOTICE);

        let mut summary = String::new();
        summary.push_str(&self.note);
        if !self.files.is_empty() {
            summary.push_str("\n\nChanged files:");
            for file in &self.files {
                summary.push_str(&format!("\n- `{}` ({})", file.path, file.status.as_str()));
            }
        }

        if summary.len().saturating_add(footer.len()) > max_bytes {
            if footer.len() >= max_bytes {
                let (trimmed, _) =
                    truncate_utf8(TRUNC_NOTICE.trim_start().to_string(), max_bytes);
                return trimmed;
            }
            let (mut out, _) = truncate_utf8(summary, max_bytes - footer.len());
            out.push_str(&footer);
            return out;
        }

        let mut out = summary;
        let budget = max_bytes - footer.len();
        for file in &self.files {
            let prefix = format!(
                "\n\n### `{}` ({})\n\n```diff\n",
                file.path,
                file.status.as_str()
            );
            let mut body = file.diff.clone();
            if !body.ends_with('\n') {
                body.push('\n');
            }
            let full_suffix = if file.truncated {
                "```\n\n_Diff truncated._"
            } else {
                "```"
            };
            let full_len = prefix.len() + body.len() + full_suffix.len();
            if out.len() + full_len <= budget {
                out.push_str(&prefix);
                out.push_str(&body);
                out.push_str(full_suffix);
                continue;
            }
            let min_needed = prefix.len() + DIFF_TRUNC_SUFFIX.len();
            if out.len() + min_needed < budget {
                let avail = budget - out.len() - min_needed;
                let (mut snippet, _) = truncate_utf8(file.diff.clone(), avail);
                while snippet.ends_with('\n') {
                    snippet.pop();
                }
                if !snippet.is_empty() {
                    out.push_str(&prefix);
                    out.push_str(&snippet);
                    out.push_str(DIFF_TRUNC_SUFFIX);
                }
            }
            break;
        }
        out.push_str(&footer);
        debug_assert!(out.len() <= max_bytes);
        out
    }
}

#[derive(Default)]
struct GateState {
    in_flight: BTreeMap<PathBuf, usize>,
    checking: BTreeSet<PathBuf>,
}

/// Synchronizes Collide's own checkout mutations (`record`, `integrate`, `promote`, provider writes) with
/// [`DeskWatch::end_turn`] checks so the turn watcher never inspects a checkout between a mutation and its
/// `note_own_*` registration (ts-0460-db).
///
/// Re-entrant for nested mutations on the same checkout: `enter` only waits while a read-only turn check is
/// actively running on that checkout (when `in_flight == 0`).
#[derive(Default)]
pub struct DeskMutationGate {
    state: Mutex<GateState>,
    cv: Condvar,
}

impl DeskMutationGate {
    /// Marks a Collide mutation in progress on `checkout` until the returned guard is dropped.
    pub fn enter(self: &Arc<Self>, checkout: &Path) -> DeskMutationGuard {
        let key = crate::write_guard::canonical(checkout);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while state.checking.contains(&key) {
            state = self.cv.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        *state.in_flight.entry(key.clone()).or_insert(0) += 1;
        DeskMutationGuard {
            gate: Arc::clone(self),
            key,
        }
    }

    /// Waits for all in-flight Collide mutations (and any concurrent check) on `checkout` to finish,
    /// then holds off new mutations until the returned guard is dropped.
    pub fn begin_check(self: &Arc<Self>, checkout: &Path) -> DeskCheckGuard {
        let key = crate::write_guard::canonical(checkout);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while state.in_flight.contains_key(&key) || state.checking.contains(&key) {
            state = self.cv.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        state.checking.insert(key.clone());
        DeskCheckGuard {
            gate: Arc::clone(self),
            key,
        }
    }
}

/// Guard returned by [`DeskMutationGate::enter`].
pub struct DeskMutationGuard {
    gate: Arc<DeskMutationGate>,
    key: PathBuf,
}

impl Drop for DeskMutationGuard {
    fn drop(&mut self) {
        let mut state = self.gate.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut became_idle = false;
        if let Some(count) = state.in_flight.get_mut(&self.key) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                became_idle = true;
            }
        }
        if became_idle {
            state.in_flight.remove(&self.key);
            self.gate.cv.notify_all();
        }
    }
}

/// Guard returned by [`DeskMutationGate::begin_check`].
pub struct DeskCheckGuard {
    gate: Arc<DeskMutationGate>,
    key: PathBuf,
}

impl Drop for DeskCheckGuard {
    fn drop(&mut self) {
        let mut state = self.gate.state.lock().unwrap_or_else(|e| e.into_inner());
        state.checking.remove(&self.key);
        self.gate.cv.notify_all();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FileState {
    Absent,
    File {
        oid: String,
        size: u64,
        /// True when `oid` was read from a git commit/tree and therefore exists in `.git/objects`.
        /// False for unpersisted worktree hashes (e.g. pre-turn dirty files or own writes above [`MAX_PATCH_BYTES`]).
        in_git: bool,
        /// Cached only for baseline dirty files and own uncommitted writes up to [`MAX_PATCH_BYTES`],
        /// so diffs against a person's earlier edit need not write to `.git/objects`.
        bytes: Option<Vec<u8>>,
    },
    Symlink {
        target: String,
    },
    Other,
}

impl FileState {
    fn same_content(&self, other: &FileState) -> bool {
        match (self, other) {
            (FileState::Absent, FileState::Absent) => true,
            (FileState::File { oid: a, .. }, FileState::File { oid: b, .. }) => a == b,
            (FileState::Symlink { target: a }, FileState::Symlink { target: b }) => a == b,
            (FileState::Other, FileState::Other) => true,
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
struct CheckoutSnapshot {
    head: Option<String>,
    /// Dirty paths (tracked modified/deleted/staged and untracked non-ignored) captured before the turn.
    dirty: BTreeMap<String, FileState>,
}

/// Watches one board's main checkout across Desk turns.
pub struct DeskWatch {
    root: PathBuf,
    git_env: Vec<(String, String)>,
    baseline: CheckoutSnapshot,
    /// Full commit object ids of Collide's own commits (`record`, `integrate`) during the current turn.
    own_commits: BTreeSet<String>,
    /// Post-write working-tree state of Collide's own uncommitted writes during the current turn.
    own_writes: BTreeMap<String, FileState>,
}

impl DeskWatch {
    /// Captures the initial baseline snapshot of `root` without modifying it.
    pub fn start(root: &Path) -> Result<Self, String> {
        Self::with_git_env(root, Vec::new())
    }

    /// Captures the initial baseline snapshot of `root` with extra git environment variables.
    pub fn with_git_env(root: &Path, git_env: Vec<(String, String)>) -> Result<Self, String> {
        let baseline = snapshot_checkout(root, &git_env)?;
        Ok(Self {
            root: root.to_path_buf(),
            git_env,
            baseline,
            own_commits: BTreeSet::new(),
            own_writes: BTreeMap::new(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Records a commit created by Collide itself (such as `record`) so its changes are not flagged.
    ///
    /// Resolves short or full commit ids to the full object id. Any pending uncommitted own write for a file
    /// touched by this commit is cleared, because the commit now supersedes it.
    pub fn note_own_commit(&mut self, commit: &str) -> Result<(), String> {
        let full = resolve_commit(&self.root, &self.git_env, commit)?;
        let touched = commit_touched_paths(&self.root, &self.git_env, &full)?;
        for path in touched {
            self.own_writes.remove(&path);
        }
        self.own_commits.insert(full);
        Ok(())
    }

    /// Records every commit introduced between `before` and `after` (such as an `integrate` merge, whether
    /// fast-forward or a merge commit) as Collide's own.
    pub fn note_own_merge(&mut self, before: &str, after: &str) -> Result<(), String> {
        let from = resolve_commit(&self.root, &self.git_env, before)?;
        let to = resolve_commit(&self.root, &self.git_env, after)?;
        if from == to {
            return Ok(());
        }
        let commits = commits_between(&self.root, &self.git_env, Some(&from), Some(&to))?;
        for full in commits {
            let touched = commit_touched_paths(&self.root, &self.git_env, &full)?;
            for path in touched {
                self.own_writes.remove(&path);
            }
            self.own_commits.insert(full);
        }
        Ok(())
    }

    /// Records the current working-tree state of files Collide just wrote without committing yet.
    pub fn note_own_write(&mut self, files: &[String]) -> Result<(), String> {
        let safe: Vec<String> = files
            .iter()
            .filter(|f| is_safe_relative_path(f))
            .cloned()
            .collect();
        if safe.is_empty() {
            return Ok(());
        }
        let states = read_worktree_states(&self.root, &self.git_env, &safe, true)?;
        for (path, state) in states {
            self.own_writes.insert(path, state);
        }
        Ok(())
    }

    /// Checks the main checkout at the end of a Desk turn, leaving all files untouched.
    ///
    /// Advances the baseline to the current checkout state and clears turn-scoped own-commit/write records.
    pub fn end_turn(&mut self) -> Result<DeskTurnReport, String> {
        let end_head = current_head(&self.root, &self.git_env)?;
        let end_dirty_paths = status_paths(&self.root, &self.git_env)?;
        let commits = commits_between(
            &self.root,
            &self.git_env,
            self.baseline.head.as_deref(),
            end_head.as_deref(),
        )?;

        let mut committed_paths: BTreeSet<String> = BTreeSet::new();
        if let (Some(from), Some(to)) = (self.baseline.head.as_deref(), end_head.as_deref())
            && from != to
        {
            committed_paths.extend(tree_diff_paths(&self.root, &self.git_env, from, to)?);
        }
        let mut own_commit_touched: Vec<(String, BTreeSet<String>)> = Vec::new();
        for commit in &commits {
            let touched = commit_touched_paths(&self.root, &self.git_env, commit)?;
            committed_paths.extend(touched.iter().cloned());
            if self.own_commits.contains(commit) {
                own_commit_touched.push((commit.clone(), touched));
            }
        }

        let mut candidates: BTreeSet<String> = BTreeSet::new();
        candidates.extend(self.baseline.dirty.keys().cloned());
        candidates.extend(end_dirty_paths.iter().cloned());
        candidates.extend(committed_paths);
        candidates.extend(self.own_writes.keys().cloned());

        let candidate_vec: Vec<String> = candidates.iter().cloned().collect();
        let baseline_blobs = match &self.baseline.head {
            Some(head) if !candidate_vec.is_empty() => {
                commit_blobs(&self.root, &self.git_env, head, &candidate_vec)?
            }
            _ => BTreeMap::new(),
        };

        // Start each candidate's expected state from the pre-turn state (dirty edit wins over baseline HEAD).
        let mut expected: BTreeMap<String, FileState> = BTreeMap::new();
        for path in &candidate_vec {
            let state = if let Some(dirty) = self.baseline.dirty.get(path) {
                dirty.clone()
            } else if let Some(blob) = baseline_blobs.get(path) {
                blob.to_file_state(&self.root, &self.git_env)?
            } else {
                FileState::Absent
            };
            expected.insert(path.clone(), state);
        }

        // Replay only Collide's own commits in chronological order.
        for (commit, touched) in &own_commit_touched {
            if touched.is_empty() {
                continue;
            }
            let touched_vec: Vec<String> = touched.iter().cloned().collect();
            let blobs = commit_blobs(&self.root, &self.git_env, commit, &touched_vec)?;
            for path in &touched_vec {
                let state = match blobs.get(path) {
                    Some(entry) => entry.to_file_state(&self.root, &self.git_env)?,
                    None => FileState::Absent,
                };
                expected.insert(path.clone(), state);
            }
        }

        // Apply any uncommitted Collide writes that happened after the last own commit touching each file.
        for (path, state) in &self.own_writes {
            expected.insert(path.clone(), state.clone());
        }

        let actual_states = read_worktree_states(&self.root, &self.git_env, &candidate_vec, false)?;

        let mut files = Vec::new();
        let mut more = 0u32;
        for path in &candidate_vec {
            let exp = expected.get(path).unwrap_or(&FileState::Absent);
            let act = actual_states.get(path).unwrap_or(&FileState::Absent);
            if exp.same_content(act) {
                continue;
            }
            if files.len() >= MAX_FILES {
                more = more.saturating_add(1);
                continue;
            }
            let (status, diff, truncated) =
                build_diff(&self.root, &self.git_env, path, exp, act)?;
            files.push(DeskFileDiff {
                path: path.clone(),
                status,
                diff,
                truncated,
            });
        }

        // Advance baseline to the current state so flagged files are not re-flagged on an unchanged next turn.
        let end_dirty_vec: Vec<String> = end_dirty_paths.into_iter().collect();
        let end_dirty = read_worktree_states(&self.root, &self.git_env, &end_dirty_vec, true)?;
        self.baseline = CheckoutSnapshot {
            head: end_head,
            dirty: end_dirty,
        };
        self.own_commits.clear();
        self.own_writes.clear();

        Ok(DeskTurnReport {
            files,
            more,
            note: TURN_CHECK_NOTE.to_string(),
        })
    }
}

/// Returns true when a Claude Code session transcript JSONL line marks the end of an assistant turn.
pub fn is_turn_end_line(line: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
        return false;
    };
    match value.get("type").and_then(serde_json::Value::as_str) {
        Some("result") => true,
        Some("system") => value.get("subtype").and_then(serde_json::Value::as_str) == Some("turn_duration"),
        Some("assistant") => matches!(
            value
                .get("message")
                .and_then(|m| m.get("stop_reason"))
                .and_then(serde_json::Value::as_str),
            Some("end_turn" | "max_tokens" | "refusal" | "stop_sequence")
        ),
        _ => false,
    }
}

fn is_safe_relative_path(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn git_cmd(root: &Path, git_env: &[(String, String)]) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .arg("--no-optional-locks")
        .args(["-c", "core.quotepath=false"]);
    for (k, v) in git_env {
        cmd.env(k, v);
    }
    cmd
}

fn git_stdout(root: &Path, git_env: &[(String, String)], args: &[&str]) -> Result<Vec<u8>, String> {
    let out = git_cmd(root, git_env)
        .args(args)
        .output()
        .map_err(|e| format!("could not run `git`: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(out.stdout)
}

fn current_head(root: &Path, git_env: &[(String, String)]) -> Result<Option<String>, String> {
    let out = git_cmd(root, git_env)
        .args(["rev-parse", "--verify", "-q", "HEAD"])
        .output()
        .map_err(|e| format!("could not run `git`: {e}"))?;
    if !out.status.success() {
        return Ok(None);
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok((!sha.is_empty()).then_some(sha))
}

fn resolve_commit(root: &Path, git_env: &[(String, String)], commit: &str) -> Result<String, String> {
    let spec = format!("{commit}^{{commit}}");
    let out = git_stdout(root, git_env, &["rev-parse", "--verify", &spec])?;
    let sha = String::from_utf8_lossy(&out).trim().to_string();
    if sha.is_empty() {
        return Err(format!("could not resolve commit `{commit}`"));
    }
    Ok(sha)
}

fn status_paths(root: &Path, git_env: &[(String, String)]) -> Result<BTreeSet<String>, String> {
    let raw = git_stdout(
        root,
        git_env,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
        ],
    )?;
    let mut paths = BTreeSet::new();
    for entry in raw.split(|b| *b == 0) {
        if let Some(path_bytes) = entry.get(3..) {
            let path = String::from_utf8_lossy(path_bytes).into_owned();
            if is_safe_relative_path(&path) {
                paths.insert(path);
            }
        }
    }
    Ok(paths)
}

fn commits_between(
    root: &Path,
    git_env: &[(String, String)],
    from: Option<&str>,
    to: Option<&str>,
) -> Result<Vec<String>, String> {
    let Some(to) = to else {
        return Ok(Vec::new());
    };
    if from == Some(to) {
        return Ok(Vec::new());
    }
    let out = match from {
        Some(from) => {
            let exclude = format!("^{from}");
            git_stdout(
                root,
                git_env,
                &["rev-list", "--first-parent", "--reverse", &exclude, to],
            )?
        }
        None => git_stdout(root, git_env, &["rev-list", "--first-parent", "--reverse", to])?,
    };
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect())
}

fn tree_diff_paths(
    root: &Path,
    git_env: &[(String, String)],
    from: &str,
    to: &str,
) -> Result<BTreeSet<String>, String> {
    let raw = git_stdout(
        root,
        git_env,
        &[
            "diff-tree",
            "-r",
            "--name-only",
            "-z",
            "--no-renames",
            from,
            to,
        ],
    )?;
    let mut paths = BTreeSet::new();
    for entry in raw.split(|b| *b == 0) {
        if entry.is_empty() {
            continue;
        }
        let path = String::from_utf8_lossy(entry).into_owned();
        if is_safe_relative_path(&path) {
            paths.insert(path);
        }
    }
    Ok(paths)
}

fn commit_touched_paths(
    root: &Path,
    git_env: &[(String, String)],
    commit: &str,
) -> Result<BTreeSet<String>, String> {
    let raw = git_stdout(
        root,
        git_env,
        &[
            "diff-tree",
            "--no-commit-id",
            "--name-only",
            "-r",
            "-z",
            "-m",
            "--root",
            "--first-parent",
            "--no-renames",
            commit,
        ],
    )?;
    let mut paths = BTreeSet::new();
    for entry in raw.split(|b| *b == 0) {
        if entry.is_empty() {
            continue;
        }
        let path = String::from_utf8_lossy(entry).into_owned();
        if is_safe_relative_path(&path) {
            paths.insert(path);
        }
    }
    Ok(paths)
}

#[derive(Debug, Clone)]
struct TreeEntry {
    mode: String,
    oid: String,
}

impl TreeEntry {
    fn to_file_state(
        &self,
        root: &Path,
        git_env: &[(String, String)],
    ) -> Result<FileState, String> {
        if self.mode == "120000" {
            let raw = git_stdout(root, git_env, &["cat-file", "-p", &self.oid])?;
            let target = String::from_utf8_lossy(&raw).into_owned();
            Ok(FileState::Symlink { target })
        } else {
            Ok(FileState::File {
                oid: self.oid.clone(),
                size: 0,
                in_git: true,
                bytes: None,
            })
        }
    }
}

fn commit_blobs(
    root: &Path,
    git_env: &[(String, String)],
    commit: &str,
    paths: &[String],
) -> Result<BTreeMap<String, TreeEntry>, String> {
    let mut map = BTreeMap::new();
    for chunk in paths.chunks(PATH_CHUNK) {
        let mut cmd = git_cmd(root, git_env);
        cmd.arg("--literal-pathspecs")
            .args(["ls-tree", "-z", commit, "--"])
            .args(chunk);
        let out = cmd
            .output()
            .map_err(|e| format!("could not run `git`: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        for entry in out.stdout.split(|b| *b == 0) {
            if entry.is_empty() {
                continue;
            }
            let Ok(text) = std::str::from_utf8(entry) else {
                continue;
            };
            let Some((meta, path)) = text.split_once('\t') else {
                continue;
            };
            let mut parts = meta.split_whitespace();
            let Some(mode) = parts.next() else {
                continue;
            };
            let Some(kind) = parts.next() else {
                continue;
            };
            let Some(oid) = parts.next() else {
                continue;
            };
            if kind == "blob" {
                map.insert(
                    path.to_string(),
                    TreeEntry {
                        mode: mode.to_string(),
                        oid: oid.to_string(),
                    },
                );
            }
        }
    }
    Ok(map)
}

fn snapshot_checkout(
    root: &Path,
    git_env: &[(String, String)],
) -> Result<CheckoutSnapshot, String> {
    let head = current_head(root, git_env)?;
    let dirty_paths: Vec<String> = status_paths(root, git_env)?.into_iter().collect();
    let dirty = read_worktree_states(root, git_env, &dirty_paths, true)?;
    Ok(CheckoutSnapshot { head, dirty })
}

fn read_worktree_states(
    root: &Path,
    git_env: &[(String, String)],
    paths: &[String],
    cache_bytes: bool,
) -> Result<BTreeMap<String, FileState>, String> {
    let mut result = BTreeMap::new();
    let mut regular: Vec<(String, u64)> = Vec::new();
    for path in paths {
        let full = root.join(path);
        match fs::symlink_metadata(&full) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                result.insert(path.clone(), FileState::Absent);
            }
            Err(e) => {
                return Err(format!("could not inspect `{}`: {e}", full.display()));
            }
            Ok(meta) => {
                let ft = meta.file_type();
                if ft.is_symlink() {
                    let target = fs::read_link(&full)
                        .map_err(|e| format!("could not read link `{}`: {e}", full.display()))?
                        .to_string_lossy()
                        .into_owned();
                    result.insert(path.clone(), FileState::Symlink { target });
                } else if ft.is_file() {
                    regular.push((path.clone(), meta.len()));
                } else {
                    result.insert(path.clone(), FileState::Other);
                }
            }
        }
    }

    for chunk in regular.chunks(PATH_CHUNK) {
        let mut cmd = git_cmd(root, git_env);
        cmd.arg("--literal-pathspecs")
            .args(["hash-object", "--no-filters", "--"]);
        for (path, _) in chunk {
            cmd.arg(path);
        }
        let out = cmd
            .output()
            .map_err(|e| format!("could not run `git`: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        let oids: Vec<&str> = std::str::from_utf8(&out.stdout)
            .map_err(|e| format!("git hash-object output was not UTF-8: {e}"))?
            .lines()
            .collect();
        if oids.len() != chunk.len() {
            return Err(format!(
                "git hash-object returned {} hashes for {} paths",
                oids.len(),
                chunk.len()
            ));
        }
        for ((path, size), oid) in chunk.iter().zip(oids) {
            let bytes = if cache_bytes && (*size as usize) <= MAX_PATCH_BYTES {
                fs::read(root.join(path)).ok()
            } else {
                None
            };
            result.insert(
                path.clone(),
                FileState::File {
                    oid: oid.trim().to_string(),
                    size: *size,
                    in_git: false,
                    bytes,
                },
            );
        }
    }
    Ok(result)
}

fn load_state_bytes(
    root: &Path,
    git_env: &[(String, String)],
    path: &str,
    state: &FileState,
    from_worktree: bool,
) -> Result<Option<Vec<u8>>, String> {
    match state {
        FileState::Absent => Ok(Some(Vec::new())),
        FileState::File { bytes: Some(b), .. } => Ok(Some(b.clone())),
        FileState::File { oid, in_git, .. } => {
            if from_worktree {
                fs::read(root.join(path))
                    .map(Some)
                    .map_err(|e| format!("could not read `{path}`: {e}"))
            } else if *in_git {
                let bytes = git_stdout(root, git_env, &["cat-file", "-p", oid])?;
                Ok(Some(bytes))
            } else {
                Ok(None)
            }
        }
        FileState::Symlink { target } => Ok(Some(target.as_bytes().to_vec())),
        FileState::Other => Ok(None),
    }
}

fn is_binary(bytes: &[u8]) -> bool {
    let limit = bytes.len().min(BINARY_SCAN_BYTES);
    bytes[..limit].contains(&0)
}

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new() -> Result<Self, String> {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "collide-desk-diff-{}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&dir)
            .map_err(|e| format!("could not create temp diff folder: {e}"))?;
        Ok(Self(dir))
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn truncate_utf8(mut text: String, limit: usize) -> (String, bool) {
    if text.len() <= limit {
        return (text, false);
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    (text, true)
}

fn normalize_diff_headers(raw: &str, path: &str, old_is_absent: bool, new_is_absent: bool) -> String {
    let old_label = if old_is_absent {
        "/dev/null".to_string()
    } else {
        format!("a/{path}")
    };
    let new_label = if new_is_absent {
        "/dev/null".to_string()
    } else {
        format!("b/{path}")
    };
    let mut lines = Vec::new();
    let mut replaced_git = false;
    let mut replaced_minus = false;
    let mut replaced_plus = false;
    for line in raw.lines() {
        if !replaced_git && line.starts_with("diff --git ") {
            lines.push(format!("diff --git a/{path} b/{path}"));
            replaced_git = true;
        } else if !replaced_minus && line.starts_with("--- ") {
            lines.push(format!("--- {old_label}"));
            replaced_minus = true;
        } else if !replaced_plus && line.starts_with("+++ ") {
            lines.push(format!("+++ {new_label}"));
            replaced_plus = true;
        } else {
            lines.push(line.to_string());
        }
    }
    let mut out = lines.join("\n");
    if raw.ends_with('\n') && !out.is_empty() {
        out.push('\n');
    }
    out
}

fn build_diff(
    root: &Path,
    git_env: &[(String, String)],
    path: &str,
    expected: &FileState,
    actual: &FileState,
) -> Result<(DeskChangeKind, String, bool), String> {
    let status = match (expected, actual) {
        (FileState::Absent, _) => DeskChangeKind::Added,
        (_, FileState::Absent) => DeskChangeKind::Deleted,
        (FileState::File { .. }, FileState::File { .. }) => DeskChangeKind::Modified,
        (FileState::Symlink { .. }, FileState::Symlink { .. }) => DeskChangeKind::Modified,
        _ => DeskChangeKind::TypeChanged,
    };

    if let (FileState::Symlink { target: old }, FileState::Symlink { target: new }) =
        (expected, actual)
    {
        let diff = format!(
            "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-{old}\n+{new}\n"
        );
        let (diff, truncated) = truncate_utf8(diff, MAX_PATCH_BYTES);
        return Ok((status, diff, truncated));
    }

    if let FileState::File {
        bytes: None,
        in_git: false,
        size,
        ..
    } = expected
    {
        let diff = if (*size as usize) > MAX_PATCH_BYTES {
            format!(
                "Diff unavailable: baseline file exceeded {MAX_PATCH_BYTES} bytes ({size} bytes).\n"
            )
        } else {
            format!("Diff unavailable: baseline file could not be cached ({size} bytes).\n")
        };
        return Ok((status, diff, true));
    }

    let old_bytes = load_state_bytes(root, git_env, path, expected, false)?;
    let new_bytes = load_state_bytes(root, git_env, path, actual, true)?;
    let (Some(old_bytes), Some(new_bytes)) = (old_bytes, new_bytes) else {
        return Ok((status, format!("File {}.\n", status.as_str()), false));
    };
    if is_binary(&old_bytes) || is_binary(&new_bytes) {
        return Ok((status, format!("Binary file {}.\n", status.as_str()), false));
    }

    let temp = TempDirGuard::new()?;
    let old_file = temp.0.join("old");
    let new_file = temp.0.join("new");
    fs::write(&old_file, &old_bytes).map_err(|e| format!("could not write temp diff file: {e}"))?;
    fs::write(&new_file, &new_bytes).map_err(|e| format!("could not write temp diff file: {e}"))?;

    let out = git_cmd(root, git_env)
        .args([
            "diff",
            "--no-index",
            "--no-ext-diff",
            "--no-textconv",
            "-u",
            "--",
        ])
        .arg(&old_file)
        .arg(&new_file)
        .output()
        .map_err(|e| format!("could not run `git diff`: {e}"))?;
    match out.status.code() {
        Some(0 | 1) => {}
        _ => {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let normalized = normalize_diff_headers(
        &raw,
        path,
        matches!(expected, FileState::Absent),
        matches!(actual, FileState::Absent),
    );
    let (diff, truncated) = truncate_utf8(normalized, MAX_PATCH_BYTES);
    Ok((status, diff, truncated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_claude_turn_end_lines() {
        assert!(is_turn_end_line(
            r#"{"type":"assistant","message":{"stop_reason":"end_turn"}}"#
        ));
        assert!(is_turn_end_line(
            r#"{"type":"assistant","message":{"stop_reason":"max_tokens"}}"#
        ));
        assert!(is_turn_end_line(r#"{"type":"result","subtype":"success"}"#));
        assert!(is_turn_end_line(
            r#"{"type":"system","subtype":"turn_duration"}"#
        ));

        assert!(!is_turn_end_line(
            r#"{"type":"assistant","message":{"stop_reason":null}}"#
        ));
        assert!(!is_turn_end_line(
            r#"{"type":"assistant","message":{"stop_reason":"tool_use"}}"#
        ));
        assert!(!is_turn_end_line(r#"{"type":"user","message":{}}"#));
        assert!(!is_turn_end_line("not json"));
    }

    #[test]
    fn normalizes_diff_headers_without_temp_paths() {
        let raw = "diff --git a//tmp/x/old b//tmp/x/new\nindex 111..222 100644\n--- a//tmp/x/old\n+++ b//tmp/x/new\n@@ -1 +1 @@\n-old\n+new\n";
        let got = normalize_diff_headers(raw, "src/lib.rs", false, false);
        assert!(got.contains("diff --git a/src/lib.rs b/src/lib.rs\n"));
        assert!(got.contains("--- a/src/lib.rs\n"));
        assert!(got.contains("+++ b/src/lib.rs\n"));
        assert!(!got.contains("/tmp/x/"));

        let added = normalize_diff_headers(raw, "new.txt", true, false);
        assert!(added.contains("--- /dev/null\n"));
        assert!(added.contains("+++ b/new.txt\n"));

        let deleted = normalize_diff_headers(raw, "gone.txt", false, true);
        assert!(deleted.contains("--- a/gone.txt\n"));
        assert!(deleted.contains("+++ /dev/null\n"));
    }

    #[test]
    fn rejects_paths_leaving_checkout() {
        assert!(is_safe_relative_path("src/lib.rs"));
        assert!(is_safe_relative_path("a"));
        assert!(!is_safe_relative_path(""));
        assert!(!is_safe_relative_path("../outside"));
        assert!(!is_safe_relative_path("a/../b"));
        assert!(!is_safe_relative_path("/abs/path"));
    }
}
