//! A run's token (0.2, The CLI's token): the file `token` in the run's folder, which the run's `collide` signs in with.
//! The daemon writes it when a phase starts and removes it when the run ends ([`crate::file_run::FileRuns`]); this
//! module is how it is found again: by the run, for the CLI, and by the token, for the daemon.
//!
//! The file is the one source. A run that ended has no file, so its token finds nothing; a daemon that starts again
//! finds a live run's token where it was left, with nothing to read back into memory.

use crate::auth;
use crate::file_run::RUN_TOKEN_FILE;
use collide_core::owner::tokens_match;
use collide_core::resolve::is_safe_token;
use std::fs;
use std::path::{Path, PathBuf};

/// Where the run `run` keeps its token. `None` when `run` is not a safe token (0.5): it can come from text the run
/// controls, and a path is not built from it.
pub fn token_path(runs_dir: &Path, run: &str) -> Option<PathBuf> {
    is_safe_token(run).then(|| runs_dir.join(run).join(RUN_TOKEN_FILE))
}

/// The run whose token file holds `token`, or `None`. A file whose mode is not `0600`, a link and a file that is not
/// text are not read as a token, as the owner's file is not ([`auth::read_token_file`]). An empty token matches
/// nothing.
pub fn run_of_token(runs_dir: &Path, token: &str) -> Option<String> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    let entries = fs::read_dir(runs_dir).ok()?;
    for entry in entries.flatten() {
        let Some(run) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Some(path) = token_path(runs_dir, &run) else {
            continue;
        };
        let Ok(held) = auth::read_token_file(&path) else {
            continue;
        };
        let held = held.trim();
        if !held.is_empty() && tokens_match(token, held) {
            return Some(run);
        }
    }
    None
}
