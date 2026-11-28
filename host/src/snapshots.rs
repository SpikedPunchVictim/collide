//! The person's snapshots of a lens (ts-0204-ea; 0.11, A view and a lens are two things): `snapshots/<name>.json` in
//! the person's board folder ([`UserScope::board_dir`]), beside the personal views and never in a repo.
//!
//! A snapshot holds a judgement at a moment: the agent's groups of task keys, each with its reason, and who made it and
//! when. It holds no expression, so it is never a view, and no task, so it does not follow the corpus. The words in it
//! are an agent's, so they are plain text within 0.9's caps: a lens over a cap is refused before anything is written,
//! and a file over one is not drawn.
//!
//! A snapshot's name is its file's name. A name with a path separator, `.` or `..`, a leading dot or a control
//! character is refused with plain text before the folder is touched, on every method that takes a name.

use crate::atomic_write::write_atomically;
use crate::user_packs::UserScope;
use collide_core::owner::{
    MAX_LENS_GROUP_NAME, MAX_LENS_GROUPS, MAX_LENS_IDS, MAX_LENS_REASON, MAX_LENS_TITLE,
    SnapshotEntry, SnapshotLens,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The longest snapshot name, in characters and in bytes (a file name holds at most 255, and `.json` follows).
const LONGEST_NAME: usize = 64;
const LONGEST_NAME_BYTES: usize = 200;
/// The longest a file is read: a lens at every cap is about 80 KB.
const LONGEST_FILE: u64 = 1024 * 1024;
/// The longest of what a lens says of who made it and when.
const LONGEST_STAMP: usize = 200;
/// The file's own version, so a later shape is told from this one.
const VERSION: u32 = 1;
const SUFFIX: &str = ".json";

/// Why a snapshot call was refused or failed. `Invalid` is what the caller sent, `Exists` and `Blocked` are what is on
/// disk, `NotFound` is a snapshot that is not there, and `Failed` is a read or write that did not work.
#[derive(Debug, PartialEq, Eq)]
pub enum SnapshotError {
    Invalid(String),
    Exists(String),
    NotFound(String),
    Blocked(String),
    Failed(String),
}

/// What a snapshot file holds.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotFile {
    version: u32,
    saved_at_ms: u64,
    lens: SnapshotLens,
}

/// The folder of the person's snapshots for `board`, or why the board's id cannot name one.
pub fn snapshots_dir(home: &Path, board: &str) -> Result<PathBuf, SnapshotError> {
    let scope = UserScope::new(home.to_path_buf(), board.to_string(), Vec::new());
    scope
        .board_dir()
        .map(|dir| dir.join("snapshots"))
        .map_err(SnapshotError::Invalid)
}

/// The name a person typed, as the snapshot's name: the words with spaces at the ends trimmed, or what to change. A
/// name is 1 to 64 characters and no control character, no `/` or `\`, not `.` or `..` and no leading dot.
pub fn check_snapshot_name(typed: &str) -> Result<String, SnapshotError> {
    let invalid = |why: String| Err(SnapshotError::Invalid(why));
    let name = typed.trim();
    if name.is_empty() {
        return invalid("the snapshot needs a name: type a word or two for it".to_string());
    }
    let length = name.chars().count();
    if length > LONGEST_NAME || name.len() > LONGEST_NAME_BYTES {
        return invalid(format!(
            "the snapshot name is {length} characters: use {LONGEST_NAME} or fewer"
        ));
    }
    if name.chars().any(char::is_control) {
        return invalid(format!(
            "the snapshot name {name:?} has a control character (a tab or a line break, for one): leave it out"
        ));
    }
    if name.contains(['/', '\\']) {
        return invalid(format!(
            "the snapshot name {name:?} has a `/` or a `\\`, which a file name cannot hold: leave it out"
        ));
    }
    if name == "." || name == ".." {
        return invalid(format!("`{name}` cannot name a snapshot: use another name"));
    }
    if name.starts_with('.') {
        return invalid(format!(
            "the snapshot name {name:?} starts with a dot, which would hide the file: start it with a letter"
        ));
    }
    Ok(name.to_string())
}

fn words(what: &str, text: &str, longest: usize) -> Result<(), SnapshotError> {
    let invalid = |why: String| Err(SnapshotError::Invalid(why));
    if text.trim().is_empty() {
        return invalid(format!("{what} is empty"));
    }
    let length = text.chars().count();
    if length > longest {
        return invalid(format!(
            "{what} is {length} characters: at most {longest} are kept"
        ));
    }
    if text.chars().any(char::is_control) {
        return invalid(format!(
            "{what} has a control character: a lens holds plain text"
        ));
    }
    Ok(())
}

