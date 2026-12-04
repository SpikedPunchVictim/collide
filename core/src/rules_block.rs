//! The run's rules in the prompt (ts-0256-jw; 0.3, How a Claude run is guarded; Stage 3e, "The run's rules in the
//! prompt"): a short block of plain sentences that tells the agent where it may write, which hosts it may reach, which
//! commands are blocked and what to do instead, how its commands ask, and which tests to run where. `operation not
//! permitted` explains nothing, and an ACP agent's refusal drops its message (0.3), so for such an agent this block is
//! the only explanation.
//!
//! The block is made from the run's [`SandboxPlan`] alone: the same value the Claude adapter renders into the
//! snapshot's settings. Its writable places are [`SandboxPlan::writable`], which the settings' `allowWrite` is made
//! from too, and its hosts are the plan's `hosts`, which are the settings' `allowedDomains`; a test holds the two in
//! step. It reads no task, no file and no secret, so the same plan gives the same text. Its length has a fixed limit,
//! [`RULES_BLOCK_MAX_CHARS`], that a test holds a realistic plan to.
//!
//! The blocked commands are [`NEVER_LIST`]'s entries. A program with more than [`MOST_LISTED`] entries (`gh`'s write
//! verbs, `kubectl`'s changes) is named once, as a phrase, instead of one entry at a time.
//!
//! Each line starts with a label (`- Writable:`, `- Hosts:`, `- Blocked:`, `- Asking:`, `- Tests:`). A path, a host
//! and a command is in backticks, and nothing else is: the tests read the lines by their labels.

use crate::guard_mode::GuardMode;
use crate::never_list::NEVER_LIST;
use crate::sandbox_plan::{SandboxPlan, Writable, WriteKind};

/// The block's first line.
pub const RULES_BLOCK_HEADER: &str =
    "Your rules in this run (Collide sets them and the sandbox enforces them):";

/// The most characters a block of a realistic plan may hold: the fixed sentences, a worktree, a temp folder, the
/// git entries, a toolchain cache with two lock folders, two extra write paths and three hosts.
pub const RULES_BLOCK_MAX_CHARS: usize = 3000;

/// A program with more entries than this in the never-list is named once, as a phrase.
const MOST_LISTED: usize = 12;

/// The block for `plan`.
pub fn rules_block(plan: &SandboxPlan) -> String {
    [
        RULES_BLOCK_HEADER.to_string(),
        writable_line(&plan.writable()),
        hosts_line(&plan.hosts),
        blocked_line(),
        asking_line(plan.mode),
        TESTS_LINE.to_string(),
    ]
    .join("\n")
}

fn quoted(items: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    items
        .into_iter()
        .map(|item| format!("`{}`", item.as_ref()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn paths_of(writable: &[Writable], kind: WriteKind) -> Vec<String> {
    writable
        .iter()
        .filter(|entry| entry.kind == kind)
        .map(|entry| entry.path.to_string_lossy().into_owned())
        .collect()
}

fn writable_line(writable: &[Writable]) -> String {
    let one = |kind| paths_of(writable, kind).into_iter().next();
    let mut parts = Vec::new();
    if let Some(worktree) = one(WriteKind::Worktree) {
        parts.push(format!("`{worktree}` (your worktree)"));
    }
    if let Some(temp) = one(WriteKind::RunTemp) {
        parts.push(format!("`{temp}` (your temp folder, TMPDIR)"));
    }
    let git = paths_of(writable, WriteKind::Git);
    if !git.is_empty() {
        parts.push(format!("{} (the git folder, for commits)", quoted(&git)));
    }
    if let Some(cache) = one(WriteKind::ToolchainCache) {
        let locks = paths_of(writable, WriteKind::ToolchainLock);
        let mut part = format!("`{cache}` (the board's toolchain cache");
        if !locks.is_empty() {
            part.push_str(&format!(", with its lock folders {}", quoted(&locks)));
        }
        part.push(')');
        parts.push(part);
    }
    let extra = paths_of(writable, WriteKind::Extra);
    if !extra.is_empty() {
        parts.push(format!("{} (the board's own write paths)", quoted(&extra)));
    }
    format!(
        "- Writable: you can write only in {}. Anywhere else a write fails with \"operation not permitted\".",
        parts.join("; ")
    )
}

fn hosts_line(hosts: &[String]) -> String {
    let asks = "needs the person's answer and fails if it is refused";
    if hosts.is_empty() {
        format!("- Hosts: you can reach no host. A call to a host {asks}.")
    } else {
        format!(
            "- Hosts: you can reach only {}. A call to any other host {asks}.",
            quoted(hosts)
        )
    }
}

/// The never-list as the block says it: each entry of a short program's, and a phrase for the long ones.
fn blocked_line() -> String {
    let mut programs: Vec<&str> = Vec::new();
    for entry in NEVER_LIST {
        if !programs.contains(&entry.program) {
            programs.push(entry.program);
        }
    }
    let mut commands = Vec::new();
    let mut long = Vec::new();
    for program in programs {
        let entries = NEVER_LIST.iter().filter(|entry| entry.program == program);
        if entries.clone().count() > MOST_LISTED {
            long.push(program);
        } else {
            commands.extend(entries.map(ToString::to_string));
        }
    }
    let mut text = format!(
        "- Blocked: these commands are refused in every run: {}",
        quoted(&commands)
    );
    if !long.is_empty() {
        text.push_str(&format!(
            ", and the commands of {} that write or change something",
            long.iter()
                .map(|program| format!("`{program}`"))
                .collect::<Vec<_>>()
                .join(" and ")
        ));
    }
    text.push_str(". Commit locally; Collide merges your branch when the person accepts it.");
    text
}

fn asking_line(mode: GuardMode) -> String {
    match mode {
        GuardMode::Contained => "- Asking: commands in your worktree run without asking. A tool call that no rule \
                                 allows, such as an edit outside your worktree, asks the person first."
            .to_string(),
        GuardMode::AskEverything => "- Asking: each command asks the person before it runs, except commands that \
                                     start with collide, and so does each edit. Wait for the answer. If it is denied, \
                                     do not try the same thing another way."
            .to_string(),
    }
}

/// Open question 30 (owner, 2026-12-02), measured by `ts-0243-zv`: Chrome did not start, set-uid `/bin/ps` did not
/// start and there were no PTYs inside the sandbox.
const TESTS_LINE: &str = "- Tests: run the fast suites here: builds and unit tests. The full suite is the board's \
check; Collide runs it outside your sandbox, the way CI runs it, so do not run it or try to make it pass inside. \
These fail inside the sandbox and belong to that check: browser suites, tests that list processes or open a \
terminal, and tests that need a socket in a fixed folder under /tmp.";
