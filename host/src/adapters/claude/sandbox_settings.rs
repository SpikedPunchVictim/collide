//! The sandbox half of the snapshot's `settings.json` (0.3, How a Claude run is guarded; Stage 3e, "The snapshot's
//! sandbox settings"; ts-0249-zx): Claude's own sandbox on, the paths it may write and may not read, the hosts it may
//! reach, the permission rules, and the `PreToolUse` hook that runs `collide-guard`.
//!
//! [`sandbox_settings`] renders a [`SandboxPlan`]. Every path in the plan is already a real path. The read-deny list's
//! home-relative rows are resolved here, through the filesystem, because a folder of the person's home may itself be a
//! link (a dotfiles repo): the sandbox compares real paths. Nothing is read from a file.
//!
//! The pieces, each measured on Claude Code 2.1.333 and 2.1.334 (S15 P4 and R4, `ts-0243-zv`):
//!
//! - writes: the worktree, the run's temp folder, the `.git` entries of the main checkout that a commit in a linked
//!   worktree needs, the board's toolchain cache and pnpm's two lock folders (`crate::toolchain_cache`), and the
//!   board's extra write paths. `refs`, `logs` and `packed-refs` stay whole: Claude's sandbox
//!   cannot narrow them to the run's own ref.
//! - write denials, inside those: the worktree's `.git` file, and `commondir`, `gitdir` and `config.worktree` of its
//!   folder under `worktrees/`. Each write was refused and a commit still worked.
//! - Claude's shared temp folder `/private/tmp/claude-<uid>` (`/tmp/claude-<uid>` on Linux) holds every session of the person's: reads and writes
//!   are denied in the other sessions' folders (`-**`), never in the whole folder, which broke every Bash call.
//!   The run's own folder in it (`read_allow`) is read again: the Bash tool writes a command's output there, and node
//!   aborts at start when its stdout is a file it may not read (`ts-0259-tq`, measured).
//! - reads: [`HOME_ROWS`] and the rows of [`read_deny_rows`], each with its reason.

use super::version::CANARY_MARKER;
pub use crate::sandbox_plan::{HOME_ROWS, HomeRow, Kind, ReadDeny};
use crate::sandbox_plan::{real_path, resolve_read_deny_rows};
use collide_core::adapter::LaunchError;
use collide_core::guard_mode::GuardMode;
use collide_core::sandbox_plan::SandboxPlan;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// Seconds the hook may take. The program answers in milliseconds; a loaded machine must not turn a slow start into a
/// refused call.
pub const HOOK_TIMEOUT_S: u64 = 30;

/// The hook entry's `onFailure`: a program that is missing, crashes or hangs refuses the call. Without it all three let
/// the call through (`ts-0243-zv`, measured on 2.1.334).
pub const HOOK_ON_FAILURE: &str = "block";

/// Claude's shared temp folder for a user id. It holds a folder for each session of the person's, named from the
/// session's working folder, so every name starts with `-`.
fn claude_temp_folder(uid: u32) -> PathBuf {
    // `/tmp` is a link to `/private/tmp` on macOS, and a folder of its own on Linux.
    let tmp = if cfg!(target_os = "linux") {
        "/tmp"
    } else {
        "/private/tmp"
    };
    PathBuf::from(format!("{tmp}/claude-{uid}"))
}

/// The glob that is the other sessions' folders in Claude's shared temp folder.
pub fn other_sessions_glob(uid: u32) -> String {
    format!("{}{OTHER_SESSIONS}", claude_temp_folder(uid).display())
}

/// The variables a sandboxed command on Linux is started without: what `claude` signs in with, which Collide leaves in
/// the environment of the agent ([`super::KEPT_PREFIXES`]). On macOS `claude`'s own scrub takes them out
/// ([`super::launch::RUN_SUBPROCESS_SCRUB`] says why it cannot on Linux).
pub const DENIED_ENV: [&str; 8] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_AWS_API_KEY",
    "ANTHROPIC_CUSTOM_HEADERS",
    "ANTHROPIC_FOUNDRY_API_KEY",
    "AWS_BEARER_TOKEN_BEDROCK",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "SSH_AUTH_SOCK",
];

/// What the sandbox needs said on Linux, where Claude's is bubblewrap (measured on WSL 2, 2.1.358):
///
/// - A list of sockets does nothing there (its filter cannot see a path), and the one switch that opens sockets opens
///   every one, Docker's and the one that starts Windows programs from WSL 2 included. It is off, over the person's own
///   settings, and the run's `collide` reaches the daemon through its temp folder (`crate::run_mailbox`).
/// - [`DENIED_ENV`] is not in its environment.
fn linux_sandbox(sandbox: &mut Value) {
    sandbox["network"]["allowAllUnixSockets"] = json!(false);
    sandbox["credentials"] = json!({
        "envVars": DENIED_ENV
            .iter()
            .map(|name| json!({ "name": name, "mode": "deny" }))
            .collect::<Vec<_>>(),
    });
}

/// The end of [`other_sessions_glob`], after the shared temp folder.
const OTHER_SESSIONS: &str = "/-**";