/// Checks a lens against 0.9's caps, as the window's reducer checks the call that made it: 1 to 12 groups, each with a
/// name, a reason and at least one id, at most 500 ids in all, an id in one group only, and every word plain text.
pub fn check_lens(lens: &SnapshotLens) -> Result<(), SnapshotError> {
    let invalid = |why: String| Err(SnapshotError::Invalid(why));
    words("the lens title", &lens.title, MAX_LENS_TITLE)?;
    words("the time of the lens", &lens.at, LONGEST_STAMP)?;
    if let collide_core::owner::SnapshotSource::Agent { agent, model } = &lens.source {
        words("the agent of the lens", agent, LONGEST_STAMP)?;
        if !model.is_empty() {
            words("the model of the lens", model, LONGEST_STAMP)?;
        }
    }
    let count = lens.groups.len();
    if count == 0 || count > MAX_LENS_GROUPS {
        return invalid(format!(
            "a lens has 1 to {MAX_LENS_GROUPS} groups: this one has {count}"
        ));
    }
    let mut seen = BTreeSet::new();
    for group in &lens.groups {
        words("a group name", &group.name, MAX_LENS_GROUP_NAME)?;
        words(
            &format!("the reason of group {:?}", group.name),
            &group.reason,
            MAX_LENS_REASON,
        )?;
        if group.ids.is_empty() {
            return invalid(format!("group {:?} needs at least one id", group.name));
        }
        for id in &group.ids {
            if id.trim().is_empty() || id.chars().any(char::is_control) {
                return invalid(format!(
                    "group {:?} has an id that is not plain text",
                    group.name
                ));
            }
            if !seen.insert(id.as_str()) {
                return invalid(format!(
                    "id {id} is in more than one group: put each id in one group only"
                ));
            }
        }
    }
    if seen.len() > MAX_LENS_IDS {
        return invalid(format!(
            "a lens names at most {MAX_LENS_IDS} ids: this one names {}",
            seen.len()
        ));
    }
    Ok(())
}

fn file_of(name: &str) -> String {
    format!("{name}{SUFFIX}")
}

