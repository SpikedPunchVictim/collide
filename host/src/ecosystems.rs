//! The person's choice of build caches for each board (ts-0623-ec), in `<data folder>/ecosystems/<board>.json`. It is
//! outside every repository, so no repository turns a cache on. No file: the person was not asked yet.

use collide_core::resolve::is_safe_token;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const FOLDER: &str = "ecosystems";

fn path(data_dir: &Path, board: &str) -> io::Result<PathBuf> {
    if !is_safe_token(board) {
        return Err(io::Error::other(format!(
            "the board id `{board}` cannot name a file"
        )));
    }
    Ok(data_dir.join(FOLDER).join(format!("{board}.json")))
}

/// The top-level names of the repository at `root`.
pub fn top_level(root: &Path) -> io::Result<Vec<String>> {
    fs::read_dir(root)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect()
}

/// The caches the person turned on for `board`; `None` when they were not asked yet.
pub fn read(data_dir: &Path, board: &str) -> io::Result<Option<Vec<String>>> {
    match fs::read(path(data_dir, board)?) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(io::Error::other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Records the person's choice; an empty list is "none, and do not ask again".
pub fn write(data_dir: &Path, board: &str, enabled: &[String]) -> io::Result<()> {
    let path = path(data_dir, board)?;
    fs::create_dir_all(data_dir.join(FOLDER))?;
    let temporary = path.with_extension("tmp");
    fs::write(
        &temporary,
        serde_json::to_vec(enabled).map_err(io::Error::other)?,
    )?;
    fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_read_back_and_no_file_means_not_asked() {
        let dir = std::env::temp_dir().join(format!("collide-ecosystems-{}", std::process::id()));
        assert_eq!(read(&dir, "b1").unwrap(), None);
        write(&dir, "b1", &["go".to_string()]).unwrap();
        assert_eq!(read(&dir, "b1").unwrap(), Some(vec!["go".to_string()]));
        write(&dir, "b1", &[]).unwrap();
        assert_eq!(read(&dir, "b1").unwrap(), Some(Vec::new()));
        assert!(read(&dir, "../x").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
