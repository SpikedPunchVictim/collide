//! Per-board Up next lists held by the daemon (0.11, Up next; revision 21; ts-0469-gy).
//!
//! One ordered list per board, persisted in the daemon's SQLite store so every state (`pending`, `running`, `landed`,
//! `paused`, `skipped`) survives a restart.
//!
//! Rules:
//! - Entries run strictly one after another by default: the next entry starts only once the previous has landed (or
//!   been skipped by the person).
//! - When `overlap` is turned on, independent entries may run concurrently up to `cap`. Entries sharing a task key or
//!   waiting on an unlanded `blocked_by` task inside the list still wait.
//! - A run that fails, is stopped, or is refused pauses the list and exposes a `QueueKind::UpNextPaused` item until
//!   the person resumes, skips, or removes the paused entry.
//! - Every entry records `added_by` (the daemon sets it from the caller; never a client parameter).

use crate::store::{Store, UpNextNewEntry, UpNextStoreError};
use collide_core::owner::{
    AnswerKind, QueueItem, QueueKind, UpNextAddedBy, UpNextEntry, UpNextGroupMode, UpNextKind,
    UpNextList, UpNextStatus,
};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Prefix of derived `QueueKind::UpNextPaused` item ids (`up-next:<board>`).
pub const QUEUE_ITEM_PREFIX: &str = "up-next:";

/// Maximum UTF-8 byte length of an entry's task key.
pub const MAX_TASK_BYTES: usize = 256;
/// Maximum UTF-8 byte length of an entry's optional label.
pub const MAX_LABEL_BYTES: usize = 256;
/// Maximum number of tasks allowed in a single entry.
pub const MAX_ENTRY_TASKS: usize = 128;

/// Errors returned by [`UpNext`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpNextError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    Store(String),
}

impl std::fmt::Display for UpNextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpNextError::Invalid(m)
            | UpNextError::NotFound(m)
            | UpNextError::Conflict(m)
            | UpNextError::Store(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for UpNextError {}

impl From<UpNextStoreError> for UpNextError {
    fn from(err: UpNextStoreError) -> Self {
        match err {
            UpNextStoreError::Invalid(m) => UpNextError::Invalid(m),
            UpNextStoreError::NotFound(m) => UpNextError::NotFound(m),
            UpNextStoreError::Conflict(m) => UpNextError::Conflict(m),
            UpNextStoreError::Store(e) => UpNextError::Store(e.to_string()),
        }
    }
}

/// Parses an entry id such as `un-3` (or bare `3`) into its numeric row id.
pub fn parse_entry_id(id: &str) -> Result<i64, UpNextError> {
    let raw = id.trim();
    let digits = raw.strip_prefix("un-").unwrap_or(raw);
    digits
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| UpNextError::Invalid(format!("`{raw}` is not a valid Up next entry id")))
}

/// Returns the board id for a `QueueKind::UpNextPaused` item id, if it matches [`QUEUE_ITEM_PREFIX`].
pub fn board_of_queue_item(item_id: &str) -> Option<&str> {
    let board = item_id.strip_prefix(QUEUE_ITEM_PREFIX)?;
    (!board.is_empty()).then_some(board)
}

/// Builds the derived Queue item for a paused board list, or `None` if the list is not paused.
pub fn queue_item_for_paused(list: &UpNextList) -> Option<QueueItem> {
    if !list.paused {
        return None;
    }
    let reason = list
        .paused_reason
        .clone()
        .unwrap_or_else(|| "a run failed, was stopped, or was refused".to_string());
    let task = list
        .paused_entry
        .as_deref()
        .and_then(|id| list.entries.iter().find(|e| e.id == id))
        .and_then(|e| e.tasks.first().cloned());
    Some(QueueItem {
        id: format!("{QUEUE_ITEM_PREFIX}{}", list.board),
        kind: QueueKind::UpNextPaused,
        run: list.paused_run.clone(),
        phase: None,
        task,
        since_ms: list.paused_since_ms.unwrap_or(0),
        title: format!("Up next paused: {reason}"),
        permission: None,
        host: None,
        source: None,
        detail: Some(reason),
        status: list.paused_entry.clone(),
        untrusted_input: false,
        cache: None,
        reset_ms: None,
        show: Vec::new(),
        tokens: Vec::new(),
        answers: vec![AnswerKind::Resume, AnswerKind::Proceed, AnswerKind::Discard],
    })
}

