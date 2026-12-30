//! The run's read-deny list for the file tools (ts-0265-kd; 0.3, How a Claude run is guarded; Stage 3e).
//!
//! The sandbox holds the list for Bash, and Claude's `Read()` deny rules hold it for the file tools, except for a
//! row that holds a path the run keeps reading: Claude's deny wins over its allow, so a rule for the row would deny
//! the kept path too (`adapters::claude::sandbox_settings`). Two rows are like that, Collide's data folder and the
//! transcripts under `~/.claude/projects`; so is the glob of the other sessions' folders in Claude's temp folder
//! (ts-0267-bu), which the guard reads as a folder (`sessions`) and a name that starts with `-`. A request of a file
//! tool for a path there asks the person, who cannot tell from the card that the path is another run's.
//! [`ReadGuard::holds`] says such a request is one the daemon denies itself.
//!
//! The rows and the kept paths are the run's own: the `denyRead` and `allowRead` of its snapshot's settings, which are
//! what the run was given. Paths are compared as real paths, so `..` and links do not get around the list.

use crate::sandbox_plan::real_path;
use collide_core::agent::PermissionRequest;
use std::path::{Component, Path, PathBuf};

/// The tools whose request names a path that this rule holds.
pub const FILE_TOOLS: [&str; 7] = [
    "Read",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "Grep",
    "Glob",
];

/// The keys of a request's input that name a path.
const PATH_KEYS: [&str; 3] = ["file_path", "notebook_path", "path"];

/// The run's staged chat attachments folder and the exact files inside it the agent may read (`ts-0548-at`).
/// Everything else under `dir` (sibling files, the manifest, directories, searches, writes/edits) is held.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AttachmentGuard {
    /// The real path of `<run_dir>/attachments`.
    pub dir: PathBuf,
    /// Exact real paths of files that were sent.
    pub allowed: Vec<PathBuf>,
}

/// What the daemon knows of a phase's read-deny list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadGuard {
    /// The phase's working folder, which a relative path is relative to.
    pub cwd: PathBuf,
    /// The person's home, which a path that starts with `~` is relative to.
    pub home: Option<PathBuf>,
    /// The rows of the read-deny list, each a real path.
    pub deny: Vec<PathBuf>,
    /// The paths the run keeps reading although they are under a row, each a real path.
    pub keep: Vec<PathBuf>,
    /// The folders that hold the sessions of the person's Claude: a path in a folder of theirs whose name starts with
    /// `-` is another session's, each a real path (the `<folder>/-**` glob of the snapshot's `denyRead`).
    pub sessions: Vec<PathBuf>,
    /// The run's staged chat attachments (`ts-0548-at`): inside `dir`, only `Read` of an exact path in `allowed`
    /// passes.
    pub attachments: Option<AttachmentGuard>,
}

/// Whether the request is one of a file tool.
pub fn is_file_tool(request: &PermissionRequest) -> bool {
    request
        .tool
        .as_deref()
        .is_some_and(|tool| FILE_TOOLS.contains(&tool))
}

impl ReadGuard {
    /// Whether the request is one of a file tool for a path under a row of the list and not under a kept path, a path
    /// inside the run's attachments folder that is not an exact sent file (or a write/search there), or a search
    /// (Grep, Glob) over a folder that holds a row or the attachments folder: the search would read what it holds.
    /// A request that names no path (a Grep or a Glob in the working folder) is not. A path whose real path cannot be
    /// read is not either (outside the attachments folder): the request asks as it always did.
    pub fn holds(&self, request: &PermissionRequest) -> bool {
        let search = is_search(request);
        let read_only = is_read_tool(request);
        is_file_tool(request)
            && paths_of(request).iter().any(|path| {
                if self.holds_attachment_path(path, read_only, search) {
                    return true;
                }
                self.candidates(path).iter().any(|real| {
                    if self.denies_attachment(real, read_only, search) {
                        return true;
                    }
                    if self.allows_attachment(real, read_only, search) {
                        return false;
                    }
                    self.denies(real) || (search && self.holds_a_row(real))
                })
            })
    }

