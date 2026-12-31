//! Daemon-held work queues for interactive sessions (0.11, Session queues; revision 35; ts-0463-jg).
//!
//! Each interactive session (the Desk, a planning session, or a New session) owns its own queue of entries
//! persisted in the daemon's SQLite store. Every operation takes the caller's resolved `session` from the daemon
//! (never from request params), so no caller can read or mutate another session's queue.
//!
//! Marking an entry `done` updates only the queue entry and never changes a task's status. An empty queue never
//! ends a session.

use crate::store::{SessionQueueStoreError, Store};
use collide_core::owner::SessionQueueEntry;
use std::sync::Arc;

/// Maximum UTF-8 byte length of an entry's free-form text.
pub const MAX_TEXT_BYTES: usize = 4096;
/// Maximum UTF-8 byte length of an entry's task key/id.
pub const MAX_TASK_BYTES: usize = 256;

/// Errors returned by [`SessionQueue`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionQueueError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    Store(String),
}

impl std::fmt::Display for SessionQueueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SessionQueueError::Invalid(m)
            | SessionQueueError::NotFound(m)
            | SessionQueueError::Conflict(m)
            | SessionQueueError::Store(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for SessionQueueError {}

/// Parses an entry id such as `sq-3` (or bare `3`) into its numeric row id.
pub fn parse_entry_id(id: &str) -> Result<i64, SessionQueueError> {
    let raw = id.trim();
    let digits = raw.strip_prefix("sq-").unwrap_or(raw);
    let seq: i64 = digits
        .parse()
        .ok()
        .filter(|n: &i64| *n > 0)
        .ok_or_else(|| {
            SessionQueueError::Invalid(format!("`{raw}` is not a valid session queue entry id"))
        })?;
    Ok(seq)
}

/// Service over the daemon's SQLite store for interactive session queues.
#[derive(Clone)]
pub struct SessionQueue {
    store: Arc<Store>,
}

impl SessionQueue {
    pub fn new(store: Arc<Store>) -> SessionQueue {
        SessionQueue { store }
    }

    /// Appends a `queued` entry to `session`. At least one of `task` or `text` must be non-empty.
    pub fn add(
        &self,
        session: &str,
        task: Option<&str>,
        text: &str,
        now_ms: u64,
    ) -> Result<SessionQueueEntry, SessionQueueError> {
        let task = task
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let text = text.trim();
        if task.is_none() && text.is_empty() {
            return Err(SessionQueueError::Invalid(
                "a session queue entry needs a task or text".to_string(),
            ));
        }
        if let Some(task) = task
            && task.len() > MAX_TASK_BYTES
        {
            return Err(SessionQueueError::Invalid(format!(
                "task id exceeds {MAX_TASK_BYTES} bytes"
            )));
        }
        if text.len() > MAX_TEXT_BYTES {
            return Err(SessionQueueError::Invalid(format!(
                "entry text exceeds {MAX_TEXT_BYTES} bytes"
            )));
        }
        self.store
            .session_queue_add(session, task, text, now_ms)
            .map_err(|e| SessionQueueError::Store(e.to_string()))
    }

    /// Returns all entries belonging to `session` in queue order.
    pub fn list(&self, session: &str) -> Result<Vec<SessionQueueEntry>, SessionQueueError> {
        self.store
            .session_queue_list(session)
            .map_err(|e| SessionQueueError::Store(e.to_string()))
    }

    /// Marks the first `queued` entry in `session` as `in_progress`, or returns `Ok(None)` when none are queued.
    /// Fails with [`SessionQueueError::Conflict`] if an entry is already `in_progress`.
    pub fn next(
        &self,
        session: &str,
        now_ms: u64,
    ) -> Result<Option<SessionQueueEntry>, SessionQueueError> {
        self.store
            .session_queue_next(session, now_ms)
            .map_err(|e| match e {
                SessionQueueStoreError::AlreadyInProgress(id) => SessionQueueError::Conflict(
                    format!("entry {id} is already in progress; mark it done first"),
                ),
                SessionQueueStoreError::NotFound(id) => {
                    SessionQueueError::NotFound(format!("no entry {id} in this session's queue"))
                }
                SessionQueueStoreError::NoneInProgress => {
                    SessionQueueError::NotFound("no entry is in progress in this session".into())
                }
                SessionQueueStoreError::Store(e) => SessionQueueError::Store(e.to_string()),
            })
    }

    /// Marks entry `id` (or the current `in_progress` entry when `id` is `None`) done in `session`.
    /// Entries belonging to another session are reported as not found.
    pub fn done(
        &self,
        session: &str,
        id: Option<&str>,
        now_ms: u64,
    ) -> Result<SessionQueueEntry, SessionQueueError> {
        let seq = id.map(parse_entry_id).transpose()?;
        self.store
            .session_queue_done(session, seq, now_ms)
            .map_err(|e| match e {
                SessionQueueStoreError::NotFound(id) => {
                    SessionQueueError::NotFound(format!("no entry {id} in this session's queue"))
                }
                SessionQueueStoreError::NoneInProgress => SessionQueueError::NotFound(
                    "no entry is in progress in this session's queue".to_string(),
                ),
                SessionQueueStoreError::AlreadyInProgress(id) => {
                    SessionQueueError::Conflict(format!("entry {id} is already in progress"))
                }
                SessionQueueStoreError::Store(e) => SessionQueueError::Store(e.to_string()),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use collide_core::owner::SessionQueueStatus;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> TempDir {
            let n = COUNTER.fetch_add(1, Ordering::SeqCst);
            let dir = std::env::temp_dir()
                .join(format!("collide-session-queue-{}-{n}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            if let Ok(entries) = fs::read_dir(&self.0) {
                for entry in entries.flatten() {
                    let _ = fs::remove_file(entry.path());
                }
            }
            let _ = fs::remove_dir(&self.0);
        }
    }

    fn open(dir: &TempDir) -> SessionQueue {
        let store = Arc::new(Store::open(&dir.0).unwrap());
        SessionQueue::new(store)
    }

    #[test]
    fn entries_are_ordered_per_session_and_isolated() {
        let dir = TempDir::new();
        let q = open(&dir);

        let a1 = q.add("desk-a", Some("plan:ts-1"), "first", 10).unwrap();
        let a2 = q.add("desk-a", None, "second", 20).unwrap();
        let b1 = q.add("desk-b", Some("plan:ts-2"), "other", 15).unwrap();

        assert_eq!(a1.status, SessionQueueStatus::Queued);
        assert_eq!(a1.position, 1);
        assert_eq!(a2.position, 2);
        assert_eq!(b1.position, 1);

        let list_a = q.list("desk-a").unwrap();
        let list_b = q.list("desk-b").unwrap();
        assert_eq!(
            list_a.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            vec![a1.id.as_str(), a2.id.as_str()]
        );
        assert_eq!(
            list_b.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            vec![b1.id.as_str()]
        );
    }

    #[test]
    fn next_allows_at_most_one_in_progress_and_empty_returns_none() {
        let dir = TempDir::new();
        let q = open(&dir);

        assert_eq!(q.next("desk-a", 1).unwrap(), None);

        let e1 = q.add("desk-a", None, "one", 10).unwrap();
        let e2 = q.add("desk-a", None, "two", 20).unwrap();

        let started = q.next("desk-a", 30).unwrap().unwrap();
        assert_eq!(started.id, e1.id);
        assert_eq!(started.status, SessionQueueStatus::InProgress);

        let err = q.next("desk-a", 40).unwrap_err();
        assert!(matches!(err, SessionQueueError::Conflict(_)), "{err:?}");

        let done = q.done("desk-a", None, 50).unwrap();
        assert_eq!(done.id, e1.id);
        assert_eq!(done.status, SessionQueueStatus::Done);

        let started2 = q.next("desk-a", 60).unwrap().unwrap();
        assert_eq!(started2.id, e2.id);
        q.done("desk-a", Some(&e2.id), 70).unwrap();

        assert_eq!(q.next("desk-a", 80).unwrap(), None);
    }

    #[test]
    fn done_cannot_mark_another_sessions_entry() {
        let dir = TempDir::new();
        let q = open(&dir);

        let a = q.add("desk-a", None, "mine", 10).unwrap();
        let err = q.done("desk-b", Some(&a.id), 20).unwrap_err();
        assert!(matches!(err, SessionQueueError::NotFound(_)), "{err:?}");

        let still = q.list("desk-a").unwrap();
        assert_eq!(still[0].status, SessionQueueStatus::Queued);
    }

    #[test]
    fn entries_survive_store_reopen() {
        let dir = TempDir::new();
        let (e1_id, e2_id) = {
            let q = open(&dir);
            let e1 = q.add("run-7", Some("plan:ts-9"), "kept queued", 10).unwrap();
            let e2 = q.add("run-7", None, "kept done", 20).unwrap();
            q.done("run-7", Some(&e2.id), 30).unwrap();
            (e1.id, e2.id)
        };

        let q = open(&dir);
        let rows = q.list("run-7").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, e1_id);
        assert_eq!(rows[0].task.as_deref(), Some("plan:ts-9"));
        assert_eq!(rows[0].status, SessionQueueStatus::Queued);
        assert_eq!(rows[1].id, e2_id);
        assert_eq!(rows[1].status, SessionQueueStatus::Done);
    }

    #[test]
    fn empty_entry_is_rejected() {
        let dir = TempDir::new();
        let q = open(&dir);
        let err = q.add("desk-a", Some("   "), "   ", 10).unwrap_err();
        assert!(matches!(err, SessionQueueError::Invalid(_)), "{err:?}");
        assert!(q.add("desk-a", Some("plan:ts-1"), "", 10).is_ok());
    }
}
