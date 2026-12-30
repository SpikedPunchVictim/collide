//! The Desk's launch line (ts-0459-nj; 0.11, The Desk), and whether its conversation can be taken up again. The session
//! itself is [`crate::desk`].

use super::launch::ALLOWED_TOOLS;
use super::sandbox_settings::transcript_folder;
use std::path::{Path, PathBuf};

/// The tools a session may not use: code is changed by a run, which has a worktree and a review.
pub const DISALLOWED: [&str; 3] = ["Edit", "Write", "NotebookEdit"];

/// What the session is told about where it is. What a person may ask for is not listed: they may ask for anything.
const BRIEF: &str = "You are the Desk of a Collide board: the agent a person talks to about the work on this repository. \
`collide guide` says what the `collide` command can do, and `collide task`, `collide runs` and `collide queue` show the \
board. You cannot edit files here. To change code, start a run with `collide start`, which gives an agent its own \
worktree and a review. When the person wants a finished run merged, `collide accept <run>` asks them to confirm it \
in Collide. Use `collide event post` to record major outcomes a person will want to find later, not every step. What \
else needs a person's decision waits for them in Collide. When the person speaks of what they see (\"this\", \
\"these\", \"here\"), first run `collide desk screen`, which says what they share of the window. To focus on a feature, \
run `collide desk focus <label> <json>` with each task's key and why it belongs; prefer an epic or a label, and pick \
the tasks yourself only when none says which belong. `collide desk focus --whole-board` ends it. Do such simple \
requests at once, with no plan.";

/// The session's launch line. It takes the person's own settings, skills and `CLAUDE.md`, and names no model: the
/// session is theirs.
pub fn desk_argv(session_flag: &str, session_id: &str) -> Vec<String> {
    session_argv(session_flag, session_id, BRIEF, None)
}

/// [`desk_argv`] with another brief, and a first prompt: a planning session (ts-0433-fz) is a Desk with its own.
pub fn session_argv(
    session_flag: &str,
    session_id: &str,
    brief: &str,
    prompt: Option<&str>,
) -> Vec<String> {
    let mut argv = vec![session_flag, session_id, "--disallowed-tools"];
    argv.extend(DISALLOWED);
    argv.push("--allowed-tools");
    argv.extend(ALLOWED_TOOLS);
    argv.extend(["--append-system-prompt", brief]);
    // `--` so that words that start with `-` are a prompt and not an option.
    if let Some(prompt) = prompt {
        argv.extend(["--", prompt]);
    }
    argv.into_iter().map(String::from).collect()
}

/// The path where Claude keeps a session's transcript JSONL file, when `home` is known.
pub fn transcript_path(home: Option<&Path>, root: &Path, session_id: &str) -> Option<PathBuf> {
    // Claude names the folder after the path with its links resolved.
    let root = crate::os::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    home.map(|home| {
        home.join(".claude/projects")
            .join(transcript_folder(&root))
            .join(format!("{session_id}.jsonl"))
    })
}

/// Whether Claude kept the conversation. One that ended before its first message has none, and cannot be resumed.
pub fn has_transcript(home: Option<&Path>, root: &Path, session_id: &str) -> bool {
    transcript_path(home, root, session_id).is_some_and(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words between `flag` and the next flag.
    fn after<'a>(argv: &'a [String], flag: &str) -> Vec<&'a str> {
        argv.iter()
            .skip_while(|arg| *arg != flag)
            .skip(1)
            .take_while(|arg| !arg.starts_with("--"))
            .map(String::as_str)
            .collect()
    }

    #[test]
    fn the_line_takes_no_tool_that_edits_and_allows_collide() {
        let argv = desk_argv("--session-id", "one");
        assert_eq!(after(&argv, "--session-id"), ["one"]);
        assert_eq!(after(&argv, "--disallowed-tools"), DISALLOWED);
        assert_eq!(after(&argv, "--allowed-tools"), ["Bash(collide:*)"]);
    }

    #[test]
    fn the_line_leaves_the_persons_own_settings_and_model_alone() {
        let argv = desk_argv("--resume", "one");
        for flag in [
            "--setting-sources",
            "--settings",
            "--model",
            "--print",
            "-p",
        ] {
            assert!(!argv.iter().any(|arg| arg == flag), "{flag}");
        }
    }
}
