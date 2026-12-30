//! Observes whether a branch's work has landed on a line's ref in a real git repository (0.4; revision 22).
//!
//! Three rules are checked in order:
//! 1. **Ancestry** (`LandedBy::Ancestry`): `branch` is an ancestor of `line_ref` (fast-forward or merge commit).
//! 2. **Patch** (`LandedBy::Patch`): every commit returned by `git cherry <line_ref> <branch>` already has an
//!    equivalent patch on `line_ref` (rebase or cherry-pick).
//! 3. **Inferred** (`LandedBy::Inferred`): the branch touched at least one file since its merge base with `line_ref`,
//!    and `git merge-tree --write-tree <line_ref> <branch>` merges cleanly to `line_ref`'s own tree (squash).

use crate::workspace::{Git, MergeCheck, WorkspaceError};
use collide_core::engine::{LandedBy, ObservedBranch};
use std::collections::BTreeSet;
use std::path::Path;

/// What to inspect when checking whether a branch landed on a line's ref.
#[derive(Debug, Clone)]
pub struct BranchCheck<'a> {
    /// Any checkout of the repository where refs can be read.
    pub repo: &'a Path,
    /// The target ref on the line (e.g. `main` or `refs/heads/main`).
    pub line_ref: &'a str,
    /// The task's branch ref or commit.
    pub branch: &'a str,
    /// The commit where the branch started, if known. Distinguishes an empty branch from one that landed.
    pub base: Option<&'a str>,
    /// The branch's checked-out worktree, if it still exists, to inspect uncommitted changes.
    pub worktree: Option<&'a Path>,
    /// The recorded git directory of `worktree`, passed to [`Git::for_worktree`] so a planted `.git` file is ignored.
    pub git_dir: Option<&'a Path>,
    /// Task key associated with this branch/worktree, if known.
    pub task: Option<String>,
}

/// Checks `branch` against `line_ref` in `repo` and returns an [`ObservedBranch`] for `collide_core::engine::observe_landing`.
pub fn observe_branch(check: &BranchCheck<'_>) -> Result<ObservedBranch, WorkspaceError> {
    let git = Git::with_env(Vec::new());
    let uncommitted_files = match check.worktree {
        Some(worktree) => {
            let tree_git = match check.git_dir {
                Some(git_dir) => git.for_worktree(worktree, git_dir),
                None => git.clone(),
            };
            read_uncommitted_files(&tree_git, worktree)?
        }
        None => Vec::new(),
    };

    // If the starting commit is known and the branch has no commits past it, nothing has landed on this branch.
    if let Some(base) = check.base {
        let count = rev_list_count(&git, check.repo, &format!("{base}..{}", check.branch))?;
        if count == 0 {
            let size = format_size(0, &uncommitted_files, None);
            return Ok(ObservedBranch {
                branch: check.branch.to_string(),
                task: check.task.clone(),
                landed: None,
                changed_files: Vec::new(),
                uncommitted_files,
                unlanded_commits: 0,
                size,
            });
        }
    }

    // 1. Ancestry: fast-forward or merge commit.
    if is_ancestor(&git, check.repo, check.branch, check.line_ref)? {
        let changed_files = ancestry_changed_files(&git, check.repo, check)?;
        let size = format_size(0, &uncommitted_files, None);
        return Ok(ObservedBranch {
            branch: check.branch.to_string(),
            task: check.task.clone(),
            landed: Some(LandedBy::Ancestry),
            changed_files,
            uncommitted_files,
            unlanded_commits: 0,
            size,
        });
    }

    let merge_base = git.text(check.repo, &["merge-base", check.line_ref, check.branch])?;
    let range = format!("{merge_base}..{}", check.branch);

    // 2. Patch: every commit on the branch has an equivalent patch on `line_ref` (rebase or cherry-pick).
    let cherry = read_cherry(&git, check.repo, check.line_ref, check.branch)?;
    if cherry.total > 0 && cherry.unmatched == 0 {
        let changed_files = diff_name_only(&git, check.repo, &merge_base, check.branch)?;
        let size = format_size(0, &uncommitted_files, None);
        return Ok(ObservedBranch {
            branch: check.branch.to_string(),
            task: check.task.clone(),
            landed: Some(LandedBy::Patch),
            changed_files,
            uncommitted_files,
            unlanded_commits: 0,
            size,
        });
    }

    // 3. Inferred: the branch changed at least one file and merging it into `line_ref` yields `line_ref`'s tree.
    let touched = diff_name_only(&git, check.repo, &merge_base, check.branch)?;
    if !touched.is_empty()
        && git.merge_check(check.repo, check.line_ref, check.branch)? == MergeCheck::InBase
    {
        let size = format_size(0, &uncommitted_files, None);
        return Ok(ObservedBranch {
            branch: check.branch.to_string(),
            task: check.task.clone(),
            landed: Some(LandedBy::Inferred),
            changed_files: touched,
            uncommitted_files,
            unlanded_commits: 0,
            size,
        });
    }

    let unlanded_commits = if cherry.total > 0 {
        cherry.unmatched
    } else {
        rev_list_count(&git, check.repo, &format!("{}..{}", check.line_ref, check.branch))?
    };
    let shortstat = git
        .text(check.repo, &["diff", "--shortstat", &range])
        .ok()
        .filter(|s| !s.is_empty());
    let size = format_size(unlanded_commits, &uncommitted_files, shortstat.as_deref());

    Ok(ObservedBranch {
        branch: check.branch.to_string(),
        task: check.task.clone(),
        landed: None,
        changed_files: Vec::new(),
        uncommitted_files,
        unlanded_commits,
        size,
    })
}