/// Result of probing a single `running` entry against live run/group state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunProbe {
    /// Still running, paused for human input, integrating, or ended waiting for review.
    Active,
    /// Work has landed on the line's ref.
    Merged { commit: Option<String> },
    /// Failed, or group member ended unmerged.
    Failed { reason: String },
    /// Stopped before landing.
    Stopped { reason: String },
}

/// Changes discovered when reconciling currently running entries of a list.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ReconcileOutcome {
    pub landed: Vec<(i64, Option<String>)>,
    /// First failed or stopped entry that should pause the list: `(seq, reason, run_id)`.
    pub paused: Option<(i64, String, Option<String>)>,
}

/// Pure reconciliation of `running` entries using caller-supplied `probe`.
pub fn reconcile_running(list: &UpNextList, probe: impl Fn(&UpNextEntry) -> RunProbe) -> ReconcileOutcome {
    let mut out = ReconcileOutcome::default();
    for entry in &list.entries {
        if entry.status != UpNextStatus::Running {
            continue;
        }
        let Ok(seq) = parse_entry_id(&entry.id) else {
            continue;
        };
        match probe(entry) {
            RunProbe::Active => {}
            RunProbe::Merged { commit } => out.landed.push((seq, commit)),
            RunProbe::Failed { reason } | RunProbe::Stopped { reason } => {
                if !list.paused && out.paused.is_none() {
                    out.paused = Some((seq, reason, entry.run_id.clone()));
                }
            }
        }
    }
    out
}

/// Returns entry ids that may start right now under the list's ordering, overlap, cap, and pause rules.
pub fn next_to_start(list: &UpNextList) -> Vec<String> {
    if list.paused {
        return Vec::new();
    }

    // Tasks referenced by at least one unfinished (`pending`, `running`, or `paused`) entry in this list.
    // A `blocked_by` task is satisfied once every entry in the list touching that task has landed or been skipped.
    let unfinished_tasks: BTreeSet<&str> = list
        .entries
        .iter()
        .filter(|e| !matches!(e.status, UpNextStatus::Landed | UpNextStatus::Skipped))
        .flat_map(|e| e.tasks.iter().map(String::as_str))
        .collect();

    if !list.overlap {
        // Strict sequential order: never launch another entry while any entry is already running.
        if list.entries.iter().any(|e| e.status == UpNextStatus::Running) {
            return Vec::new();
        }
        // Only the first unfinished entry can start.
        let Some(first) = list
            .entries
            .iter()
            .find(|e| !matches!(e.status, UpNextStatus::Landed | UpNextStatus::Skipped))
        else {
            return Vec::new();
        };
        if first.status != UpNextStatus::Pending {
            return Vec::new();
        }
        let deps_done = first
            .blocked_by
            .iter()
            .all(|dep| !unfinished_tasks.contains(dep.as_str()));
        return if deps_done {
            vec![first.id.clone()]
        } else {
            Vec::new()
        };
    }

    // Overlap mode: independent entries may run concurrently up to `cap`.
    let cap = usize::try_from(list.cap.max(1)).unwrap_or(1);
    let running_count = list
        .entries
        .iter()
        .filter(|e| e.status == UpNextStatus::Running)
        .count();
    if running_count >= cap {
        return Vec::new();
    }
    let slots = cap - running_count;

    // Tasks already occupied by running entries or earlier unfinished entries.
    let mut blocked_tasks: BTreeSet<&str> = list
        .entries
        .iter()
        .filter(|e| matches!(e.status, UpNextStatus::Running | UpNextStatus::Paused))
        .flat_map(|e| e.tasks.iter().map(String::as_str))
        .collect();

    let mut ready = Vec::new();
    for entry in &list.entries {
        if ready.len() >= slots {
            break;
        }
        if entry.status != UpNextStatus::Pending {
            continue;
        }
        let overlaps_active = entry
            .tasks
            .iter()
            .any(|t| blocked_tasks.contains(t.as_str()));
        let deps_done = entry
            .blocked_by
            .iter()
            .all(|dep| !unfinished_tasks.contains(dep.as_str()));
        if !overlaps_active && deps_done {
            ready.push(entry.id.clone());
        }
        // Hold this entry's tasks either way so a later pending entry touching the same task cannot jump ahead.
        for t in &entry.tasks {
            blocked_tasks.insert(t.as_str());
        }
    }
    ready
}

