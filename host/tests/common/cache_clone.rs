//! A test double of the filesystem helper that clones a person's cache into a board's cache (ts-0257-gs). It records
//! every call, and either refuses (a volume without clones) or "clones" by making the new folder with one file that
//! says where it came from. It copies nothing, so a test can say that no file of the person's reached a cache.

use collide_host::toolchain_cache::CloneTree;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// What the double does with a call.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The new folder is made with the file [`FROM_FILE`] naming the source.
    Clone,
    /// A volume without clones: the call fails and nothing is made.
    Refuse,
    /// [`HeldClone`] only: the call says it cloned and makes nothing, so the folder cannot be put in place (a cache
    /// that cannot be made).
    Vanish,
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

/// How long any wait of [`HeldClone`] lasts before it gives up: a test that forgot to release is an error, not a hang.
const HELD_DEADLINE: Duration = Duration::from_secs(20);

/// What the double has seen, under one lock with the condition both sides wait on.
#[derive(Default)]
struct Held {
    calls: Vec<(PathBuf, PathBuf)>,
    released: bool,
}

/// A test double that blocks every clone until the test lets it go ([`HeldClone::release`]), so a test can look at the
/// daemon while a clone is in progress, with no real clone and no sleep. After the release it answers as
/// [`RecordingClone`] does: it "clones", or refuses. A wait that lasts [`HELD_DEADLINE`] ends the clone with an error.
/// Dropping it releases it, so no thread of a daemon stays blocked on it.
pub struct HeldClone {
    answer: Answer,
    /// The one board whose clones are held (a folder name in the new folder's path); every board's when not set.
    only: Mutex<Option<String>>,
    held: Mutex<Held>,
    changed: Condvar,
}

impl HeldClone {
    /// Blocks every clone; once released, each one goes as `answer` says.
    pub fn new(answer: Answer) -> Arc<HeldClone> {
        Arc::new(HeldClone {
            answer,
            only: Mutex::new(None),
            held: Mutex::new(Held::default()),
            changed: Condvar::new(),
        })
    }

    /// Holds only the clones into the cache of `board`; those of any other board are made at once.
    pub fn hold_only(&self, board: &str) {
        *self.only.lock().unwrap() = Some(board.to_string());
    }

    /// Every call so far, as `(from, to)`: those that are blocked too.
    pub fn calls(&self) -> Vec<(PathBuf, PathBuf)> {
        self.held.lock().unwrap().calls.clone()
    }

    /// Waits until a clone is blocked in the double (`calls` is at least `count`).
    pub fn wait_for_calls(&self, count: usize) {
        let held = self.held.lock().unwrap();
        let (held, timeout) = self
            .changed
            .wait_timeout_while(held, HELD_DEADLINE, |held| held.calls.len() < count)
            .unwrap();
        assert!(
            !timeout.timed_out(),
            "no clone reached the double: {} calls, wanted {count}",
            held.calls.len()
        );
    }

    /// Lets every blocked clone and every later one go.
    pub fn release(&self) {
        self.held.lock().unwrap().released = true;
        self.changed.notify_all();
    }
}

impl Drop for HeldClone {
    fn drop(&mut self) {
        self.release();
    }
}

impl CloneTree for HeldClone {
    fn clone_tree(&self, from: &Path, to: &Path) -> io::Result<()> {
        let holds = match self.only.lock().unwrap().as_deref() {
            Some(board) => to.components().any(|part| part.as_os_str() == board),
            None => true,
        };
        let mut held = self.held.lock().unwrap();
        held.calls.push((from.to_path_buf(), to.to_path_buf()));
        self.changed.notify_all();
        if holds {
            let (held, timeout) = self
                .changed
                .wait_timeout_while(held, HELD_DEADLINE, |held| !held.released)
                .unwrap();
            drop(held);
            if timeout.timed_out() {
                return Err(io::Error::other("the test never released the clone"));
            }
        } else {
            drop(held);
        }
        match self.answer {
            Answer::Refuse => return Err(io::Error::other("the volume does not clone")),
            Answer::Vanish => return Ok(()),
            Answer::Clone => {}
        }
        fs::create_dir(to)?;
        fs::write(to.join(FROM_FILE), from.to_string_lossy().as_bytes())
    }
}
