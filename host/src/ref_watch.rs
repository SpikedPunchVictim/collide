//! The refs of the main checkout, read at a run's launch and again at its end (ts-0258-ue; Stage 3e, "The snapshot's
//! sandbox settings"). Claude's sandbox cannot narrow a linked worktree's writes to the run's own branch and reflog
//! (open question 36): a commit in the worktree writes `refs` and `logs` of the main checkout, so `refs`, `logs` and
//! `packed-refs` stay whole in the write list and a contained agent can move the person's other branches. The hook
//! denies the ref movers it knows; this is the second part: the end of a run compares, and a ref that changed is a
//! finding on the run ([`RefFinding`]), shown at review.
//!
//! - **What is read.** `refs/heads` and `refs/tags`, as `name → object id`, with Collide's own git
//!   ([`crate::workspace::BuiltinWorkspace::read_refs`]): pinned to the repository's own git folder, which is the
//!   parent of the `worktrees` folder the recorded worktree folder is in, never the one the worktree's `.git` file
//!   names. The agent can repoint that file, so a read through it could show whatever the agent wanted.
//! - **What is left out.** The run's own branch, and `collide/run-*`: the branches Collide makes for runs. Runs go
//!   side by side and each commits on its own branch, so a branch of another run moving is not a run's finding.
//! - **The bound.** [`LIMITS`]: at most [`MAX_REFS`] refs and [`READ_TIMEOUT`] for the read. A repository with more
//!   refs, a read that is cut, and a read that fails are not compared: the run has one [`RefFinding::NotChecked`],
//!   which says which. The limit is the count that fits the run's stored context (about 100 bytes a ref, so 1 MB at
//!   most), and well over what a repository's branches and tags come to; the time is what a read of that many takes
//!   on a slow disk, and it holds the end of a run no longer.
//! - **Collide's own moves.** An accept merges a run into its base branch while other runs work. The accept carries
//!   that move into the launch state of each other run of the same repository ([`carry_own_move`]), so their ends do
//!   not take it for theirs. A daemon killed between the merge and the carry leaves the move uncarried, and the other
//!   runs are flagged: a false flag, never a missed one.
//! - **Who moved it.** The comparison cannot say. A person who commits in the main checkout while a run works moves a
//!   branch too, and the run is flagged: the sentence on the card asks the person to check, not to blame the run.

use crate::bounded_run::{cut_message, run_bounded, tail};
use crate::workspace::Git;
use collide_core::events::{RULE_NAME_CHARS, is_rule_name};
use collide_core::owner::RefFinding;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

/// The most branches and tags one read takes.
pub const MAX_REFS: usize = 10_000;

/// How long one read of the refs may take.
pub const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// The most findings a run lists; the rest are a count ([`RefFinding::More`]).
pub const MAX_LISTED: usize = 100;

/// The branches Collide makes for runs are `collide/<run>`, and a run's id is `run-<ms>-<n>`.
pub const RUN_BRANCH_PREFIX: &str = "refs/heads/collide/run-";

const HEADS: &str = "refs/heads/";
const TAGS: &str = "refs/tags/";

/// How far a read of the refs may go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefLimits {
    pub max_refs: usize,
    pub timeout: Duration,
}

/// The limits a run's two reads have.
pub const LIMITS: RefLimits = RefLimits {
    max_refs: MAX_REFS,
    timeout: READ_TIMEOUT,
};

/// What one read of the refs gave. It is the value a run keeps from its launch, in its stored context, so a daemon that
/// starts again compares against the state at launch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RefsRead {
    /// Every branch and tag: the full ref name and its object id.
    Read { refs: BTreeMap<String, String> },
    /// The read was cut at a limit or failed. `reason` says which.
    Unchecked { reason: String },
}

impl Git {
    /// The branches and tags of the repository this runner is pinned to, within `limits`. `--count` stops the output
    /// one ref past the limit, so more refs than the limit is known without holding them all.
    pub(crate) fn read_refs(&self, cwd: &Path, limits: RefLimits) -> RefsRead {
        let unchecked = |reason: String| RefsRead::Unchecked {
            reason: format!("the branches and tags could not be read: {reason}"),
        };
        let count = format!("--count={}", limits.max_refs + 1);
        let args = [
            "for-each-ref",
            &count,
            "--format=%(objectname) %(refname)",
            "refs/heads",
            "refs/tags",
        ];
        let captured = match run_bounded(self.command(cwd, &args), None, limits.timeout) {
            Ok(captured) => captured,
            Err(detail) => return unchecked(detail),
        };
        if captured.code != Some(0) {
            return unchecked(format!("git failed: {}", tail(&captured.stderr)));
        }
        if captured.stdout_cut {
            return unchecked(cut_message("stdout"));
        }
        let text = String::from_utf8_lossy(&captured.stdout);
        let refs: BTreeMap<String, String> = text
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(id, name)| (name.to_string(), id.to_string()))
            .collect();
        if refs.len() > limits.max_refs {
            return RefsRead::Unchecked {
                reason: format!(
                    "the repository has more than {} branches and tags",
                    limits.max_refs
                ),
            };
        }
        RefsRead::Read { refs }
    }

    /// The full names of the branches that a worktree of the repository has checked out, the main checkout's included.
    /// `-z` ends each field with a NUL, so a worktree's path cannot pass as a line of its own.
    pub(crate) fn checked_out_branches(
        &self,
        cwd: &Path,
        timeout: Duration,
    ) -> Result<BTreeSet<String>, String> {
        let args = ["worktree", "list", "--porcelain", "-z"];
        let captured = run_bounded(self.command(cwd, &args), None, timeout)?;
        if captured.code != Some(0) {
            return Err(format!("git failed: {}", tail(&captured.stderr)));
        }
        if captured.stdout_cut {
            return Err(cut_message("stdout"));
        }
        Ok(captured
            .stdout
            .split(|byte| *byte == 0)
            .filter_map(|field| field.strip_prefix(b"branch "))
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect())
    }
}