/// The folder is there as a real folder, or not there at all: nothing is written or read through a link.
fn check_folder(folder: &Path) -> Result<bool, SnapshotError> {
    match fs::symlink_metadata(folder) {
        Ok(found) if found.is_dir() => Ok(true),
        Ok(_) => Err(SnapshotError::Blocked(format!(
            "{} is a link or not a folder, so no snapshot is read or written through it",
            folder.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(SnapshotError::Failed(format!(
            "{}: {error}",
            folder.display()
        ))),
    }
}

/// Writes `lens` as the snapshot `name`, stamped `saved_at_ms`, and returns the path. The lens and the name are checked
/// first. A snapshot of that name is replaced only with `overwrite`. The file is readable by the person alone.
pub fn save_snapshot(
    home: &Path,
    board: &str,
    name: &str,
    lens: &SnapshotLens,
    saved_at_ms: u64,
    overwrite: bool,
) -> Result<PathBuf, SnapshotError> {
    let name = check_snapshot_name(name)?;
    check_lens(lens)?;
    let folder = snapshots_dir(home, board)?;
    let file = file_of(&name);
    let path = folder.join(&file);
    let there = check_folder(&folder)?;
    if there {
        match fs::symlink_metadata(&path) {
            Ok(found) if !found.is_file() => {
                return Err(SnapshotError::Blocked(format!(
                    "{} is not a regular file (a link, for one), so it is not replaced",
                    path.display()
                )));
            }
            Ok(_) if !overwrite => {
                return Err(SnapshotError::Exists(format!(
                    "a snapshot named {name:?} is already there: save with overwrite to replace it"
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(SnapshotError::Failed(format!(
                    "{}: {error}",
                    path.display()
                )));
            }
        }
    }
    let held = SnapshotFile {
        version: VERSION,
        saved_at_ms,
        lens: lens.clone(),
    };
    let mut text = serde_json::to_vec_pretty(&held).map_err(|error| {
        SnapshotError::Failed(format!("the snapshot cannot be written: {error}"))
    })?;
    text.push(b'\n');
    fs::create_dir_all(&folder)
        .map_err(|error| SnapshotError::Failed(format!("{}: {error}", folder.display())))?;
    write_atomically(&folder, &file, &text, 0o600, |file| file)
        .map_err(|error| SnapshotError::Failed(error.to_string()))?;
    Ok(path)
}

/// Reads and checks one file of the folder: a regular file, within the size cap, that parses as a snapshot of this
/// version and whose lens is within the caps.
fn read_file(path: &Path) -> Result<SnapshotFile, String> {
    let meta = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if !meta.is_file() {
        return Err("it is not a regular file".to_string());
    }
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|file| file.take(LONGEST_FILE + 1).read_to_string(&mut text))
        .map_err(|error| error.to_string())?;
    if text.len() as u64 > LONGEST_FILE {
        return Err(format!("it is over {LONGEST_FILE} bytes"));
    }
    let held: SnapshotFile =
        serde_json::from_str(&text).map_err(|error| format!("it is not a snapshot: {error}"))?;
    if held.version != VERSION {
        return Err(format!(
            "it is version {}, and this Collide reads version {VERSION}",
            held.version
        ));
    }
    match check_lens(&held.lens) {
        Ok(()) => Ok(held),
        Err(SnapshotError::Invalid(why)) => Err(why),
        Err(other) => Err(format!("{other:?}")),
    }
}

/// One snapshot, by name.
pub fn read_snapshot(
    home: &Path,
    board: &str,
    name: &str,
) -> Result<(String, u64, SnapshotLens), SnapshotError> {
    let name = check_snapshot_name(name)?;
    let folder = snapshots_dir(home, board)?;
    let missing = || SnapshotError::NotFound(format!("there is no snapshot named {name:?}"));
    if !check_folder(&folder)? {
        return Err(missing());
    }
    let path = folder.join(file_of(&name));
    if fs::symlink_metadata(&path).is_err() {
        return Err(missing());
    }
    let held = read_file(&path).map_err(|why| {
        SnapshotError::Failed(format!("the snapshot {name:?} cannot be opened: {why}"))
    })?;
    Ok((name, held.saved_at_ms, held.lens))
}

/// The person's snapshots of `board`, newest first, and a sentence for each `.json` file that is not one that can be
/// opened. A folder that is not there holds none.
pub fn list_snapshots(
    home: &Path,
    board: &str,
) -> Result<(Vec<SnapshotEntry>, Vec<String>), SnapshotError> {
    let folder = snapshots_dir(home, board)?;
    if !check_folder(&folder)? {
        return Ok((Vec::new(), Vec::new()));
    }
    let entries = fs::read_dir(&folder)
        .map_err(|error| SnapshotError::Failed(format!("{}: {error}", folder.display())))?;
    let mut files: Vec<String> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|file| file.ends_with(SUFFIX))
        .collect();
    files.sort();
    let mut found = Vec::new();
    let mut problems = Vec::new();
    for file in files {
        let name = file.trim_end_matches(SUFFIX).to_string();
        if check_snapshot_name(&name).as_deref() != Ok(name.as_str()) {
            problems.push(format!(
                "{file} is not named as a snapshot is, so it is not listed"
            ));
            continue;
        }
        match read_file(&folder.join(&file)) {
            Ok(held) => found.push(SnapshotEntry {
                name,
                saved_at_ms: held.saved_at_ms,
                source: held.lens.source.clone(),
                groups: u32::try_from(held.lens.groups.len()).unwrap_or(u32::MAX),
                tasks: u32::try_from(
                    held.lens
                        .groups
                        .iter()
                        .map(|group| group.ids.len())
                        .sum::<usize>(),
                )
                .unwrap_or(u32::MAX),
            }),
            Err(why) => problems.push(format!("{file}: {why}")),
        }
    }
    found.sort_by(|a, b| {
        b.saved_at_ms
            .cmp(&a.saved_at_ms)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok((found, problems))
}

/// Deletes the snapshot `name`. A file that is not a regular file is not touched.
pub fn delete_snapshot(home: &Path, board: &str, name: &str) -> Result<(), SnapshotError> {
    let name = check_snapshot_name(name)?;
    let folder = snapshots_dir(home, board)?;
    let missing = || SnapshotError::NotFound(format!("there is no snapshot named {name:?}"));
    if !check_folder(&folder)? {
        return Err(missing());
    }
    let path = folder.join(file_of(&name));
    match fs::symlink_metadata(&path) {
        Ok(found) if found.is_file() => fs::remove_file(&path)
            .map_err(|error| SnapshotError::Failed(format!("{}: {error}", path.display()))),
        Ok(_) => Err(SnapshotError::Blocked(format!(
            "{} is not a regular file (a link, for one), so it is not deleted",
            path.display()
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(missing()),
        Err(error) => Err(SnapshotError::Failed(format!(
            "{}: {error}",
            path.display()
        ))),
    }
}
