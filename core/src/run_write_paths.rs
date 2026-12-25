//! The board's extra write paths (0.7, Run guardrail keys; Stage 3e, "The board's extra write paths"; ts-0249-zx).
//!
//! `run.write_paths` is a list in the person's own files: a project's fixed `/tmp` folders that its tests make
//! (Collide's own use `/tmp/cdt-*` and the like). A repo's `config.yaml` may not set it, so a repo cannot widen its
//! own sandbox.
//!
//! Each entry is an absolute path that ends in `**` and has no other `*`: the sandbox allowed `/private/tmp/cdt-**`
//! the folder, its files and its sockets, `/private/tmp/cdt-*` only the folder, and `cdt-*/**` did not help
//! (`ts-0243-zv`, measured). The entries go into the snapshot's `allowWrite` as real paths, and never into a list of
//! sockets, which takes folders and not globs. This file holds the syntax and no IO: the host resolves the part
//! before the glob with the filesystem.

use std::fmt;

/// The settings key of the board's extra write paths.
pub const RUN_WRITE_PATHS_KEY: &str = "run.write_paths";

/// Why an entry is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WritePathProblem {
    Empty,
    /// It does not start with `/`.
    NotAbsolute,
    /// It does not end in `**`.
    NoTrailingStars,
    /// A `*` comes before the last two characters.
    EarlyStar,
    /// A `..` component.
    DotDot,
    /// It is `/**`: the whole disk.
    TooBroad,
}

impl fmt::Display for WritePathProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            WritePathProblem::Empty => "is empty",
            WritePathProblem::NotAbsolute => "is not an absolute path (it must start with `/`)",
            WritePathProblem::NoTrailingStars => {
                "does not end in `**` (`/tmp/cdt-*` allowed only the folder; write `/tmp/cdt-**`)"
            }
            WritePathProblem::EarlyStar => {
                "has a `*` before its last two (`/tmp/cdt-*/**` did not work; write `/tmp/cdt-**`)"
            }
            WritePathProblem::DotDot => "has a `..`; write the path out",
            WritePathProblem::TooBroad => "is the whole disk; name a folder",
        })
    }
}

/// `entry` with `/` between its folders: Windows writes either.
fn with_slashes(entry: &str) -> String {
    if cfg!(windows) {
        entry.replace('\\', "/")
    } else {
        entry.to_string()
    }
}

/// `entry` after the `C:` that an absolute path starts with on Windows.
fn after_disk(entry: &str) -> &str {
    match entry.as_bytes() {
        [disk, b':', ..] if cfg!(windows) && disk.is_ascii_alphabetic() => &entry[2..],
        _ => entry,
    }
}

/// Whether `entry` is a write path as `run.write_paths` takes one.
pub fn check_write_path(entry: &str) -> Result<(), WritePathProblem> {
    if entry.is_empty() {
        return Err(WritePathProblem::Empty);
    }
    let written = with_slashes(entry);
    let entry = written.as_str();
    let below_disk = after_disk(entry);
    if !below_disk.starts_with('/') {
        return Err(WritePathProblem::NotAbsolute);
    }
    let Some(prefix) = entry.strip_suffix("**") else {
        return Err(WritePathProblem::NoTrailingStars);
    };
    if prefix.contains('*') {
        return Err(WritePathProblem::EarlyStar);
    }
    if entry.split('/').any(|part| part == "..") {
        return Err(WritePathProblem::DotDot);
    }
    if after_disk(prefix) == "/" {
        return Err(WritePathProblem::TooBroad);
    }
    Ok(())
}

/// A checked entry as the folder to resolve with the filesystem (up to and including the last `/` before the glob) and
/// the rest to keep as written: `/tmp/cdt-**` is `("/tmp/", "cdt-**")`. `None` for an entry that does not pass
/// [`check_write_path`].
pub fn split_write_path(entry: &str) -> Option<(String, String)> {
    check_write_path(entry).ok()?;
    let entry = with_slashes(entry);
    let at = entry.rfind('/')? + 1;
    Some((entry[..at].to_string(), entry[at..].to_string()))
}
