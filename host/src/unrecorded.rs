//! The files a person's writes left uncommitted in a board's root checkout (0.4: edits made in the UI record when the
//! user presses Record). `record` commits exactly the files `apply` reported, so they are kept here, in a file of the
//! data folder, until they are committed. A file the person committed or restored by hand is no longer dirty, and
//! [`dirty`] leaves it out.

use collide_core::resolve::is_safe_token;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

const FOLDER: &str = "unrecorded";

/// Writes of several connections read and rewrite one file.
static WRITING: Mutex<()> = Mutex::new(());

fn path(data_dir: &Path, board: &str) -> io::Result<PathBuf> {
    if !is_safe_token(board) {
        return Err(io::Error::other(format!(
            "the board id `{board}` cannot name a file"
        )));
    }
    Ok(data_dir.join(FOLDER).join(format!("{board}.json")))
}

fn read(data_dir: &Path, board: &str) -> io::Result<BTreeSet<String>> {
    match fs::read(path(data_dir, board)?) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(error) => Err(error),
    }
}

/// Remembers `files`, paths from the root of the checkout. One that leaves the checkout is not git's to commit.
pub fn add(data_dir: &Path, board: &str, files: &[String]) -> io::Result<()> {
    let _writing = WRITING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut kept = read(data_dir, board)?;
    let inside = |file: &&String| {
        Path::new(file.as_str())
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    };
    let before = kept.len();
    kept.extend(files.iter().filter(inside).cloned());
    if kept.len() == before {
        return Ok(());
    }
    let path = path(data_dir, board)?;
    fs::create_dir_all(data_dir.join(FOLDER))?;
    let temporary = path.with_extension("tmp");
    fs::write(
        &temporary,
        serde_json::to_vec(&kept).map_err(io::Error::other)?,
    )?;
    fs::rename(temporary, path)
}

/// The remembered files that git still shows as changed in the checkout at `root`, in order.
pub fn dirty(data_dir: &Path, board: &str, root: &Path) -> io::Result<Vec<String>> {
    let kept = read(data_dir, board)?;
    if kept.is_empty() {
        return Ok(Vec::new());
    }
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "--literal-pathspecs",
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--",
        ])
        .args(&kept)
        .output()?;
    if !out.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    let changed: BTreeSet<String> = out
        .stdout
        .split(|byte| *byte == 0)
        .filter_map(|entry| entry.get(3..))
        .map(|file| String::from_utf8_lossy(file).into_owned())
        .collect();
    Ok(kept.intersection(&changed).cloned().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }

    #[test]
    fn only_remembered_files_that_are_still_dirty_are_listed() {
        let dir = std::env::temp_dir().join(format!("collide-unrecorded-{}", std::process::id()));
        let (data, root) = (dir.join("data"), dir.join("repo"));
        fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q"]);
        fs::write(root.join("done.md"), "a").unwrap();
        git(&root, &["add", "done.md"]);
        git(&root, &["commit", "-qm", "a"]);
        fs::write(root.join("new one.md"), "b").unwrap();
        fs::write(root.join("mine.md"), "c").unwrap();

        let files = ["done.md", "new one.md", "../out.md"].map(String::from);
        add(&data, "b1", &files).unwrap();

        assert_eq!(dirty(&data, "b1", &root).unwrap(), vec!["new one.md"]);
        assert!(dirty(&data, "b2", &root).unwrap().is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