/// Whether `name` is a ref no run's finding is about: the run's own branch and the branches Collide makes for runs.
fn is_left_out(name: &str, own_branch: &str) -> bool {
    name == own_branch || name.starts_with(RUN_BRANCH_PREFIX)
}

/// Collide's own move of a branch, carried into a run's launch state: an accept merges another run into its base
/// branch while this run works, and that move is not this run's finding. A launch state that has `name` at `before`
/// has it at `after` from here on. One that has it elsewhere (the run, or the person, moved it first) or that read
/// nothing keeps what it had, so the end still compares against it. Whether it changed is returned.
pub fn carry_own_move(read: &mut RefsRead, name: &str, before: &str, after: &str) -> bool {
    let RefsRead::Read { refs } = read else {
        return false;
    };
    match refs.get_mut(name) {
        Some(at) if at == before => {
            *at = after.to_string();
            true
        }
        _ => false,
    }
}

/// The findings of a run, by comparing the refs at its launch with the refs now. `own_branch` is the run's full branch
/// name. `checked_out` reads the branches a worktree has checked out; it is called only when a branch changed, so a run
/// that changed none costs no call. It answers `true` for every branch when it fails: a doubt never reads as safe.
/// Findings are sorted by ref name, and at most [`MAX_LISTED`] are listed.
pub fn compare(
    before: &RefsRead,
    after: &RefsRead,
    own_branch: &str,
    checked_out: &dyn Fn() -> Result<BTreeSet<String>, String>,
) -> Vec<RefFinding> {
    let (before, after) = match (before, after) {
        (RefsRead::Read { refs: before }, RefsRead::Read { refs: after }) => (before, after),
        (RefsRead::Unchecked { reason }, _) => {
            return vec![RefFinding::NotChecked {
                reason: format!("at launch, {reason}"),
            }];
        }
        (_, RefsRead::Unchecked { reason }) => {
            return vec![RefFinding::NotChecked {
                reason: format!("at the end, {reason}"),
            }];
        }
    };
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let changed: Vec<&String> = names
        .into_iter()
        .filter(|name| !is_left_out(name, own_branch) && before.get(*name) != after.get(*name))
        .collect();
    if changed.is_empty() {
        return Vec::new();
    }
    let checked = if changed.iter().any(|name| name.starts_with(HEADS)) {
        Some(checked_out())
    } else {
        None
    };
    let is_checked_out = |name: &str| match &checked {
        _ if !name.starts_with(HEADS) => false,
        Some(Ok(branches)) => branches.contains(name),
        _ => true,
    };
    let mut findings: Vec<RefFinding> = changed
        .iter()
        .take(MAX_LISTED)
        .map(|name| {
            let checked_out = is_checked_out(name);
            let name = (*name).clone();
            match (before.get(&name), after.get(&name)) {
                (Some(before), Some(after)) => RefFinding::Moved {
                    name,
                    before: before.clone(),
                    after: after.clone(),
                    checked_out,
                },
                (None, Some(after)) => RefFinding::Created {
                    name,
                    after: after.clone(),
                    checked_out,
                },
                (Some(before), None) => RefFinding::Deleted {
                    name,
                    before: before.clone(),
                    checked_out,
                },
                (None, None) => unreachable!("a changed ref is in one of the two reads"),
            }
        })
        .collect();
    if changed.len() > MAX_LISTED {
        findings.push(RefFinding::More {
            count: (changed.len() - MAX_LISTED) as u64,
        });
    }
    findings
}

/// The `rule` of the `guard.decision` a finding is recorded as. A rule is a name, and a ref name is not one (it has
/// slashes and is as long as the person made it), so the rule says what changed and which kind of ref, then the ref's
/// name with its `refs/heads/` or `refs/tags/` dropped, every character a rule may not hold made `_`, cut to
/// [`RULE_NAME_CHARS`]: `moved branch main`, `created tag v1.0`, `moved branch feature_x`. The finding on the run's
/// record has the exact name.
pub fn decision_rule(finding: &RefFinding) -> String {
    let (what, name) = match finding {
        RefFinding::Moved { name, .. } => ("moved", name),
        RefFinding::Created { name, .. } => ("created", name),
        RefFinding::Deleted { name, .. } => ("deleted", name),
        RefFinding::More { .. } => return "more refs changed".to_string(),
        RefFinding::NotChecked { .. } => return "refs not checked".to_string(),
    };
    let (kind, short) = match name.strip_prefix(HEADS) {
        Some(short) => ("branch", short),
        None => ("tag", name.strip_prefix(TAGS).unwrap_or(name)),
    };
    let short: String = short
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let rule: String = format!("{what} {kind} {short}")
        .chars()
        .take(RULE_NAME_CHARS)
        .collect();
    if is_rule_name(&rule) {
        rule
    } else {
        format!("{what} {kind}")
    }
}
