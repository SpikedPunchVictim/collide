//! A test double of the filesystem helper that clones a person's cache into a board's cache (ts-0257-gs). It records
//! every call, and either refuses (a volume without clones) or "clones" by making the new folder with one file that
//! says where it came from. It copies nothing, so a test can say that no file of the person's reached a cache.

use collide_host::toolchain_cache::CloneTree;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What the double does with a call.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The new folder is made with the file [`FROM_FILE`] naming the source.
    Clone,
    /// A volume without clones: the call fails and nothing is made.
    Refuse,
}

/// The file a "clone" of the double holds, with the source's path as its text.
pub const FROM_FILE: &str = "cloned-from";

pub struct RecordingClone {
    answer: Answer,
    refused_from: Option<PathBuf>,
    calls: Mutex<Vec<(PathBuf, PathBuf)>>,
}

impl RecordingClone {
    pub fn new(answer: Answer) -> Arc<RecordingClone> {
        Arc::new(RecordingClone {
            answer,
            refused_from: None,
            calls: Mutex::new(Vec::new()),
        })
    }

    /// Clones every source but `from`, whose clone is refused (a cache on another volume).
    pub fn refusing_only(from: &Path) -> Arc<RecordingClone> {
        Arc::new(RecordingClone {
            answer: Answer::Clone,
            refused_from: Some(from.to_path_buf()),
            calls: Mutex::new(Vec::new()),
        })
    }

    /// Every call so far, as `(from, to)`.
    pub fn calls(&self) -> Vec<(PathBuf, PathBuf)> {
        self.calls.lock().unwrap().clone()
    }
}

impl CloneTree for RecordingClone {
    fn clone_tree(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.calls
            .lock()
            .unwrap()
            .push((from.to_path_buf(), to.to_path_buf()));
        let refused = self.answer == Answer::Refuse || self.refused_from.as_deref() == Some(from);
        if refused {
            return Err(io::Error::other("the volume does not clone"));
        }
        fs::create_dir(to)?;
        fs::write(to.join(FROM_FILE), from.to_string_lossy().as_bytes())
    }
}