struct CherryCounts {
    total: u64,
    unmatched: u64,
}

fn read_cherry(
    git: &Git,
    repo: &Path,
    line_ref: &str,
    branch: &str,
) -> Result<CherryCounts, WorkspaceError> {
    let text = git.text(repo, &["cherry", line_ref, branch])?;
    let mut total = 0u64;
    let mut unmatched = 0u64;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(_sha) = trimmed.strip_prefix("+ ") {
            total += 1;
            unmatched += 1;
        } else if let Some(_sha) = trimmed.strip_prefix("- ") {
            total += 1;
        }
    }
    Ok(CherryCounts { total, unmatched })
}

fn rev_list_count(git: &Git, repo: &Path, range: &str) -> Result<u64, WorkspaceError> {
    let text = git.text(repo, &["rev-list", "--count", range])?;
    text.parse::<u64>().map_err(|error| WorkspaceError::Git {
        args: format!("rev-list --count {range}"),
        stderr: format!("the count is not a number: {error}"),
    })
}

fn is_ancestor(
    git: &Git,
    repo: &Path,
    ancestor: &str,
    descendant: &str,
) -> Result<bool, WorkspaceError> {
    let args = ["merge-base", "--is-ancestor", ancestor, descendant];
    let output = git
        .command(repo, &args)
        .output()
        .map_err(WorkspaceError::GitMissing)?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(WorkspaceError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        }),
    }
}

fn ancestry_changed_files(
    git: &Git,
    repo: &Path,
    check: &BranchCheck<'_>,
) -> Result<Vec<String>, WorkspaceError> {
    // If the branch entered `line_ref` via a merge commit, diff `M^1..M` so merge conflict resolutions count too.
    let range = format!("{}..{}", check.branch, check.line_ref);
    let merges = git.text(
        repo,
        &[
            "rev-list",
            "--merges",
            "--first-parent",
            "--ancestry-path",
            "--reverse",
            &range,
        ],
    )?;
    if let Some(merge_commit) = merges.lines().map(str::trim).find(|line| !line.is_empty()) {
        let first_parent = format!("{merge_commit}^1");
        // Only treat `M` as the merge that landed `branch` when `branch` was not already in `M^1`.
        // (Otherwise `branch` was fast-forwarded onto `line_ref` before an unrelated merge happened later.)
        if !is_ancestor(git, repo, check.branch, &first_parent)? {
            return diff_name_only(git, repo, &first_parent, merge_commit);
        }
    }
    // Otherwise it was a fast-forward merge.
    if let Some(base) = check.base {
        return diff_name_only(git, repo, base, check.branch);
    }
    let bytes = git.run(
        repo,
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "-z", check.branch],
    )?;
    Ok(parse_nul_paths(&bytes))
}

fn diff_name_only(
    git: &Git,
    repo: &Path,
    from: &str,
    to: &str,
) -> Result<Vec<String>, WorkspaceError> {
    let bytes = git.run(repo, &["diff", "--name-only", "--no-renames", "-z", from, to])?;
    Ok(parse_nul_paths(&bytes))
}

fn parse_nul_paths(bytes: &[u8]) -> Vec<String> {
    let mut paths = BTreeSet::new();
    for field in bytes.split(|byte| *byte == 0) {
        if !field.is_empty() {
            paths.insert(String::from_utf8_lossy(field).into_owned());
        }
    }
    paths.into_iter().collect()
}

fn read_uncommitted_files(git: &Git, worktree: &Path) -> Result<Vec<String>, WorkspaceError> {
    let bytes = git.run(
        worktree,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let mut files = BTreeSet::new();
    let mut fields = bytes.split(|byte| *byte == 0);
    while let Some(entry) = fields.next() {
        if entry.len() < 4 {
            continue;
        }
        let status = &entry[..2];
        let path = String::from_utf8_lossy(&entry[3..]).into_owned();
        if !path.is_empty() {
            files.insert(path);
        }
        // In porcelain -z, renames and copies follow with a second NUL-terminated source path.
        if status.contains(&b'R') || status.contains(&b'C') {
            let _ = fields.next();
        }
    }
    Ok(files.into_iter().collect())
}

fn format_size(unlanded_commits: u64, uncommitted_files: &[String], shortstat: Option<&str>) -> String {
    let mut parts = Vec::new();
    if unlanded_commits > 0 {
        let word = if unlanded_commits == 1 {
            "commit"
        } else {
            "commits"
        };
        parts.push(format!("{unlanded_commits} {word}"));
    }
    if let Some(stat) = shortstat {
        parts.push(stat.to_string());
    }
    if !uncommitted_files.is_empty() {
        let count = uncommitted_files.len();
        let word = if count == 1 { "file" } else { "files" };
        parts.push(format!("{count} uncommitted {word}"));
    }
    parts.join(", ")
}