    /// Whether the request is a plain `Read` of exact canonical attachment file(s) listed in `allowed.json`
    /// (`ts-0548-at`). Never matches searches (`Grep`/`Glob`), writes/edits, directories, symlinks escaping the
    /// allowlist, `allowed.json`, sibling files, or requests that mix an attachment with another path.
    pub fn allows_exact_attachment(&self, request: &PermissionRequest) -> bool {
        if !is_read_tool(request) || is_search(request) {
            return false;
        }
        let Some(attachments) = &self.attachments else {
            return false;
        };
        let paths = paths_of(request);
        if paths.is_empty() {
            return false;
        }
        paths.iter().all(|raw| {
            let joined = self.absolute(raw);
            let plain = lexical(&joined);
            let Ok(real_joined) = crate::os::fs::canonicalize(&joined) else {
                return false;
            };
            let Ok(real_plain) = crate::os::fs::canonicalize(&plain) else {
                return false;
            };
            [real_joined, real_plain].iter().all(|real| {
                real.starts_with(&attachments.dir)
                    && std::fs::symlink_metadata(real).is_ok_and(|meta| meta.is_file())
                    && attachments.allowed.iter().any(|allowed| allowed == real)
            })
        })
    }

    fn denies(&self, real: &Path) -> bool {
        (self.deny.iter().any(|row| real.starts_with(row)) || self.in_another_session(real))
            && !self.keep.iter().any(|kept| real.starts_with(kept))
    }

    /// Catches paths written directly inside the attachments folder, including symlinks that point outside it.
    fn holds_attachment_path(&self, raw: &str, read_only: bool, search: bool) -> bool {
        let Some(attachments) = &self.attachments else {
            return false;
        };
        let joined = self.absolute(raw);
        let plain = lexical(&joined);
        if !joined.starts_with(&attachments.dir) && !plain.starts_with(&attachments.dir) {
            return false;
        }
        if search || !read_only {
            return true;
        }
        let candidates = self.candidates(raw);
        candidates.is_empty()
            || candidates
                .iter()
                .any(|real| !attachments.allowed.iter().any(|allowed| allowed == real))
    }

    /// True when `real` is an exact allowlisted attachment file for a plain `Read` (never a search or write),
    /// overriding a parent folder deny such as `data_dir` or `attachments_dir`.
    fn allows_attachment(&self, real: &Path, read_only: bool, search: bool) -> bool {
        if !read_only || search {
            return false;
        }
        let Some(attachments) = &self.attachments else {
            return false;
        };
        real.starts_with(&attachments.dir)
            && attachments.allowed.iter().any(|allowed| allowed == real)
    }

    /// Inside the attachments folder, only `Read` of an exact allowed file passes.
    fn denies_attachment(&self, real: &Path, read_only: bool, search: bool) -> bool {
        let Some(attachments) = &self.attachments else {
            return false;
        };
        if !real.starts_with(&attachments.dir) {
            return false;
        }
        if search || !read_only {
            return true;
        }
        !attachments.allowed.iter().any(|allowed| allowed == real)
    }

    /// Whether `real` is in a folder of a session: a folder of a sessions folder whose name starts with `-`. A file
    /// directly in the sessions folder is not.
    fn in_another_session(&self, real: &Path) -> bool {
        self.sessions.iter().any(|folder| {
            real.strip_prefix(folder)
                .ok()
                .and_then(|rest| rest.components().next())
                .is_some_and(|name| name.as_os_str().as_encoded_bytes().starts_with(b"-"))
        })
    }

    /// Whether a row of the list, a sessions folder, or the attachments folder is inside the folder `real`.
    fn holds_a_row(&self, real: &Path) -> bool {
        self.deny
            .iter()
            .chain(&self.sessions)
            .any(|row| row.starts_with(real))
            || self
                .attachments
                .as_ref()
                .is_some_and(|attachments| attachments.dir.starts_with(real))
    }