/// The whole read-deny list for `plan`, every path a real path: delegates to the shared Stage 3e/3f table in
/// [`crate::sandbox_plan::resolve_read_deny_rows`].
pub fn read_deny_rows(plan: &SandboxPlan) -> Result<Vec<ReadDeny>, LaunchError> {
    resolve_read_deny_rows(plan).map_err(invalid)
}

/// What a read-deny region gives back: the paths the run keeps reading although they are under a denied one. The run's
/// own worktree and folder, the daemon's socket (it is in the data folder), the board's toolchain cache and the run's
/// own Claude transcripts and the run's own folder in Claude's temp folder, where the Bash tool writes a command's
/// output and node aborts when it cannot read its stdout. The glob of the other sessions' folders holds that folder
/// too.
pub fn read_allow(plan: &SandboxPlan) -> Result<Vec<PathBuf>, LaunchError> {
    let transcripts = real_path(
        &plan
            .home
            .join(".claude/projects")
            .join(transcript_folder(&plan.worktree)),
    )
    .map_err(|error| {
        invalid(format!(
            "the run's transcript folder cannot be resolved: {error}"
        ))
    })?;
    // Claude has not made the folder when the snapshot is written; `real_path` keeps the part that is not there.
    let session_temp = real_path(
        &claude_temp_folder(plan.uid).join(transcript_folder(&plan.worktree)),
    )
    .map_err(|error| {
        invalid(format!(
            "the run's folder in Claude's temp folder cannot be resolved: {error}"
        ))
    })?;
    let mut kept = vec![
        plan.worktree.clone(),
        plan.run_dir.clone(),
        plan.daemon_socket.clone(),
        transcripts,
        session_temp,
    ];
    // The board's toolchain cache is in the data folder, and the run reads what it writes there.
    kept.extend(
        plan.toolchain
            .iter()
            .map(|toolchain| toolchain.cache.clone()),
    );
    // Exact staged chat attachments live outside `run_dir` under a denied folder; only sent files are re-allowed.
    let att_dir = crate::attachments::attachments_dir(&plan.run_dir);
    if let Ok(real_att) = real_path(&att_dir) {
        kept.extend(
            crate::attachments::read_allowed(&plan.run_dir)
                .into_iter()
                .filter(|path| path.starts_with(&real_att)),
        );
    }
    Ok(kept)
}

/// What a snapshot's settings give the read guard of the file tools ([`read_lists`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadLists {
    /// The plain rows of `denyRead`.
    pub deny: Vec<PathBuf>,
    /// The paths of `allowRead`.
    pub keep: Vec<PathBuf>,
    /// The folders of `denyRead`'s glob of other sessions' folders, each without the glob.
    pub sessions: Vec<PathBuf>,
}

/// The read-deny rows and the kept paths of a snapshot's settings, as the run was given them: `sandbox.filesystem`'s
/// `denyRead` and `allowRead`. `None` when the settings have no `denyRead` (a run with no sandbox). An entry that is
/// not a plain absolute path is left out of `deny`; the glob of the other sessions' folders (`other_sessions_glob`) is
/// handed over as the folder it is in, `sessions`, and the guard tells a session's folder by its name.
pub fn read_lists(settings: &Value) -> Option<ReadLists> {
    let filesystem = settings.pointer("/sandbox/filesystem")?;
    let paths = |key: &str| -> Option<Vec<PathBuf>> {
        let list = filesystem.get(key)?.as_array()?;
        Some(
            list.iter()
                .filter_map(Value::as_str)
                .filter(|path| crate::os::fs::is_rooted(path) && !path.contains('*'))
                .map(PathBuf::from)
                .collect(),
        )
    };
    let deny = paths("denyRead")?;
    let sessions = filesystem
        .get("denyRead")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .filter_map(|entry| entry.strip_suffix(OTHER_SESSIONS))
        .filter(|folder| crate::os::fs::is_rooted(folder) && !folder.contains('*'))
        .map(PathBuf::from)
        .collect();
    Some(ReadLists {
        deny,
        keep: paths("allowRead").unwrap_or_default(),
        sessions,
    })
}

