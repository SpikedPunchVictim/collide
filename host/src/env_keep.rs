//! The keep list of the scrub, from the user's files (ts-0247-vb; 0.2, 0.7 Run guardrail keys).
//!
//! `run.env_keep` is a list of environment variable names a run's agent keeps although the scrub would remove them. It
//! is in `~/.config/collide/config.yaml` for every board and in `~/.config/collide/boards/<board-id>/config.yaml` for
//! one board; a run gets both lists together. The repo's file is never read for it: a committed list would hand the
//! person's secrets to agents, so `core` refuses the key there and this reads no repo file.

use crate::settings_files::{read_config_file, user_config_dir};
use collide_core::resolve::is_safe_token;
use std::collections::BTreeSet;
use std::path::Path;

/// The names the user keeps for a run on `board` (`None` for a run with no board, as a file run has none): the two
/// files' lists together, sorted, each once. A file that is there and wrong is an error naming it, as the guard mode's
/// is, so a run does not start with a keep list it could not read.
pub fn read(home: Option<&Path>, board: Option<&str>) -> Result<Vec<String>, String> {
    let Some(home) = home.filter(|home| !home.as_os_str().is_empty()) else {
        return Ok(Vec::new());
    };
    let dir = user_config_dir(home);
    let mut names = BTreeSet::new();
    let mut add = |path: &Path| -> Result<(), String> {
        names.extend(read_config_file(path)?.run.env_keep.into_iter().flatten());
        Ok(())
    };
    add(&dir.join("config.yaml"))?;
    match board {
        Some(board) if is_safe_token(board) => {
            add(&dir.join("boards").join(board).join("config.yaml"))?;
        }
        Some(board) => {
            return Err(format!(
                "the board id `{board}` is not a safe token, so its settings file is not read"
            ));
        }
        None => {}
    }
    Ok(names.into_iter().collect())
}