/// Service over the daemon's SQLite store for per-board Up next lists.
#[derive(Clone)]
pub struct UpNext {
    store: Arc<Store>,
}

/// Request fields for [`UpNext::add`].
#[derive(Debug, Clone)]
pub struct AddRequest {
    pub board: String,
    pub tasks: Vec<String>,
    pub kind: Option<UpNextKind>,
    pub label: Option<String>,
    pub blocked_by: Vec<String>,
    pub mode: Option<UpNextGroupMode>,
    pub workflow: Option<String>,
    pub added_by: UpNextAddedBy,
    pub now_ms: u64,
}

impl UpNext {
    pub fn new(store: Arc<Store>) -> Self {
        Self { store }
    }

    pub fn add(&self, req: AddRequest) -> Result<UpNextEntry, UpNextError> {
        let board = req.board.trim();
        if board.is_empty() {
            return Err(UpNextError::Invalid("board is required".to_string()));
        }
        let mut tasks = Vec::with_capacity(req.tasks.len());
        let mut seen = BTreeSet::new();
        for raw in req.tasks {
            let t = raw.trim();
            if t.is_empty() {
                continue;
            }
            if t.len() > MAX_TASK_BYTES {
                return Err(UpNextError::Invalid(format!(
                    "task id exceeds {MAX_TASK_BYTES} bytes"
                )));
            }
            if seen.insert(t.to_string()) {
                tasks.push(t.to_string());
            }
        }
        if tasks.is_empty() {
            return Err(UpNextError::Invalid(
                "an Up next entry needs at least one task".to_string(),
            ));
        }
        if tasks.len() > MAX_ENTRY_TASKS {
            return Err(UpNextError::Invalid(format!(
                "an Up next entry may have at most {MAX_ENTRY_TASKS} tasks"
            )));
        }
        let label = req
            .label
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref l) = label
            && l.len() > MAX_LABEL_BYTES
        {
            return Err(UpNextError::Invalid(format!(
                "label exceeds {MAX_LABEL_BYTES} bytes"
            )));
        }
        let kind = req.kind.unwrap_or(if tasks.len() > 1 {
            UpNextKind::Group
        } else {
            UpNextKind::Task
        });
        if kind == UpNextKind::Task && tasks.len() > 1 {
            return Err(UpNextError::Invalid(
                "a task entry may name only one task; use kind `group` for multiple tasks"
                    .to_string(),
            ));
        }
        let blocked_by: Vec<String> = req
            .blocked_by
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let workflow = req
            .workflow
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        self.store
            .up_next_add(&UpNextNewEntry {
                board: board.to_string(),
                kind,
                label,
                tasks,
                blocked_by,
                mode: req.mode,
                workflow,
                added_by: req.added_by,
                now_ms: req.now_ms,
            })
            .map_err(|e| UpNextError::Store(e.to_string()))
    }

    pub fn list(&self, board: &str) -> Result<UpNextList, UpNextError> {
        self.store
            .up_next_list(board)
            .map_err(|e| UpNextError::Store(e.to_string()))
    }

    pub fn move_entry(
        &self,
        board: &str,
        id: &str,
        position: u32,
        now_ms: u64,
    ) -> Result<UpNextList, UpNextError> {
        let seq = parse_entry_id(id)?;
        let pos = usize::try_from(position).unwrap_or(usize::MAX);
        self.store
            .up_next_move(board, seq, pos, now_ms)
            .map_err(Into::into)
    }

    pub fn remove(&self, board: &str, id: &str, now_ms: u64) -> Result<UpNextList, UpNextError> {
        let seq = parse_entry_id(id)?;
        self.store
            .up_next_remove(board, seq, now_ms)
            .map_err(Into::into)
    }

    pub fn set_options(
        &self,
        board: &str,
        overlap: Option<bool>,
        cap: Option<u32>,
        now_ms: u64,
    ) -> Result<UpNextList, UpNextError> {
        self.store
            .up_next_set_options(board, overlap, cap, now_ms)
            .map_err(Into::into)
    }

    pub fn resume(
        &self,
        board: &str,
        id: Option<&str>,
        now_ms: u64,
    ) -> Result<UpNextList, UpNextError> {
        let seq = id.map(parse_entry_id).transpose()?;
        self.store
            .up_next_resume(board, seq, now_ms)
            .map_err(Into::into)
    }

    pub fn skip(
        &self,
        board: &str,
        id: Option<&str>,
        now_ms: u64,
    ) -> Result<UpNextList, UpNextError> {
        let seq = id.map(parse_entry_id).transpose()?;
        self.store
            .up_next_skip(board, seq, now_ms)
            .map_err(Into::into)
    }

    pub fn mark_running(
        &self,
        board: &str,
        id: &str,
        run_id: Option<&str>,
        group_id: Option<&str>,
        now_ms: u64,
    ) -> Result<(), UpNextError> {
        let seq = parse_entry_id(id)?;
        self.store
            .up_next_mark_running(board, seq, run_id, group_id, now_ms)
            .map_err(|e| UpNextError::Store(e.to_string()))
    }

    pub fn mark_landed(
        &self,
        board: &str,
        seq: i64,
        merge_commit: Option<&str>,
        now_ms: u64,
    ) -> Result<(), UpNextError> {
        self.store
            .up_next_mark_landed(board, seq, merge_commit, now_ms)
            .map_err(|e| UpNextError::Store(e.to_string()))
    }

    pub fn pause(
        &self,
        board: &str,
        seq: i64,
        reason: &str,
        run_id: Option<&str>,
        now_ms: u64,
    ) -> Result<(), UpNextError> {
        self.store
            .up_next_pause(board, seq, reason, run_id, now_ms)
            .map_err(|e| UpNextError::Store(e.to_string()))
    }

    pub fn paused_queue_items(&self, board: Option<&str>) -> Result<Vec<QueueItem>, UpNextError> {
        let lists = self
            .store
            .up_next_paused_lists(board)
            .map_err(|e| UpNextError::Store(e.to_string()))?;
        Ok(lists
            .iter()
            .filter_map(queue_item_for_paused)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "collide-up-next-unit-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn open_service(dir: &std::path::Path) -> UpNext {
        let store = Store::open(dir).unwrap();
        UpNext::new(Arc::new(store))
    }

    fn add_task(svc: &UpNext, board: &str, task: &str, blocked_by: &[&str], ts: u64) -> UpNextEntry {
        svc.add(AddRequest {
            board: board.into(),
            tasks: vec![task.into()],
            kind: None,
            label: None,
            blocked_by: blocked_by.iter().map(|s| s.to_string()).collect(),
            mode: None,
            workflow: None,
            added_by: UpNextAddedBy::Person,
            now_ms: ts,
        })
        .unwrap()
    }

    #[test]
    fn sequential_starts_next_only_after_previous_lands_and_is_isolated_per_board() {
        let dir = TempDir::new();
        let svc = open_service(&dir.0);
        let a1 = add_task(&svc, "b1", "t1", &[], 1);
        let a2 = add_task(&svc, "b1", "t2", &[], 2);
        let b1 = add_task(&svc, "b2", "other", &[], 3);

        let list_b1 = svc.list("b1").unwrap();
        assert_eq!(list_b1.entries.len(), 2);
        assert_eq!(list_b1.entries[0].added_by, UpNextAddedBy::Person);
        assert_eq!(next_to_start(&list_b1), vec![a1.id.clone()]);

        let list_b2 = svc.list("b2").unwrap();
        assert_eq!(list_b2.entries.len(), 1);
        assert_eq!(next_to_start(&list_b2), vec![b1.id.clone()]);

        // Running a1 blocks a2 in sequential mode.
        svc.mark_running("b1", &a1.id, Some("run-1"), None, 10).unwrap();
        assert!(next_to_start(&svc.list("b1").unwrap()).is_empty());

        // Still active (e.g. ended waiting for review) does not advance.
        let rec = reconcile_running(&svc.list("b1").unwrap(), |_| RunProbe::Active);
        assert!(rec.landed.is_empty() && rec.paused.is_none());

        // Once a1 lands, a2 becomes ready.
        let rec = reconcile_running(&svc.list("b1").unwrap(), |_| RunProbe::Merged {
            commit: Some("abc123".into()),
        });
        assert_eq!(rec.landed.len(), 1);
        svc.mark_landed("b1", rec.landed[0].0, rec.landed[0].1.as_deref(), 20)
            .unwrap();
        assert_eq!(next_to_start(&svc.list("b1").unwrap()), vec![a2.id]);
    }

    #[test]
    fn overlap_runs_independent_entries_up_to_cap_and_respects_deps_and_conflicts() {
        let dir = TempDir::new();
        let svc = open_service(&dir.0);
        svc.set_options("b1", Some(true), Some(2), 1).unwrap();
        let e1 = add_task(&svc, "b1", "t1", &[], 1);
        let e2 = add_task(&svc, "b1", "t1", &[], 2); // same task as e1 -> must wait
        let e3 = add_task(&svc, "b1", "t2", &["t1"], 3); // blocked by t1 -> must wait
        let e4 = add_task(&svc, "b1", "t3", &[], 4); // independent -> can overlap
        let e5 = add_task(&svc, "b1", "t4", &[], 5); // independent -> capped at 2

        let ready = next_to_start(&svc.list("b1").unwrap());
        assert_eq!(ready, vec![e1.id.clone(), e4.id.clone()]);

        svc.mark_running("b1", &e1.id, Some("r1"), None, 10).unwrap();
        svc.mark_running("b1", &e4.id, Some("r4"), None, 10).unwrap();
        assert!(next_to_start(&svc.list("b1").unwrap()).is_empty());

        // Landing e4 frees one slot for e5 while e2 and e3 still wait on e1/t1.
        svc.mark_landed("b1", parse_entry_id(&e4.id).unwrap(), Some("c4"), 20)
            .unwrap();
        assert_eq!(next_to_start(&svc.list("b1").unwrap()), vec![e5.id]);

        // Landing e1 unblocks e2 (same task) first; e3 still waits for e2 (since e2 touches t1).
        svc.mark_landed("b1", parse_entry_id(&e1.id).unwrap(), Some("c1"), 30)
            .unwrap();
        let ready = next_to_start(&svc.list("b1").unwrap());
        assert!(ready.contains(&e2.id));
        assert!(!ready.contains(&e3.id));
    }

    #[test]
    fn failed_stopped_or_refused_pauses_with_queue_item_until_resume_skip_or_remove() {
        let dir = TempDir::new();
        let svc = open_service(&dir.0);
        let e1 = add_task(&svc, "b1", "t1", &[], 1);
        let e2 = add_task(&svc, "b1", "t2", &[], 2);
        svc.mark_running("b1", &e1.id, Some("r1"), None, 10).unwrap();

        let rec = reconcile_running(&svc.list("b1").unwrap(), |_| RunProbe::Failed {
            reason: "run failed".into(),
        });
        let (seq, reason, run_id) = rec.paused.unwrap();
        svc.pause("b1", seq, &reason, run_id.as_deref(), 20).unwrap();

        let paused = svc.list("b1").unwrap();
        assert!(paused.paused);
        assert!(next_to_start(&paused).is_empty());
        let q = svc.paused_queue_items(Some("b1")).unwrap();
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].kind, QueueKind::UpNextPaused);
        assert_eq!(q[0].id, "up-next:b1");
        assert_eq!(q[0].run.as_deref(), Some("r1"));
        assert_eq!(
            q[0].answers,
            vec![AnswerKind::Resume, AnswerKind::Proceed, AnswerKind::Discard]
        );

        // Resume clears the pause and resets e1 to pending.
        let resumed = svc.resume("b1", None, 30).unwrap();
        assert!(!resumed.paused);
        assert_eq!(resumed.entries[0].status, UpNextStatus::Pending);
        assert!(svc.paused_queue_items(Some("b1")).unwrap().is_empty());

        // Pause again (stopped), then skip -> moves on to e2.
        svc.mark_running("b1", &e1.id, Some("r2"), None, 40).unwrap();
        svc.pause("b1", parse_entry_id(&e1.id).unwrap(), "run stopped", Some("r2"), 50)
            .unwrap();
        let skipped = svc.skip("b1", None, 60).unwrap();
        assert!(!skipped.paused);
        assert_eq!(skipped.entries[0].status, UpNextStatus::Skipped);
        assert_eq!(next_to_start(&skipped), vec![e2.id.clone()]);

        // Pause e2 (refused), then remove -> clears pause and leaves only e1.
        svc.pause("b1", parse_entry_id(&e2.id).unwrap(), "refused: dirty", None, 70)
            .unwrap();
        let after_remove = svc.remove("b1", &e2.id, 80).unwrap();
        assert!(!after_remove.paused);
        assert_eq!(after_remove.entries.len(), 1);
        assert!(svc.paused_queue_items(Some("b1")).unwrap().is_empty());
    }

    #[test]
    fn move_and_remove_refuse_started_entries_and_reorder_pending() {
        let dir = TempDir::new();
        let svc = open_service(&dir.0);
        let e1 = add_task(&svc, "b1", "t1", &[], 1);
        let e2 = add_task(&svc, "b1", "t2", &[], 2);
        let e3 = add_task(&svc, "b1", "t3", &[], 3);

        let moved = svc.move_entry("b1", &e3.id, 0, 10).unwrap();
        assert_eq!(
            moved.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            vec![e3.id.as_str(), e1.id.as_str(), e2.id.as_str()]
        );

        svc.mark_running("b1", &e3.id, Some("r3"), None, 20).unwrap();
        assert!(matches!(
            svc.move_entry("b1", &e3.id, 2, 30),
            Err(UpNextError::Conflict(_))
        ));
        assert!(matches!(
            svc.remove("b1", &e3.id, 30),
            Err(UpNextError::Conflict(_))
        ));
    }

    #[test]
    fn survives_store_restart_in_every_state() {
        let dir = TempDir::new();
        let (ids, q_id) = {
            let svc = open_service(&dir.0);
            svc.set_options("b1", Some(true), Some(3), 1).unwrap();
            let pending = add_task(&svc, "b1", "t-pending", &[], 1);
            let running = add_task(&svc, "b1", "t-running", &[], 2);
            let landed = add_task(&svc, "b1", "t-landed", &[], 3);
            let skipped = add_task(&svc, "b1", "t-skipped", &[], 4);
            let paused = add_task(&svc, "b1", "t-paused", &[], 5);

            svc.mark_running("b1", &running.id, Some("run-live"), None, 10)
                .unwrap();
            svc.mark_landed("b1", parse_entry_id(&landed.id).unwrap(), Some("deadbeef"), 11)
                .unwrap();
            svc.pause("b1", parse_entry_id(&skipped.id).unwrap(), "tmp", None, 12)
                .unwrap();
            svc.skip("b1", Some(&skipped.id), 13).unwrap();
            svc.pause(
                "b1",
                parse_entry_id(&paused.id).unwrap(),
                "run failed",
                Some("run-bad"),
                14,
            )
            .unwrap();
            let q = svc.paused_queue_items(Some("b1")).unwrap();
            (
                (pending.id, running.id, landed.id, skipped.id, paused.id),
                q[0].id.clone(),
            )
        };

        // Reopen store from disk (simulates daemon restart).
        let svc = open_service(&dir.0);
        let list = svc.list("b1").unwrap();
        assert!(list.overlap);
        assert_eq!(list.cap, 3);
        assert!(list.paused);
        assert_eq!(list.paused_reason.as_deref(), Some("run failed"));
        assert_eq!(list.paused_entry.as_deref(), Some(ids.4.as_str()));
        assert_eq!(list.paused_run.as_deref(), Some("run-bad"));

        let by_id = |id: &str| list.entries.iter().find(|e| e.id == id).unwrap();
        assert_eq!(by_id(&ids.0).status, UpNextStatus::Pending);
        assert_eq!(by_id(&ids.1).status, UpNextStatus::Running);
        assert_eq!(by_id(&ids.1).run_id.as_deref(), Some("run-live"));
        assert_eq!(by_id(&ids.2).status, UpNextStatus::Landed);
        assert_eq!(by_id(&ids.2).merge_commit.as_deref(), Some("deadbeef"));
        assert_eq!(by_id(&ids.3).status, UpNextStatus::Skipped);
        assert_eq!(by_id(&ids.4).status, UpNextStatus::Paused);
        assert_eq!(by_id(&ids.4).pause_reason.as_deref(), Some("run failed"));

        let q = svc.paused_queue_items(None).unwrap();
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].id, q_id);
        assert_eq!(q[0].kind, QueueKind::UpNextPaused);
    }

    #[test]
    fn sequential_waits_for_running_entry_even_after_move_or_overlap_toggle() {
        let dir = TempDir::new();
        let svc = open_service(&dir.0);

        // Moving a pending entry ahead of a running entry in sequential mode must not launch it concurrently.
        let e1 = add_task(&svc, "b1", "t1", &[], 1);
        let e2 = add_task(&svc, "b1", "t2", &[], 2);
        svc.mark_running("b1", &e1.id, Some("r1"), None, 10).unwrap();
        svc.move_entry("b1", &e2.id, 0, 11).unwrap();
        let moved = svc.list("b1").unwrap();
        assert_eq!(moved.entries[0].id, e2.id);
        assert_eq!(moved.entries[1].id, e1.id);
        assert!(next_to_start(&moved).is_empty());

        // Once e1 lands, e2 may start.
        svc.mark_landed("b1", parse_entry_id(&e1.id).unwrap(), Some("c1"), 12)
            .unwrap();
        assert_eq!(next_to_start(&svc.list("b1").unwrap()), vec![e2.id.clone()]);

        // Toggling overlap from true to false while a later entry is running must also wait.
        svc.set_options("b2", Some(true), Some(2), 1).unwrap();
        let o1 = add_task(&svc, "b2", "a", &[], 1);
        let o2 = add_task(&svc, "b2", "b", &[], 2);
        svc.mark_running("b2", &o2.id, Some("r2"), None, 10).unwrap();
        svc.set_options("b2", Some(false), None, 11).unwrap();
        let toggled = svc.list("b2").unwrap();
        assert!(!toggled.overlap);
        assert_eq!(toggled.entries[0].id, o1.id);
        assert_eq!(toggled.entries[1].status, UpNextStatus::Running);
        assert!(next_to_start(&toggled).is_empty());

        // Once o2 lands, o1 may start.
        svc.mark_landed("b2", parse_entry_id(&o2.id).unwrap(), Some("c2"), 12)
            .unwrap();
        assert_eq!(next_to_start(&svc.list("b2").unwrap()), vec![o1.id]);
    }
}