/// The name Claude gives a project's transcript folder: the working folder with every character that is not a letter
/// or a digit written as `-` (inferred from the folder names under `~/.claude/projects`; a wrong guess leaves the
/// run's own transcripts denied, which is the safe side).
pub fn transcript_folder(cwd: &Path) -> String {
    cwd.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// `settings.json`'s `permissions`, `sandbox` and `hooks.PreToolUse` for `plan`, as the keys of a settings object.
/// The caller adds the rest.
pub fn sandbox_settings(plan: &SandboxPlan) -> Result<Map<String, Value>, LaunchError> {
    let worktree = text(&plan.worktree)?;
    let linked = text(&plan.linked_git_dir())?;
    let contained = plan.mode == GuardMode::Contained;

    // The rules in the prompt are made from the same list (`collide_core::rules_block`).
    let allow_write = plan
        .writable()
        .iter()
        .map(|writable| text(&writable.path))
        .collect::<Result<Vec<_>, _>>()?;
    let other_sessions = other_sessions_glob(plan.uid);
    let deny_write = vec![
        format!("{worktree}/.git"),
        format!("{linked}/commondir"),
        format!("{linked}/gitdir"),
        format!("{linked}/config.worktree"),
        other_sessions.clone(),
    ];

    let allow_read = read_allow(plan)?;
    let rows = read_deny_rows(plan)?;
    let att_dir = crate::attachments::attachments_dir(&plan.run_dir);
    let mut deny_read: Vec<String> = Vec::new();
    let mut read_rules: Vec<String> = Vec::new();
    for row in &rows {
        let path = text(&row.path)?;
        // A rule that denies the Read tool a folder cannot give a path back, so a row that holds a path the run keeps
        // reading (or the dynamic attachments folder guarded by ReadGuard) is left to the sandbox's own list.
        if row.path != att_dir && !allow_read.iter().any(|kept| kept.starts_with(&row.path)) {
            read_rules.push(match row.kind {
                Kind::Folder => format!("Read(/{}/**)", rule_path(&path)),
                Kind::File => format!("Read(/{})", rule_path(&path)),
            });
        }
        deny_read.push(path);
    }
    deny_read.push(other_sessions);

    let in_rules = rule_path(&worktree);
    let mut deny = vec![
        format!("Edit(/{in_rules}/.git)"),
        format!("Write(/{in_rules}/.git)"),
    ];
    deny.extend(read_rules);
    let mut permissions = Map::new();
    if contained {
        permissions.insert(
            "allow".into(),
            json!([
                "Bash",
                format!("Edit(/{in_rules}/**)"),
                format!("Write(/{in_rules}/**)")
            ]),
        );
    }
    permissions.insert("deny".into(), json!(deny));

    let sockets = vec![text(&plan.daemon_socket)?, text(&plan.run_temp)?];
    let mut sandbox = json!({
        "enabled": true,
        // Claude's own default is `true`, so ask everything says `false` out loud.
        "autoAllowBashIfSandboxed": contained,
        "allowUnsandboxedCommands": false,
        "failIfUnavailable": true,
        "filesystem": {
            "allowWrite": allow_write,
            "denyWrite": deny_write,
            "denyRead": deny_read,
            "allowRead": allow_read
                .iter()
                .map(|path| text(path))
                .collect::<Result<Vec<_>, _>>()?,
        },
        "network": {
            "allowedDomains": plan.hosts,
            "allowLocalBinding": true,
            "allowUnixSockets": sockets,
        },
    });

    if cfg!(target_os = "linux") {
        linux_sandbox(&mut sandbox);
    }

    let mut keys = Map::new();
    keys.insert("permissions".into(), Value::Object(permissions));
    keys.insert("sandbox".into(), sandbox);
    keys.insert(
        "hooks".into(),
        json!({ "PreToolUse": [pre_tool_use(plan)?] }),
    );
    Ok(keys)
}

/// The `PreToolUse` entry for the `Bash` tool that runs `collide-guard`, and blocks the call when the program fails.
fn pre_tool_use(plan: &SandboxPlan) -> Result<Value, LaunchError> {
    Ok(json!({
        "matcher": "Bash",
        "hooks": [{
            "type": "command",
            "command": shell_word(&text(&plan.guard_hook)?),
            "timeout": HOOK_TIMEOUT_S,
            "onFailure": HOOK_ON_FAILURE,
        }]
    }))
}

/// The canary's `SessionStart` entry, which stays beside the guard hook.
pub fn session_start() -> Value {
    json!([{ "hooks": [{ "type": "command", "command": format!("echo {CANARY_MARKER} >&2") }] }])
}

/// `word` as one shell word: itself when it holds only characters a shell leaves alone, otherwise in single quotes.
fn shell_word(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+@:=,".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// The absolute `path` as a permission rule names it, after the `/` that makes a rule absolute. Claude Code compares
/// rules with paths in the form `/c/Users/alice` on Windows, so `C:\Users\alice` in a rule would match nothing.
fn rule_path(path: &str) -> String {
    let drive = path.chars().next().filter(char::is_ascii_alphabetic);
    match drive {
        Some(drive) if cfg!(windows) && path[1..].starts_with(':') => {
            format!(
                "/{}{}",
                drive.to_ascii_lowercase(),
                path[2..].replace('\\', "/")
            )
        }
        _ => path.to_string(),
    }
}

fn text(path: &Path) -> Result<String, LaunchError> {
    path.to_str().map(String::from).ok_or_else(|| {
        invalid(format!(
            "the sandbox path {} is not valid UTF-8, so the settings cannot name it",
            path.display()
        ))
    })
}

fn invalid(message: String) -> LaunchError {
    LaunchError::Invalid { message }
}

#[cfg(all(test, windows))]
mod windows_tests {
    #[test]
    fn a_rule_names_a_path_of_a_drive_as_claude_compares_it() {
        assert_eq!(super::rule_path(r"C:\Users\a\.ssh"), "/c/Users/a/.ssh");
        assert_eq!(super::rule_path("/x/y"), "/x/y");
    }
}
