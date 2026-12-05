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
//! - Claude's shared temp folder `/private/tmp/claude-<uid>` holds every session of the person's: reads and writes
//!   are denied in the other sessions' folders (`-**`), never in the whole folder, which broke every Bash call.
//!   The run's own folder in it (`read_allow`) is read again: the Bash tool writes a command's output there, and node
//!   aborts at start when its stdout is a file it may not read (`ts-0259-tq`, measured).
//! - reads: [`HOME_ROWS`] and the rows of [`read_deny_rows`], each with its reason.

use super::version::CANARY_MARKER;
use crate::sandbox_plan::real_path;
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
    PathBuf::from(format!("/private/tmp/claude-{uid}"))
}

/// The glob that is the other sessions' folders in Claude's shared temp folder.
pub fn other_sessions_glob(uid: u32) -> String {
    format!("{}{OTHER_SESSIONS}", claude_temp_folder(uid).display())
}

/// The end of [`other_sessions_glob`], after the shared temp folder.
const OTHER_SESSIONS: &str = "/-**";

/// Whether a read-deny row is a folder (its contents too) or one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder,
    File,
}

/// A row of the read-deny table that is a path under the person's home.
#[derive(Debug, Clone, Copy)]
pub struct HomeRow {
    /// Relative to the home, no `~`.
    pub path: &'static str,
    pub kind: Kind,
    pub reason: &'static str,
}

const fn folder(path: &'static str, reason: &'static str) -> HomeRow {
    HomeRow {
        path,
        kind: Kind::Folder,
        reason,
    }
}

const fn file(path: &'static str, reason: &'static str) -> HomeRow {
    HomeRow {
        path,
        kind: Kind::File,
        reason,
    }
}

/// The read-deny list under the person's home, one row each with its reason. `~/.gitconfig` is not in it: git exits
/// 128 without it (S15 E8, measured). The browsers' folders are macOS and Linux locations; one that is not there is
/// denied all the same.
pub const HOME_ROWS: [HomeRow; 30] = [
    folder(".ssh", "SSH keys"),
    folder(".aws", "AWS credentials"),
    folder(".config/gh", "the GitHub CLI's login"),
    folder(".config/gcloud", "Google Cloud credentials"),
    file(".netrc", "plain-text logins for HTTP hosts"),
    file(".git-credentials", "git's stored credentials"),
    file(".npmrc", "registry tokens"),
    file(".cargo/credentials.toml", "the crates.io token"),
    folder(".docker", "registry logins"),
    folder(".kube", "cluster credentials"),
    folder(".gnupg", "GPG keys"),
    file(
        ".codex/auth.json",
        "another agent's plain-text login (Codex)",
    ),
    file(
        ".local/share/opencode/auth.json",
        "another agent's plain-text login (opencode)",
    ),
    file(
        ".pi/agent/auth.json",
        "another agent's plain-text login (pi)",
    ),
    file(
        ".config/goose/secrets.yaml",
        "another agent's plain-text secrets (goose)",
    ),
    file(".claude.json", "Claude's account state"),
    folder(
        ".claude/projects",
        "the transcripts of the person's other Claude projects (the run's own is read again)",
    ),
    folder(
        ".config/collide",
        "Collide's own settings and the board files",
    ),
    folder(
        "Library/Application Support/Google/Chrome",
        "a browser profile (Chrome)",
    ),
    folder(
        "Library/Application Support/Chromium",
        "a browser profile (Chromium)",
    ),
    folder(
        "Library/Application Support/Firefox",
        "a browser profile (Firefox)",
    ),
    folder(
        "Library/Application Support/BraveSoftware",
        "a browser profile (Brave)",
    ),
    folder(
        "Library/Application Support/Microsoft Edge",
        "a browser profile (Edge)",
    ),
    folder("Library/Application Support/Arc", "a browser profile (Arc)"),
    folder("Library/Safari", "a browser profile (Safari)"),
    folder("Library/Cookies", "the browsers' cookie store"),
    folder(".config/google-chrome", "a browser profile (Chrome, Linux)"),
    folder(".config/chromium", "a browser profile (Chromium, Linux)"),
    folder(".mozilla", "a browser profile (Firefox, Linux)"),
    folder(".config/BraveSoftware", "a browser profile (Brave, Linux)"),
];

/// One entry of the read-deny list as the settings carry it: a real path and why it is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadDeny {
    pub path: PathBuf,
    pub kind: Kind,
    pub reason: &'static str,
}

/// The whole read-deny list for `plan`, every path a real path: the rows under the home, then Collide's data folder,
/// the workspaces folder (when it is not inside the data folder: the run's own worktree is read again) and the
/// owner's CLI token file.
pub fn read_deny_rows(plan: &SandboxPlan) -> Result<Vec<ReadDeny>, LaunchError> {
    let mut rows = Vec::new();
    for row in HOME_ROWS {
        let path = real_path(&plan.home.join(row.path)).map_err(|error| {
            invalid(format!(
                "the read-deny path `~/{}` cannot be resolved: {error}",
                row.path
            ))
        })?;
        rows.push(ReadDeny {
            path,
            kind: row.kind,
            reason: row.reason,
        });
    }
    rows.push(ReadDeny {
        path: plan.data_dir.clone(),
        kind: Kind::Folder,
        reason: "Collide's data: the other runs, the store and the log (the run's own folder is read again)",
    });
    if !plan.workspaces_dir.starts_with(&plan.data_dir) {
        rows.push(ReadDeny {
            path: plan.workspaces_dir.clone(),
            kind: Kind::Folder,
            reason: "the other runs' worktrees (the run's own is read again)",
        });
    }
    rows.push(ReadDeny {
        path: plan.token_file.clone(),
        kind: Kind::File,
        reason: "the owner's CLI token",
    });
    Ok(rows)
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
                .filter(|path| path.starts_with('/') && !path.contains('*'))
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
        .filter(|folder| folder.starts_with('/') && !folder.contains('*'))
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
fn transcript_folder(cwd: &Path) -> String {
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
    let mut deny_read: Vec<String> = Vec::new();
    let mut read_rules: Vec<String> = Vec::new();
    for row in &rows {
        let path = text(&row.path)?;
        // A rule that denies the Read tool a folder cannot give a path back, so a row that holds a path the run keeps
        // reading is left to the sandbox's own list.
        if !allow_read.iter().any(|kept| kept.starts_with(&row.path)) {
            read_rules.push(match row.kind {
                Kind::Folder => format!("Read(/{path}/**)"),
                Kind::File => format!("Read(/{path})"),
            });
        }
        deny_read.push(path);
    }
    deny_read.push(other_sessions);

    let mut deny = vec![
        format!("Edit(/{worktree}/.git)"),
        format!("Write(/{worktree}/.git)"),
    ];
    deny.extend(read_rules);
    let mut permissions = Map::new();
    if contained {
        permissions.insert(
            "allow".into(),
            json!([
                "Bash",
                format!("Edit(/{worktree}/**)"),
                format!("Write(/{worktree}/**)")
            ]),
        );
    }
    permissions.insert("deny".into(), json!(deny));

    let sockets = vec![text(&plan.daemon_socket)?, text(&plan.run_temp)?];
    let sandbox = json!({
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
