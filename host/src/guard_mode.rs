//! A run's guard mode from the user's files (ts-0246-ft; 0.3, 0.7 Run guardrail keys).
//!
//! The user default is `run.guard_mode` in `~/.config/collide/config.yaml`, and a board's is the same key in
//! `~/.config/collide/boards/<board-id>/config.yaml`. The repo's file is never read for it: a repo's run mode would
//! decide for every developer how much their runs ask, so `core` refuses the key there and this reads no repo file.
//!
//! A value in a file that is not one of the two words refuses the run, naming the file, the key and the words. A
//! refused value is not skipped here as the settings layers skip one: a run that fell back to `contained` on a typo
//! would ask less than the person meant.

use crate::adapters::claude::user_config::read_user_config;
use crate::adapters::claude::user_flags::user_flags;
use crate::settings_files::{read_config_file, user_config_dir};
use collide_core::guard_mode::{GUARD_MODE_KEY, GuardChoice, GuardMode, resolve_guard_mode};
use collide_core::owner::{RunGuardResult, UserFlag};
use collide_core::presence::Presence;
use collide_core::resolve::is_safe_token;
use std::path::Path;

/// The mode a user settings file holds, or `None` when it holds none (or is not there).
fn mode_in(path: &Path) -> Result<Option<GuardMode>, String> {
    let file = read_config_file(path)?;
    let Some(text) = file.run.guard_mode else {
        return Ok(None);
    };
    GuardMode::parse(&text).map(Some).ok_or_else(|| {
        let words: Vec<String> = GuardMode::ALL
            .iter()
            .map(|mode| format!("`{}`", mode.as_str()))
            .collect();
        format!(
            "{}: `{GUARD_MODE_KEY}` is `{text}`, which is not one of {}",
            path.display(),
            words.join(" and ")
        )
    })
}

/// The guard mode of a launch for `board` (`None` for a run with no board, as a file run has none), with where it
/// came from. `launch` is the launch's own choice. `author_untrusted` is the 0.9 signal: no code reads a task's
/// author yet, so every caller passes `false` until Stage 6c brings the GitHub provider.
pub fn resolve(
    home: Option<&Path>,
    board: Option<&str>,
    launch: Option<GuardMode>,
    author_untrusted: bool,
) -> Result<GuardChoice, String> {
    let Some(home) = home.filter(|home| !home.as_os_str().is_empty()) else {
        return Ok(resolve_guard_mode(launch, None, None, author_untrusted));
    };
    let dir = user_config_dir(home);
    let default = mode_in(&dir.join("config.yaml"))?;
    let board = match board {
        Some(board) if is_safe_token(board) => {
            mode_in(&dir.join("boards").join(board).join("config.yaml"))?
        }
        Some(board) => {
            return Err(format!(
                "the board id `{board}` is not a safe token, so its settings file is not read"
            ));
        }
        None => None,
    };
    Ok(resolve_guard_mode(launch, board, default, author_untrusted))
}

/// The flags of the person's own Claude settings for a run of `mode` (ts-0256-jw), read as the launch line will load
/// them (the default `config: user`: the call names no role). A file that cannot be read leaves them out, as the run
/// fingerprint does; the start logs why.
fn flags_of_user_settings(home: Option<&Path>, mode: GuardMode) -> Vec<UserFlag> {
    let home = home.and_then(Path::to_str);
    match read_user_config(home, None) {
        Ok(config) => user_flags(&config, mode),
        Err(_) => Vec::new(),
    }
}

/// What `run.guard` answers: the mode, its source and, for an untrusted author, why; the presence a launch with the
/// same value would record (`present` when the launch names none); and the flags of the person's own Claude settings.
pub fn facts(
    home: Option<&Path>,
    board: &str,
    launch: Option<GuardMode>,
    presence: Option<Presence>,
    author_untrusted: bool,
) -> Result<RunGuardResult, String> {
    let choice = resolve(home, Some(board), launch, author_untrusted)?;
    Ok(RunGuardResult {
        guard_mode: choice.mode,
        source: choice.source,
        reason: choice.reason().map(str::to_string),
        presence: presence.unwrap_or_default(),
        flags: flags_of_user_settings(home, choice.mode),
    })
}