    /// The real paths `raw` can name: as written, and with its `..` taken out first, since a tool may do that before it
    /// opens the file and a link then points somewhere else. Both are checked.
    fn candidates(&self, raw: &str) -> Vec<PathBuf> {
        let joined = self.absolute(raw);
        let plain = lexical(&joined);
        [joined, plain]
            .iter()
            .filter_map(|path| real_path(path).ok())
            .collect()
    }

    fn absolute(&self, raw: &str) -> PathBuf {
        if let Some(home) = &self.home
            && let Some(rest) = home_relative(raw)
        {
            return home.join(rest);
        }
        #[cfg(windows)]
        let raw = &windows_path(raw);
        self.cwd.join(raw)
    }
}

/// `raw` in the form the rows have: a tool may also name `C:\a` as `/c/a`, as the shell of Git for Windows does, and
/// `a` as `a::$DATA`, the stream that is the file's content.
#[cfg(windows)]
fn windows_path(raw: &str) -> String {
    let raw = match raw.as_bytes() {
        [b'/', drive, b'/', ..] if drive.is_ascii_alphabetic() => {
            format!("{}:{}", char::from(*drive), &raw[2..])
        }
        _ => raw.to_string(),
    };
    let name = raw.rfind(['/', '\\']).map_or(0, |at| at + 1);
    let drive_only = name == 0 && raw.as_bytes().get(1) == Some(&b':');
    match raw[name..].find(':') {
        Some(stream) if !drive_only => raw[..name + stream].to_string(),
        _ => raw,
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::windows_path;

    #[test]
    fn every_way_to_name_a_file_is_the_one_the_rows_have() {
        assert_eq!(windows_path("/c/Users/a/.npmrc"), "c:/Users/a/.npmrc");
        assert_eq!(windows_path(r"C:\a\.npmrc::$DATA"), r"C:\a\.npmrc");
        assert_eq!(windows_path(r"C:\a\b"), r"C:\a\b");
        assert_eq!(windows_path("notes/a.txt"), "notes/a.txt");
        assert_eq!(windows_path("C:"), "C:");
    }
}

/// Whether the request is a plain read (`Read`), not a search or a write/edit.
fn is_read_tool(request: &PermissionRequest) -> bool {
    request.tool.as_deref() == Some("Read")
}

/// Whether the request is a search, which reads every file under the folder it names.
fn is_search(request: &PermissionRequest) -> bool {
    matches!(request.tool.as_deref(), Some("Grep" | "Glob"))
}

/// The part of `raw` after `~` when it is the home or a path in it.
fn home_relative(raw: &str) -> Option<&str> {
    if raw == "~" {
        Some("")
    } else {
        raw.strip_prefix("~/")
            .or_else(|| raw.strip_prefix("~\\").filter(|_| cfg!(windows)))
    }
}

/// `path` with every `.` and `..` taken out by its words alone, with no look at the disk.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The paths a request names: the `file_path`, `notebook_path` and `path` of its input, the folder a Glob's absolute
/// pattern starts in, and each of `paths` for an adapter that sends one.
fn paths_of(request: &PermissionRequest) -> Vec<String> {
    let mut paths: Vec<String> = request.paths.clone();
    let Some(input) = &request.input else {
        return paths;
    };
    for key in PATH_KEYS {
        if let Some(path) = input.get(key).and_then(|value| value.as_str()) {
            paths.push(path.to_string());
        }
    }
    if request.tool.as_deref() == Some("Glob")
        && let Some(pattern) = input.get("pattern").and_then(|value| value.as_str())
        && (crate::os::fs::is_rooted(pattern) || pattern.starts_with('~'))
    {
        paths.push(literal_start(pattern));
    }
    paths
}

/// The leading words of a glob pattern that hold none of its characters: the folder it looks in.
fn literal_start(pattern: &str) -> String {
    let literal: Vec<&str> = pattern
        .split(std::path::is_separator)
        .take_while(|word| !word.contains(['*', '?', '[', '{']))
        .collect();
    let joined = literal.join("/");
    if joined.is_empty() {
        "/".to_string()
    } else {
        joined
    }
}
