//! The files a person's writes left uncommitted in a board's root checkout (0.4: edits made in the UI record when the
//! user presses Record). `record` commits exactly the files `apply` reported, so they are kept here, in a file of the
//! data folder, each with the blob `HEAD` had for it when it was written. [`dirty`] forgets one that is no longer
//! dirty, or whose blob in `HEAD` has changed since: it was committed, and a later edit to it is not the app's.

use collide_core::resolve::is_safe_token;
use std::collections::{BTreeMap, BTreeSet};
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

/// Each remembered file, with its blob in `HEAD` at the write; none for a file `HEAD` does not have.
type Kept = BTreeMap<String, Option<String>>;

fn read(data_dir: &Path, board: &str) -> io::Result<Kept> {
    match fs::read(path(data_dir, board)?) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Kept::new()),
        Err(error) => Err(error),
    }
}

fn write(data_dir: &Path, board: &str, kept: &Kept) -> io::Result<()> {
    let path = path(data_dir, board)?;
    fs::create_dir_all(data_dir.join(FOLDER))?;
    let temporary = path.with_extension("tmp");
    fs::write(
        &temporary,
        serde_json::to_vec(kept).map_err(io::Error::other)?,
    )?;
    fs::rename(temporary, path)
}

fn git(root: &Path, args: &[&str], files: &[&String]) -> io::Result<Vec<u8>> {
    let out = Command::new("git")
        .current_dir(root)
        .arg("--literal-pathspecs")
        .args(args)
        .arg("--")
        .args(files)
        .output()?;
    if !out.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(out.stdout)
}

/// The blob `HEAD` has for each of `files`. A file it does not have, or a checkout with no commit, has no entry.
fn head_blobs(root: &Path, files: &[&String]) -> io::Result<BTreeMap<String, String>> {
    if git(root, &["rev-parse", "-q", "--verify", "HEAD"], &[]).is_err() {
        return Ok(BTreeMap::new());
    }
    let listed = git(root, &["ls-tree", "-z", "HEAD"], files)?;
    Ok(listed
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            let (about, file) = std::str::from_utf8(entry).ok()?.split_once('\t')?;
            let blob = about.rsplit(' ').next()?;
            Some((file.to_string(), blob.to_string()))
        })
        .collect())
}

/// Remembers `files`, paths from the root of the checkout at `root`. One that leaves the checkout is not git's to
/// commit.
pub fn add(data_dir: &Path, board: &str, root: &Path, files: &[String]) -> io::Result<()> {
    let _writing = WRITING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let inside: Vec<&String> = files
        .iter()
        .filter(|file| {
            Path::new(file.as_str())
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        })
        .collect();
    if inside.is_empty() {
        return Ok(());
    }
    let blobs = head_blobs(root, &inside)?;
    let mut kept = read(data_dir, board)?;
    // A file remembered before takes the blob of now: it was written again.
    kept.extend(
        inside
            .into_iter()
            .map(|file| (file.clone(), blobs.get(file).cloned())),
    );
    write(data_dir, board, &kept)
}

/// The remembered files that still wait in the checkout at `root`, in order. The others are forgotten.
pub fn dirty(data_dir: &Path, board: &str, root: &Path) -> io::Result<Vec<String>> {
    let _writing = WRITING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut kept = read(data_dir, board)?;
    if kept.is_empty() {
        return Ok(Vec::new());
    }
    let files: Vec<&String> = kept.keys().collect();
    let status = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
        ],
        &files,
    )?;
    let changed: BTreeSet<String> = status
        .split(|byte| *byte == 0)
        .filter_map(|entry| entry.get(3..))
        .map(|file| String::from_utf8_lossy(file).into_owned())
        .collect();
    let blobs = head_blobs(root, &files)?;
    let before = kept.len();
    kept.retain(|file, blob| changed.contains(file) && blobs.get(file) == blob.as_ref());
    if kept.len() != before {
        write(data_dir, board, &kept)?;
    }
    Ok(kept.into_keys().collect())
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
        add(&data, "b1", &root, &files).unwrap();

        assert_eq!(dirty(&data, "b1", &root).unwrap(), vec!["new one.md"]);
        assert!(dirty(&data, "b2", &root).unwrap().is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_committed_file_is_forgotten_until_it_is_written_again() {
        let dir = std::env::temp_dir().join(format!("collide-recorded-{}", std::process::id()));
        let (data, root) = (dir.join("data"), dir.join("repo"));
        fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q"]);
        let file = root.join("task.md");
        let files = ["task.md".to_string()];
        let commit = || {
            git(&root, &["add", "task.md"]);
            git(&root, &["commit", "-qm", "a"]);
        };

        // Untracked at the write, then committed and edited by hand before anyone asks.
        fs::write(&file, "app").unwrap();
        add(&data, "b1", &root, &files).unwrap();
        commit();
        fs::write(&file, "hand").unwrap();
        assert!(dirty(&data, "b1", &root).unwrap().is_empty());

        // Tracked at the write: the same.
        fs::write(&file, "app again").unwrap();
        add(&data, "b1", &root, &files).unwrap();
        assert_eq!(dirty(&data, "b1", &root).unwrap(), files);
        commit();
        fs::write(&file, "hand again").unwrap();
        assert!(dirty(&data, "b1", &root).unwrap().is_empty());

        // Restored by hand: forgotten once seen clean.
        add(&data, "b1", &root, &files).unwrap();
        git(&root, &["checkout", "-q", "--", "task.md"]);
        assert!(dirty(&data, "b1", &root).unwrap().is_empty());
        fs::write(&file, "hand once more").unwrap();
        assert!(dirty(&data, "b1", &root).unwrap().is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
