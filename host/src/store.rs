//! The store (0.2, Durability; Stage 3a): SQLite for state and the event log, in one directory under the daemon's.
//!
//! What 0.2 requires of the store, and where it is met:
//!
//! - **A store that cannot be read is moved aside and reported, never overwritten** ([`quarantine`],
//!   [`StoreError::Quarantined`]). The same rule holds for `exit.json` in the shim. The move is a hard link to a new
//!   name followed by removing the old one, so it fails rather than replace a file that is already there.
//! - **State is saved without holding a lock that other work waits on.** A [`Store`] holds a path and nothing else:
//!   each call opens its own connection, runs one short transaction and closes it, so no `Mutex` is held and no
//!   connection is shared between threads. The database is in WAL mode, where a reader never blocks the writer and a
//!   writer never blocks a reader, and two writers wait on SQLite's own lock for the length of one `INSERT`.
//! - **Logging never panics**, and a full disk is tested with a writer that fails with `ENOSPC` on demand: the log is
//!   written as JSON lines through [`std::io::Write`] ([`Store::write_events_since`]), and a failed write is a
//!   [`StoreError::Io`], not a panic. SQLite's own full disk (`SQLITE_FULL`) is the same error, with the kind
//!   [`io::ErrorKind::StorageFull`].
//! - **Migrations are numbered and run in order** ([`Migration`]), each in one transaction that also sets the
//!   store's `user_version`, and a store newer than the build is refused rather than downgraded.
//!
//! The events written are `core`'s ([`collide_core::events::Event`]): one row of the `events` table each, holding the
//! event's JSON line as written. The first event is number 1, so `events_since(0)` is the whole log, and each number
//! is the one after the last: a gap or a repeat is refused.
//!
//! | tag | function | what it does |
//! |---|---|---|
//! | `store: open and migrate` | [`Store::open`] | opens the database, runs the migrations that are due |
//! | `store: event log` | [`Store::append_event`], [`Store::events_since`] | the event log's append and read |
//! | `store: quarantine` | [`quarantine`] | moves an unreadable store or record aside, with a report |

use crate::egress_log::RecordedEgress;
use crate::run_store::note_transition;
use collide_core::agent::Usage;
use collide_core::events::{Event, EventBody, GuardLayer, GuardScope, GuardVerdict};
use collide_core::owner::{
    AskedHost, AskedHostAnswer, RecordedDecision, RunQuestion, RunQuestionKind, RunWarning,
};
use rusqlite::{Connection, ErrorCode, OpenFlags, TransactionBehavior, params};
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What went wrong when advancing or completing a session queue entry (ts-0463-jg).
#[derive(Debug)]
pub enum SessionQueueStoreError {
    AlreadyInProgress(String),
    NotFound(String),
    NoneInProgress,
    Store(StoreError),
}

/// What went wrong when updating a board's Up next list (ts-0469-gy).
#[derive(Debug)]
pub enum UpNextStoreError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    Store(StoreError),
}

/// Parameters for inserting a new entry into `up_next_entries` (ts-0469-gy).
#[derive(Debug, Clone)]
pub struct UpNextNewEntry {
    pub board: String,
    pub kind: collide_core::owner::UpNextKind,
    pub label: Option<String>,
    pub tasks: Vec<String>,
    pub blocked_by: Vec<String>,
    pub mode: Option<collide_core::owner::UpNextGroupMode>,
    pub workflow: Option<String>,
    pub added_by: collide_core::owner::UpNextAddedBy,
    pub now_ms: u64,
}

fn up_next_added_by_str(v: collide_core::owner::UpNextAddedBy) -> &'static str {
    use collide_core::owner::UpNextAddedBy;
    match v {
        UpNextAddedBy::Person => "person",
        UpNextAddedBy::Autopilot => "autopilot",
        UpNextAddedBy::Agent => "agent",
    }
}

fn parse_up_next_added_by(s: &str) -> collide_core::owner::UpNextAddedBy {
    use collide_core::owner::UpNextAddedBy;
    match s {
        "autopilot" => UpNextAddedBy::Autopilot,
        "agent" => UpNextAddedBy::Agent,
        _ => UpNextAddedBy::Person,
    }
}

fn up_next_kind_str(v: collide_core::owner::UpNextKind) -> &'static str {
    match v {
        collide_core::owner::UpNextKind::Task => "task",
        collide_core::owner::UpNextKind::Group => "group",
    }
}

fn parse_up_next_kind(s: &str) -> collide_core::owner::UpNextKind {
    if s == "group" {
        collide_core::owner::UpNextKind::Group
    } else {
        collide_core::owner::UpNextKind::Task
    }
}

fn up_next_mode_str(v: collide_core::owner::UpNextGroupMode) -> &'static str {
    use collide_core::owner::UpNextGroupMode;
    match v {
        UpNextGroupMode::PerTask => "per_task",
        UpNextGroupMode::Whole => "whole",
        UpNextGroupMode::Tested => "tested",
    }
}

fn parse_up_next_mode(s: &str) -> Option<collide_core::owner::UpNextGroupMode> {
    use collide_core::owner::UpNextGroupMode;
    match s {
        "per_task" => Some(UpNextGroupMode::PerTask),
        "whole" => Some(UpNextGroupMode::Whole),
        "tested" => Some(UpNextGroupMode::Tested),
        _ => None,
    }
}

fn parse_up_next_status(s: &str) -> collide_core::owner::UpNextStatus {
    use collide_core::owner::UpNextStatus;
    match s {
        "running" => UpNextStatus::Running,
        "landed" => UpNextStatus::Landed,
        "paused" => UpNextStatus::Paused,
        "skipped" => UpNextStatus::Skipped,
        _ => UpNextStatus::Pending,
    }
}

fn read_up_next_entry_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<collide_core::owner::UpNextEntry> {
    let seq: i64 = row.get(0)?;
    let board: String = row.get(1)?;
    let position: i64 = row.get(2)?;
    let kind_raw: String = row.get(3)?;
    let label: Option<String> = row.get(4)?;
    let tasks_json: String = row.get(5)?;
    let blocked_by_json: String = row.get(6)?;
    let mode_raw: Option<String> = row.get(7)?;
    let workflow: Option<String> = row.get(8)?;
    let added_by_raw: String = row.get(9)?;
    let status_raw: String = row.get(10)?;
    let run_id: Option<String> = row.get(11)?;
    let group_id: Option<String> = row.get(12)?;
    let merge_commit: Option<String> = row.get(13)?;
    let pause_reason: Option<String> = row.get(14)?;
    let created_ms: i64 = row.get(15)?;
    let updated_ms: i64 = row.get(16)?;
    let tasks: Vec<String> = serde_json::from_str(&tasks_json).unwrap_or_default();
    let blocked_by: Vec<String> = serde_json::from_str(&blocked_by_json).unwrap_or_default();
    Ok(collide_core::owner::UpNextEntry {
        id: format!("un-{seq}"),
        board,
        position: u32::try_from(position).unwrap_or(u32::MAX),
        kind: parse_up_next_kind(&kind_raw),
        label,
        tasks,
        blocked_by,
        mode: mode_raw.as_deref().and_then(parse_up_next_mode),
        workflow,
        added_by: parse_up_next_added_by(&added_by_raw),
        status: parse_up_next_status(&status_raw),
        run_id,
        group_id,
        merge_commit,
        pause_reason,
        created_ms: u64::try_from(created_ms).unwrap_or(0),
        updated_ms: u64::try_from(updated_ms).unwrap_or(0),
    })
}

fn parse_up_next_seq_raw(id: &str) -> Result<i64, UpNextStoreError> {
    let raw = id.trim();
    let digits = raw.strip_prefix("un-").unwrap_or(raw);
    digits
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| UpNextStoreError::Invalid(format!("`{raw}` is not a valid Up next entry id")))
}

fn ensure_up_next_list_row(conn: &Connection, board: &str, now: i64) -> Result<(), StoreError> {
    conn.execute(
        "INSERT OR IGNORE INTO up_next_lists (board, overlap, cap, updated_ms)
         VALUES (?1, 0, 2, ?2)",
        params![board, now],
    )
    .map_err(|e| sql_error("ensuring up_next_lists row", e))?;
    Ok(())
}

fn read_up_next_entries(
    conn: &Connection,
    board: &str,
) -> Result<Vec<collide_core::owner::UpNextEntry>, StoreError> {
    let mut stmt = conn
        .prepare(
            "SELECT seq, board, position, kind, label, tasks_json, blocked_by_json, mode,
                    workflow, added_by, status, run_id, group_id, merge_commit, pause_reason,
                    created_ms, updated_ms
             FROM up_next_entries
             WHERE board = ?1
             ORDER BY position ASC, seq ASC",
        )
        .map_err(|e| sql_error("preparing up_next entries query", e))?;
    let rows = stmt
        .query_map(params![board], read_up_next_entry_row)
        .map_err(|e| sql_error("querying up_next entries", e))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| sql_error("reading up_next entry row", e))?);
    }
    Ok(out)
}

fn read_up_next_list(
    conn: &Connection,
    board: &str,
) -> Result<collide_core::owner::UpNextList, StoreError> {
    let meta: Option<(i64, i64, Option<String>, Option<String>, Option<String>, Option<i64>)> =
        match conn.query_row(
            "SELECT overlap, cap, paused_reason, paused_entry_id, paused_run, paused_since_ms
             FROM up_next_lists WHERE board = ?1",
            params![board],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        ) {
            Ok(row) => Some(row),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(e) => return Err(sql_error("reading up_next_lists row", e)),
        };
    let entries = read_up_next_entries(conn, board)?;
    let (overlap, cap, paused_reason, paused_entry, paused_run, paused_since_ms) =
        meta.unwrap_or((0, 2, None, None, None, None));
    let paused = paused_reason.is_some();
    Ok(collide_core::owner::UpNextList {
        board: board.to_string(),
        overlap: overlap != 0,
        cap: u32::try_from(cap).unwrap_or(2).max(1),
        paused,
        paused_reason,
        paused_entry,
        paused_run,
        paused_since_ms: paused_since_ms.and_then(|v| u64::try_from(v).ok()),
        entries,
    })
}

fn reindex_up_next_entries(
    conn: &Connection,
    entries: &[collide_core::owner::UpNextEntry],
    now: i64,
) -> Result<(), StoreError> {
    for (idx, entry) in entries.iter().enumerate() {
        let seq = parse_up_next_seq_raw(&entry.id).map_err(|e| match e {
            UpNextStoreError::Store(s) => s,
            UpNextStoreError::Invalid(m)
            | UpNextStoreError::NotFound(m)
            | UpNextStoreError::Conflict(m) => StoreError::Io {
                context: "reindexing up_next entries".to_string(),
                source: io::Error::new(io::ErrorKind::InvalidData, m),
            },
        })?;
        conn.execute(
            "UPDATE up_next_entries SET position = ?1, updated_ms = ?2 WHERE seq = ?3",
            params![i64::try_from(idx).unwrap_or(i64::MAX), now, seq],
        )
        .map_err(|e| sql_error("reindexing up_next entry", e))?;
    }
    Ok(())
}

fn resolve_paused_entry_id(
    list: &collide_core::owner::UpNextList,
    target_seq: Option<i64>,
) -> Result<Option<String>, UpNextStoreError> {
    match target_seq {
        Some(seq) => {
            let id = format!("un-{seq}");
            let Some(entry) = list.entries.iter().find(|e| e.id == id) else {
                return Err(UpNextStoreError::NotFound(id));
            };
            if entry.status != collide_core::owner::UpNextStatus::Paused {
                return Err(UpNextStoreError::Conflict(format!(
                    "entry {id} is not paused"
                )));
            }
            Ok(Some(id))
        }
        None => {
            if let Some(id) = &list.paused_entry {
                Ok(Some(id.clone()))
            } else if let Some(entry) = list
                .entries
                .iter()
                .find(|e| e.status == collide_core::owner::UpNextStatus::Paused)
            {
                Ok(Some(entry.id.clone()))
            } else if list.paused {
                Ok(None)
            } else {
                Err(UpNextStoreError::Conflict(format!(
                    "Up next for board {} is not paused",
                    list.board
                )))
            }
        }
    }
}

fn read_session_queue_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<collide_core::owner::SessionQueueEntry> {
    let seq: i64 = row.get(0)?;
    let session: String = row.get(1)?;
    let position: i64 = row.get(2)?;
    let task: Option<String> = row.get(3)?;
    let text: String = row.get(4)?;
    let status_raw: String = row.get(5)?;
    let created_ms: i64 = row.get(6)?;
    let updated_ms: i64 = row.get(7)?;
    let status = match status_raw.as_str() {
        "in_progress" => collide_core::owner::SessionQueueStatus::InProgress,
        "done" => collide_core::owner::SessionQueueStatus::Done,
        _ => collide_core::owner::SessionQueueStatus::Queued,
    };
    Ok(collide_core::owner::SessionQueueEntry {
        id: format!("sq-{seq}"),
        session,
        position: u32::try_from(position).unwrap_or(u32::MAX),
        task,
        text,
        status,
        created_ms: u64::try_from(created_ms).unwrap_or(0),
        updated_ms: u64::try_from(updated_ms).unwrap_or(0),
    })
}

/// The database file in the store's folder. Its WAL files are this name with `-wal` and `-shm` added.
pub const DB_FILE: &str = "store.db";

/// How long a connection waits for another writer's transaction, which is one `INSERT` or one migration.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// The WAL file that sits beside the database while it is open: the writes the database file does not hold yet.
const WAL: &str = "-wal";

/// The files that sit beside the database while it is open: the WAL, and the shared-memory index of it.
const SIDE_FILES: [&str; 2] = [WAL, "-shm"];

/// Added to the WAL file's name for the second name [`keep_side_files`] gives it.
const KEEP: &str = ".keep";

/// How many names [`quarantine`] tries before it gives up. A name is taken only by an earlier quarantine of the same
/// file in the same millisecond, so reaching this is a bug or a broken folder.
const QUARANTINE_NAMES: u32 = 1000;

/// One schema change. `version` counts from 1 with no gap, and `sql` is the statements that take the store from the
/// version before to this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

/// The migrations, in order. `events` holds the event log: `seq` is the event's number, `wall_ms` is the time it was
/// written with, and `line` is its JSON. `run_warnings` holds what a run did that the person should look at
/// (ts-0104-gx): one JSON row for each warning, in the order they were written. `queue_items.payload` holds what a
/// queued write needs to be applied later (ts-0114-hr), so the item and its write are one row.
pub const MIGRATIONS: [Migration; 28] = [
    Migration {
        version: 1,
        name: "events",
        sql: "CREATE TABLE events (
              seq     INTEGER PRIMARY KEY,
              wall_ms INTEGER NOT NULL,
              line    TEXT NOT NULL
          )",
    },
    Migration {
        version: 2,
        name: "phase_records",
        sql: "CREATE TABLE phase_records (
              run     TEXT NOT NULL,
              phase   TEXT NOT NULL,
              usage   TEXT,
              failure TEXT,
              report  TEXT,
              PRIMARY KEY (run, phase)
          )",
    },
    Migration {
        version: 3,
        name: "run_contexts_and_queue_items",
        sql: "CREATE TABLE run_contexts (
              run  TEXT PRIMARY KEY,
              json TEXT NOT NULL
          );
          CREATE TABLE queue_items (
              id   TEXT PRIMARY KEY,
              run  TEXT,
              json TEXT NOT NULL
          )",
    },
    Migration {
        version: 4,
        name: "metrics",
        sql: METRICS_SQL,
    },
    Migration {
        version: 5,
        name: "boards_and_scratch_tasks",
        sql: BOARDS_SQL,
    },
    Migration {
        version: 6,
        name: "runs",
        sql: RUNS_SQL,
    },
    Migration {
        version: 7,
        name: "phase_record_failure_evidence",
        sql: "ALTER TABLE phase_records ADD COLUMN failure_evidence TEXT",
    },
    Migration {
        version: 8,
        name: "run_warnings",
        sql: "CREATE TABLE run_warnings (
              id   INTEGER PRIMARY KEY AUTOINCREMENT,
              run  TEXT NOT NULL,
              json TEXT NOT NULL
          );
          CREATE INDEX run_warnings_by_run ON run_warnings (run)",
    },
    Migration {
        version: 9,
        name: "queue_item_payload",
        sql: "ALTER TABLE queue_items ADD COLUMN payload TEXT",
    },
    Migration {
        version: 10,
        name: "corpus_cache",
        sql: CORPUS_SQL,
    },
    Migration {
        version: 11,
        name: "run_task_file",
        sql: "ALTER TABLE runs ADD COLUMN task_file TEXT",
    },
    Migration {
        version: 12,
        name: "phase_heads",
        sql: "CREATE TABLE phase_heads (
              run        TEXT NOT NULL,
              phase      TEXT NOT NULL,
              start_head TEXT NOT NULL,
              end_head   TEXT,
              PRIMARY KEY (run, phase)
          )",
    },
    Migration {
        version: 13,
        name: "board_names_and_root_commits",
        sql: BOARD_IDENTITY_SQL,
    },
    Migration {
        version: 14,
        name: "board_last_opened",
        sql: BOARD_LAST_OPENED_SQL,
    },
    Migration {
        version: 15,
        name: "board_removed",
        sql: BOARD_REMOVED_SQL,
    },
    Migration {
        version: 16,
        name: "tool_call_times",
        sql: TOOL_CALL_TIMES_SQL,
    },
    Migration {
        version: 17,
        name: "usage_model",
        sql: USAGE_MODEL_SQL,
    },
    Migration {
        version: 18,
        name: "session_seen",
        sql: SESSION_SEEN_SQL,
    },
    Migration {
        version: 19,
        name: "egress_decisions",
        sql: EGRESS_DECISIONS_SQL,
    },
    Migration {
        version: 20,
        name: "agent_limits",
        sql: "CREATE TABLE agent_limits (
              agent     TEXT NOT NULL,
              window    TEXT NOT NULL,
              used      REAL NOT NULL,
              resets_ms INTEGER NOT NULL,
              wall_ms   INTEGER NOT NULL,
              PRIMARY KEY (agent, window)
          )",
    },
    Migration {
        version: 21,
        name: "usage_first_answer",
        sql: "ALTER TABLE usage_rows ADD COLUMN first_answer_ms INTEGER",
    },
    Migration {
        version: 22,
        name: "run_questions",
        sql: RUN_QUESTIONS_SQL,
    },
    Migration {
        version: 23,
        name: "run_questions_history_and_board",
        sql: RUN_QUESTIONS_V2_SQL,
    },
    Migration {
        version: 24,
        name: "tool_calls_oversized",
        sql: TOOL_CALLS_OVERSIZED_SQL,
    },
    Migration {
        version: 25,
        name: "imported_sessions",
        sql: IMPORTED_SESSIONS_SQL,
    },
    Migration {
        version: 26,
        name: "run_questions_kept",
        sql: "ALTER TABLE run_questions ADD COLUMN kept_ms INTEGER",
    },
    Migration {
        version: 27,
        name: "session_queue_entries",
        sql: SESSION_QUEUE_SQL,
    },
    Migration {
        version: 28,
        name: "up_next_lists",
        sql: UP_NEXT_SQL,
    },
];

/// Daemon-held per-board Up next lists (0.11, Up next; revision 21; ts-0469-gy).
/// One list row per board plus ordered entries; both survive daemon restarts.
const UP_NEXT_SQL: &str = "
    CREATE TABLE up_next_lists (
        board           TEXT PRIMARY KEY,
        overlap         INTEGER NOT NULL DEFAULT 0,
        cap             INTEGER NOT NULL DEFAULT 2,
        paused_reason   TEXT,
        paused_entry_id TEXT,
        paused_run      TEXT,
        paused_since_ms INTEGER,
        updated_ms      INTEGER NOT NULL
    );
    CREATE TABLE up_next_entries (
        seq             INTEGER PRIMARY KEY AUTOINCREMENT,
        board           TEXT NOT NULL,
        position        INTEGER NOT NULL,
        kind            TEXT NOT NULL,
        label           TEXT,
        tasks_json      TEXT NOT NULL,
        blocked_by_json TEXT NOT NULL,
        mode            TEXT,
        workflow        TEXT,
        added_by        TEXT NOT NULL,
        status          TEXT NOT NULL,
        run_id          TEXT,
        group_id        TEXT,
        merge_commit    TEXT,
        pause_reason    TEXT,
        created_ms      INTEGER NOT NULL,
        updated_ms      INTEGER NOT NULL
    );
    CREATE INDEX up_next_entries_by_board ON up_next_entries (board, position, seq);
";

/// Daemon-held work queues for interactive sessions (0.11, Session queues; revision 35; ts-0463-jg).
/// Entries belong to a single session and survive daemon restarts.
const SESSION_QUEUE_SQL: &str = "
    CREATE TABLE session_queue_entries (
        seq        INTEGER PRIMARY KEY AUTOINCREMENT,
        session    TEXT NOT NULL,
        position   INTEGER NOT NULL,
        task       TEXT,
        text       TEXT NOT NULL,
        status     TEXT NOT NULL,
        created_ms INTEGER NOT NULL,
        updated_ms INTEGER NOT NULL
    );
    CREATE INDEX session_queue_by_session ON session_queue_entries (session, position, seq);
";

/// Imported past Claude sessions used as a baseline (0.13, ts-0447-mw). Their figures live in the existing metrics
/// tables under `run`; no row is written to `runs`, so Collide run lists and `run.usage` totals stay separate.
const IMPORTED_SESSIONS_SQL: &str = "
    CREATE TABLE imported_sessions (
        run             TEXT PRIMARY KEY,
        board           TEXT NOT NULL,
        session_id      TEXT NOT NULL,
        folder          TEXT NOT NULL,
        file_name       TEXT NOT NULL,
        rate_card_date  TEXT NOT NULL,
        imported_ms     INTEGER NOT NULL,
        skipped_lines   INTEGER NOT NULL DEFAULT 0,
        unknown_records INTEGER NOT NULL DEFAULT 0,
        UNIQUE (board, session_id)
    );
    CREATE INDEX imported_sessions_by_board ON imported_sessions (board);
";

/// Questions runs asked a person (0.8, Question; ts-0391-ep). Permission prompts are never stored here.
const RUN_QUESTIONS_SQL: &str = "
    CREATE TABLE run_questions (
        id          TEXT PRIMARY KEY,
        kind        TEXT NOT NULL,
        task        TEXT NOT NULL,
        run         TEXT NOT NULL,
        phase       TEXT,
        round       INTEGER,
        asked_ms    INTEGER NOT NULL,
        text        TEXT NOT NULL,
        tokens      TEXT NOT NULL,
        answer      TEXT,
        answered_by TEXT,
        answered_ms INTEGER
    );
    CREATE INDEX run_questions_by_task ON run_questions (task, asked_ms);
";

/// Rebuilds `run_questions` with a surrogate `seq` primary key so re-asking the same `QueueItem.id` preserves prior
/// history, and adds `board` (backfilled from `runs.board`) so questions never leak across boards (ts-0391-ep).
const RUN_QUESTIONS_V2_SQL: &str = "
    CREATE TABLE run_questions_new (
        seq         INTEGER PRIMARY KEY AUTOINCREMENT,
        id          TEXT NOT NULL,
        board       TEXT,
        kind        TEXT NOT NULL,
        task        TEXT NOT NULL,
        run         TEXT NOT NULL,
        phase       TEXT,
        round       INTEGER,
        asked_ms    INTEGER NOT NULL,
        text        TEXT NOT NULL,
        tokens      TEXT NOT NULL,
        answer      TEXT,
        answered_by TEXT,
        answered_ms INTEGER
    );
    INSERT INTO run_questions_new
        (id, board, kind, task, run, phase, round, asked_ms, text, tokens, answer, answered_by, answered_ms)
    SELECT q.id, r.board, q.kind, q.task, q.run, q.phase, q.round, q.asked_ms, q.text, q.tokens,
           q.answer, q.answered_by, q.answered_ms
    FROM run_questions q
    LEFT JOIN runs r ON r.run = q.run
    ORDER BY q.asked_ms ASC, q.rowid ASC;
    DROP TABLE run_questions;
    ALTER TABLE run_questions_new RENAME TO run_questions;
    CREATE INDEX run_questions_by_task ON run_questions (task, asked_ms);
    CREATE INDEX run_questions_by_id ON run_questions (id, seq);
    CREATE INDEX run_questions_by_board_task ON run_questions (board, task, asked_ms);
";

/// Each connection a shim's egress proxy decided (ts-0346-bt), keyed on the line of the log it was read from, so that
/// reading a log again adds nothing.
const EGRESS_DECISIONS_SQL: &str = "
    CREATE TABLE egress_decisions (
        run     TEXT NOT NULL,
        log     TEXT NOT NULL,
        line    INTEGER NOT NULL,
        at_ms   INTEGER NOT NULL,
        host    TEXT NOT NULL,
        allowed INTEGER NOT NULL,
        reason  TEXT NOT NULL,
        PRIMARY KEY (run, log, line, at_ms)
    )
";

/// The last turn a person has seen for each session (revision 29; ts-0407-vs). Last write wins so every window agrees.
const SESSION_SEEN_SQL: &str = "
    CREATE TABLE session_seen (
        run       TEXT PRIMARY KEY,
        seen_turn INTEGER NOT NULL
    )
";

/// The model that gave a response (ts-0565-mn), as the agent names it. NULL for a row that is not a response of the
/// session's own, for an agent that names none, and for a row recorded before this.
const USAGE_MODEL_SQL: &str = "ALTER TABLE usage_rows ADD COLUMN model TEXT";

/// When each tool call started and ended (ts-0403-bm), in milliseconds of the wall clock, from the stream. `command`
/// is a command's line as 0.13's privacy rule reduces it, never the line itself. `failed` is 1 for a result the agent
/// marked as an error. All are NULL for a call recorded before this, and `ended_wall_ms` for a call with no result.
const TOOL_CALL_TIMES_SQL: &str = "
    ALTER TABLE tool_calls ADD COLUMN started_wall_ms INTEGER;
    ALTER TABLE tool_calls ADD COLUMN ended_wall_ms INTEGER;
    ALTER TABLE tool_calls ADD COLUMN command TEXT;
    ALTER TABLE tool_calls ADD COLUMN failed INTEGER;
";

/// Whether the agent cut/persisted or dropped a tool result as oversized (0.13, ts-0443-yp): Bash `persistedOutputPath`
/// or MCP's fixed `exceeds maximum allowed tokens` text. NULL for calls recorded before this migration.
const TOOL_CALLS_OVERSIZED_SQL: &str = "ALTER TABLE tool_calls ADD COLUMN oversized INTEGER";

/// When a board was removed from Collide (ts-0222-gx), in milliseconds of the wall clock. NULL for a board that is
/// listed. Removing hides a board and keeps its row, its scratch tasks and everything keyed by its name, so opening
/// its folder again clears the time and brings it back as the same board.
const BOARD_REMOVED_SQL: &str = "ALTER TABLE boards ADD COLUMN removed_ms INTEGER";

/// When a board was last opened or picked (ts-0218-sc), in milliseconds of the wall clock. NULL for a board that has
/// not been since this column was added. The daemon gives each mark a time later than every other board's, so the
/// board with the greatest time is the one a window opens on.
const BOARD_LAST_OPENED_SQL: &str = "ALTER TABLE boards ADD COLUMN last_opened_ms INTEGER";

/// A board's own name, and the root commits of its repository (ts-0191-nv). A board made before this has no name of
/// its own: it is `board-<id>`. A board made after has `board-` and random letters, and the name is what everything
/// else keys the board by. `root_commits` is NULL until a commit is seen, then one commit id per line; it is the proof
/// that a folder is the board's repository again after a move.
const BOARD_IDENTITY_SQL: &str = "
    ALTER TABLE boards ADD COLUMN name TEXT;
    ALTER TABLE boards ADD COLUMN root_commits TEXT;
    CREATE UNIQUE INDEX boards_by_name ON boards (name);
";

/// The corpus cache (ts-0116-wh; 0.10), see [`crate::corpus_store`]. Each row is what one source last listed, or was
/// told, for one checkout of one board: `checkout` is empty for a source that is not ref-scoped. `json` is the task
/// without its body. `path` is the task's file, which an invalid item at the same path replaces. The cache is read at
/// start only, to be compared with a fresh `list`; nothing else reads it. `corpus_sources` keeps what each source
/// declared at its last start, so the first list of the next start can be served before a provider is up.
const CORPUS_SQL: &str = "
    CREATE TABLE corpus_tasks (
        board    TEXT NOT NULL,
        source   TEXT NOT NULL,
        checkout TEXT NOT NULL,
        key      TEXT NOT NULL,
        path     TEXT,
        json     TEXT NOT NULL,
        PRIMARY KEY (board, source, checkout, key)
    );
    CREATE TABLE corpus_invalid (
        board    TEXT NOT NULL,
        source   TEXT NOT NULL,
        checkout TEXT NOT NULL,
        path     TEXT NOT NULL,
        reason   TEXT NOT NULL,
        PRIMARY KEY (board, source, checkout, path)
    );
    CREATE TABLE corpus_sources (
        board  TEXT NOT NULL,
        source TEXT NOT NULL,
        json   TEXT NOT NULL,
        PRIMARY KEY (board, source)
    );
";

/// The index of runs (ts-0076-cw; 0.8, Run), see [`crate::run_store`]. `state` is the run's latest `RunState` as JSON,
/// and `live` is 1 for a state that is not final. `opened_seq` is the number of the run's first event, so it orders the
/// runs and is the cursor of a page. `board` is null for a run that has none. The insert at the end gives a run the log
/// already has a row, from its `run.transition` events: its first and its last.
const RUNS_SQL: &str = "
    CREATE TABLE runs (
        run        TEXT PRIMARY KEY,
        board      TEXT,
        line       TEXT NOT NULL DEFAULT '',
        workflow   TEXT NOT NULL DEFAULT '',
        state      TEXT NOT NULL,
        live       INTEGER NOT NULL,
        opened_seq INTEGER NOT NULL,
        started_ms INTEGER NOT NULL,
        ended_ms   INTEGER
    );
    CREATE INDEX runs_by_opened ON runs (opened_seq);
    CREATE INDEX runs_by_board ON runs (board, opened_seq);
    CREATE TABLE run_tasks (
        run    TEXT NOT NULL,
        ord    INTEGER NOT NULL,
        task   TEXT NOT NULL,
        status TEXT NOT NULL,
        PRIMARY KEY (run, ord)
    );
    CREATE INDEX run_tasks_by_task ON run_tasks (task, run);
    WITH transitions AS (
        SELECT seq, wall_ms,
               json_extract(line, '$.body.run') AS run,
               json_extract(line, '$.body.to') AS to_state
        FROM events
        WHERE json_extract(line, '$.body.event') = 'run.transition'
    ),
    bounds AS (
        SELECT run, MIN(seq) AS first_seq, MAX(seq) AS last_seq FROM transitions GROUP BY run
    )
    INSERT INTO runs (run, state, live, opened_seq, started_ms, ended_ms)
    SELECT bounds.run,
           latest.to_state,
           json_extract(latest.to_state, '$.state') NOT IN ('ended', 'failed', 'stopped'),
           bounds.first_seq,
           first.wall_ms,
           CASE WHEN json_extract(latest.to_state, '$.state') IN ('ended', 'failed', 'stopped')
                THEN latest.wall_ms END
    FROM bounds
    JOIN transitions AS first ON first.seq = bounds.first_seq
    JOIN transitions AS latest ON latest.seq = bounds.last_seq;
";

/// The boards the user opened and their scratch tasks (ts-0075-hj; 0.1, 0.10). `boards.root` is the checkout's top
/// level, so opening it again finds the same row. A scratch task is numbered inside its board: `num` is the short id
/// of the key `scratch:<num>`. `status` is one of the five categories, and `version` counts the writes to the task.
const BOARDS_SQL: &str = "
    CREATE TABLE boards (
        id   INTEGER PRIMARY KEY,
        root TEXT NOT NULL UNIQUE
    );
    CREATE TABLE scratch_tasks (
        board   INTEGER NOT NULL,
        num     INTEGER NOT NULL,
        title   TEXT NOT NULL,
        prompt  TEXT NOT NULL,
        status  TEXT NOT NULL,
        version INTEGER NOT NULL,
        PRIMARY KEY (board, num)
    );
";

/// The tables of the always-recorded metrics (ts-0067-kw; 0.13). `spans` holds runs, phases, turns and waits, each
/// with the continuous clock's nanoseconds (`started_ns`, `ended_ns`: what lengths are measured on) and the wall
/// clock's milliseconds (for display). A span that has no end is open. Every figure an agent may not report is
/// nullable: a missing value is NULL, never 0. Nothing that migration made holds a message, a tool's input, a tool's result, a hook's
/// output or an `Other` event's body.
const METRICS_SQL: &str = "
    CREATE TABLE spans (
        id              INTEGER PRIMARY KEY,
        run             TEXT NOT NULL,
        phase           TEXT,
        parent          INTEGER,
        kind            TEXT NOT NULL,
        wait            TEXT,
        item            TEXT,
        started_wall_ms INTEGER NOT NULL,
        started_ns      INTEGER NOT NULL,
        ended_wall_ms   INTEGER,
        ended_ns        INTEGER,
        outcome         TEXT
    );
    CREATE INDEX spans_by_run ON spans (run, kind);
    CREATE TABLE usage_rows (
        id             INTEGER PRIMARY KEY,
        run            TEXT NOT NULL,
        phase          TEXT NOT NULL,
        turn           INTEGER,
        wall_ms        INTEGER NOT NULL,
        scope          TEXT NOT NULL,
        quality        TEXT NOT NULL,
        input          INTEGER,
        output         INTEGER,
        cache_read     INTEGER,
        cache_write    INTEGER,
        cache_write_1h INTEGER,
        cache_write_5m INTEGER,
        thought        INTEGER,
        context_used   INTEGER,
        context_size   INTEGER,
        cost_amount    REAL,
        cost_currency  TEXT,
        model_time_ms  INTEGER
    );
    CREATE INDEX usage_rows_by_phase ON usage_rows (run, phase);
    CREATE TABLE tool_calls (
        run     TEXT NOT NULL,
        phase   TEXT NOT NULL,
        call_id TEXT NOT NULL,
        tool    TEXT,
        kind    TEXT,
        bytes   INTEGER,
        refused TEXT,
        PRIMARY KEY (run, phase, call_id)
    );
    CREATE TABLE hook_calls (
        id        INTEGER PRIMARY KEY,
        run       TEXT NOT NULL,
        phase     TEXT NOT NULL,
        turn      INTEGER,
        name      TEXT NOT NULL,
        event     TEXT NOT NULL,
        outcome   TEXT NOT NULL,
        exit_code INTEGER,
        decision  TEXT
    );
    CREATE TABLE findings (
        id            INTEGER PRIMARY KEY,
        run           TEXT NOT NULL,
        phase         TEXT NOT NULL,
        turn          INTEGER,
        detector      TEXT NOT NULL,
        name          TEXT,
        event         TEXT,
        tool_call_id  TEXT,
        cause         TEXT NOT NULL,
        cost_amount   REAL,
        cost_currency TEXT,
        cost_basis    TEXT NOT NULL
    );
    CREATE TABLE compactions (
        id            INTEGER PRIMARY KEY,
        run           TEXT NOT NULL,
        phase         TEXT NOT NULL,
        turn          INTEGER,
        wall_ms       INTEGER NOT NULL,
        trigger_kind  TEXT,
        tokens_before INTEGER,
        tokens_after  INTEGER,
        duration_ms   INTEGER,
        mid_task      INTEGER NOT NULL
    );
    CREATE TABLE other_counts (
        run      TEXT NOT NULL,
        raw_type TEXT NOT NULL,
        count    INTEGER NOT NULL,
        PRIMARY KEY (run, raw_type)
    );
    CREATE TABLE phase_ends (
        id              INTEGER PRIMARY KEY,
        run             TEXT NOT NULL,
        phase           TEXT NOT NULL,
        wall_ms         INTEGER NOT NULL,
        state           TEXT NOT NULL,
        exit_code       INTEGER,
        signal          INTEGER,
        cpu_user_us     INTEGER,
        cpu_system_us   INTEGER,
        max_rss_bytes   INTEGER,
        workspace_bytes INTEGER
    );
    CREATE TABLE cold_returns (
        id      INTEGER PRIMARY KEY,
        run     TEXT NOT NULL,
        phase   TEXT NOT NULL,
        cause   TEXT NOT NULL,
        idle_ms INTEGER NOT NULL,
        wall_ms INTEGER NOT NULL
    );
    CREATE TABLE fingerprints (
        run  TEXT NOT NULL,
        part TEXT NOT NULL,
        json TEXT NOT NULL,
        PRIMARY KEY (run, part)
    );
";

/// What the daemon keeps of a phase beyond its state events (ts-0065-kx): the last usage its session reported, why it
/// failed when the session could tell, and its report. Nothing of the agent's stream is stored here: the events of
/// the stream are ts-0067's.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PhaseRecord {
    /// The last usage event of the phase's session, as it reported it.
    pub usage: Option<Usage>,
    /// `no_result`, `refusal`, `max_tokens`, `max_turns`, `budget`, `blocked`, `api` (`api_<status>` when the result
    /// had a status), `empty_turn`, `settings_ignored` (the settings canary never appeared) or `model_unavailable`
    /// (the agent does not offer the model the role names): what the session said the failure was. `cache` is the
    /// daemon's own: the board's toolchain cache could not be made after the run's request was answered, and the
    /// evidence is the reason. Core's `PhaseState::Failed` carries only `disk`, so the cause is kept here.
    pub failure: Option<String>,
    /// What backs `failure` when the session had some: the end of the agent's stderr for an `empty_turn`, the error
    /// code for an error response. At most [`collide_core::adapter::EVIDENCE_BYTES`], from the end, on a character
    /// boundary. It is untrusted text and may hold what the person did not expect to be kept.
    pub failure_evidence: Option<String>,
    /// The text of the session's final report.
    pub report: Option<String>,
}

/// Why the store could not do what it was asked.
#[derive(Debug)]
pub enum StoreError {
    /// The file could not be read as a store. It was moved to `moved_to`, left whole, and the next [`Store::open`]
    /// makes a fresh store in its place.
    Quarantined { moved_to: PathBuf, reason: String },
    /// The store was written by a newer build: its version is above the newest migration this build knows.
    TooNew { found: u32, known: u32 },
    /// An event's number is not the one after the last: `expected` is the number it had to carry.
    OutOfOrder { expected: u64, found: u64 },
    /// A read or write failed, for example on a full disk. `context` says which.
    Io { context: String, source: io::Error },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Quarantined { moved_to, reason } => write!(
                f,
                "the store could not be read ({reason}); it was moved to {}",
                moved_to.display()
            ),
            StoreError::TooNew { found, known } => write!(
                f,
                "the store is at version {found}, and this build knows up to version {known}"
            ),
            StoreError::OutOfOrder { expected, found } => write!(
                f,
                "event {found} was refused: the next event is number {expected}"
            ),
            StoreError::Io { context, source } => write!(f, "{context}: {source}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// The store of one daemon. It holds the folder and nothing else: see the module doc for why no connection is kept.
#[derive(Debug)]
pub struct Store {
    /// The directory the database file is in.
    pub dir: PathBuf,
}

impl Store {
    /// Opens the store in `dir`, making the folder and the database when they are not there and running the
    /// [`MIGRATIONS`] that are due, each in one transaction. A database that cannot be read, because it is not one or
    /// because it fails SQLite's quick check, is moved aside ([`quarantine`], with its WAL files) and reported, and the
    /// open fails with [`StoreError::Quarantined`] so the caller says so. Opening again makes the fresh store. The
    /// quick check reads the whole file, so an open costs time in proportion to the store's size.
    pub fn open(dir: &Path) -> Result<Store, StoreError> {
        fs::create_dir_all(dir).map_err(|source| StoreError::Io {
            context: format!("making the store folder {}", dir.display()),
            source,
        })?;
        let store = Store {
            dir: dir.to_path_buf(),
        };
        let path = store.db_path();
        keep_side_files(&path)?;
        match prepare(&path) {
            Ok(()) => {
                release_side_files(&path)?;
                Ok(store)
            }
            Err(Unusable::Unreadable(reason)) => {
                let moved_to = quarantine_database(&path, &reason)?;
                Err(StoreError::Quarantined { moved_to, reason })
            }
            Err(Unusable::Failed(error)) => {
                release_side_files(&path)?;
                Err(error)
            }
        }
    }

    /// The database file.
    pub fn db_path(&self) -> PathBuf {
        self.dir.join(DB_FILE)
    }

    /// Appends one event to the event log. `event.seq` is the next number, and a gap or a repeat is refused with
    /// [`StoreError::OutOfOrder`]. The check and the insert are one statement, so two writers cannot both take a number.
    ///
    /// A `run.transition` event also moves the run's row in the index of runs ([`crate::run_store`]), in the same
    /// transaction, so the log and the index never disagree.
    pub fn append_event(&self, event: &Event) -> Result<(), StoreError> {
        let context = "writing an event";
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| sql_error(context, e))?;
        insert_event(&tx, event)?;
        if let EventBody::RunTransition { run, to, .. } = &event.body {
            note_transition(&tx, event.seq, event.wall_ms, run, to)?;
        }
        tx.commit().map_err(|e| sql_error(context, e))
    }

    /// Records the turn a person has seen for `run` (revision 29; ts-0407-vs). Last write wins.
    pub fn set_session_seen(&self, run: &str, seen_turn: u64) -> Result<(), StoreError> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| sql_error("starting the session seen write", e))?;
        let turn = i64::try_from(seen_turn).unwrap_or(i64::MAX);
        tx.execute(
            "INSERT INTO session_seen (run, seen_turn) VALUES (?1, ?2)
             ON CONFLICT(run) DO UPDATE SET seen_turn = excluded.seen_turn",
            params![run, turn],
        )
        .map_err(|e| sql_error("writing the session seen turn", e))?;
        tx.commit()
            .map_err(|e| sql_error("committing the session seen write", e))
    }

    /// Reads the turn a person has seen for `run`, or `None` when none was recorded yet.
    pub fn session_seen(&self, run: &str) -> Result<Option<u64>, StoreError> {
        let conn = self.connect()?;
        match conn.query_row(
            "SELECT seen_turn FROM session_seen WHERE run = ?1",
            params![run],
            |row| row.get::<_, i64>(0),
        ) {
            Ok(turn) => Ok(Some(u64::try_from(turn).unwrap_or(0))),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(sql_error("reading the session seen turn", e)),
        }
    }

    /// Every recorded seen turn across runs.
    pub fn all_session_seen(&self) -> Result<std::collections::BTreeMap<String, u64>, StoreError> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare("SELECT run, seen_turn FROM session_seen")
            .map_err(|e| sql_error("preparing the session seen query", e))?;
        let mut rows = stmt
            .query([])
            .map_err(|e| sql_error("querying the session seen turns", e))?;
        let mut out = std::collections::BTreeMap::new();
        while let Some(row) = rows
            .next()
            .map_err(|e| sql_error("reading a session seen row", e))?
        {
            let run: String = row
                .get(0)
                .map_err(|e| sql_error("reading a session seen run id", e))?;
            let turn: i64 = row
                .get(1)
                .map_err(|e| sql_error("reading a session seen turn", e))?;
            out.insert(run, u64::try_from(turn).unwrap_or(0));
        }
        Ok(out)
    }

    /// The number of the oldest event the log holds. An empty log has none, and its answer is the number the first
    /// event will have, so a client that asks for `since` below it finds nothing missing.
    pub fn oldest_seq(&self) -> Result<u64, StoreError> {
        let conn = self.connect()?;
        let oldest: Option<i64> = conn
            .query_row("SELECT MIN(seq) FROM events", [], |row| row.get(0))
            .map_err(|e| sql_error("reading the first event number", e))?;
        match oldest {
            Some(seq) => Ok(seq as u64),
            None => Ok(last_seq(&conn)? + 1),
        }
    }

    /// The events with `seq` above `after`, in order, for a client that reconnects. `0` is the whole log. A line this
    /// build cannot read as an [`Event`] (one a newer build wrote) is an error that names its number.
    pub fn events_since(&self, after: u64) -> Result<Vec<Event>, StoreError> {
        lines_since(&self.connect()?, after)?
            .into_iter()
            .map(|(seq, line)| {
                serde_json::from_str(&line).map_err(|error| StoreError::Io {
                    context: format!("reading event {seq} of the event log"),
                    source: io::Error::new(io::ErrorKind::InvalidData, error),
                })
            })
            .collect()
    }

    /// Returns the commit recorded by the newest succeeded `Integrate` step outcome for `run`, if any.
    pub fn last_merge_commit(&self, run: &str) -> Result<Option<String>, StoreError> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare("SELECT seq, line FROM events ORDER BY seq DESC")
            .map_err(|e| sql_error("preparing last merge commit query", e))?;
        let mut rows = stmt
            .query([])
            .map_err(|e| sql_error("querying events for merge commit", e))?;
        while let Some(row) = rows
            .next()
            .map_err(|e| sql_error("reading event row for merge commit", e))?
        {
            let line: String = row
                .get(1)
                .map_err(|e| sql_error("reading event line for merge commit", e))?;
            // Quick pre-filter before full JSON deserialization.
            if !line.contains(run) || !line.contains("integrate") {
                continue;
            }
            if let Ok(event) = serde_json::from_str::<Event>(&line)
                && event.actor.run.as_deref() == Some(run)
                && let EventBody::StepOutcome {
                    kind: collide_core::events::StepKind::Integrate,
                    result: collide_core::events::StepResult::Succeeded,
                    detail,
                    ..
                } = event.body
                && !detail.is_empty()
            {
                return Ok(Some(detail));
            }
        }
        Ok(None)
    }

    /// Records the decisions read from `log`, one of `run`'s egress logs, each with its line number.
    pub fn record_egress(
        &self,
        run: &str,
        log: &str,
        entries: &[(u64, RecordedEgress)],
    ) -> Result<(), StoreError> {
        let failed = |e| sql_error("recording egress decisions", e);
        let mut conn = self.connect()?;
        let tx = conn.transaction().map_err(failed)?;
        for (line, entry) in entries {
            tx.execute(
                "INSERT OR IGNORE INTO egress_decisions (run, log, line, at_ms, host, allowed, reason) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![
                    run,
                    log,
                    *line as i64,
                    entry.at_ms as i64,
                    entry.host,
                    entry.allowed,
                    entry.reason
                ],
            )
            .map_err(failed)?;
        }
        tx.commit().map_err(failed)
    }

    /// The egress decisions of `run`, oldest first.
    pub fn egress_decisions(&self, run: &str) -> Result<Vec<RecordedEgress>, StoreError> {
        let failed = |e| sql_error("reading the egress decisions", e);
        let conn = self.connect()?;
        let mut statement = conn
            .prepare(
                "SELECT host, allowed, reason, at_ms FROM egress_decisions WHERE run = ?1 \
                 ORDER BY at_ms, log, line",
            )
            .map_err(failed)?;
        statement
            .query_map([run], |row| {
                Ok(RecordedEgress {
                    host: row.get(0)?,
                    allowed: row.get(1)?,
                    reason: row.get(2)?,
                    at_ms: row.get::<_, i64>(3)? as u64,
                })
            })
            .map_err(failed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(failed)
    }

    /// The `guard.decision` events of `run`, in the log's order, as the run record gives them (0.3, The decision
    /// record). The log is scanned for the event's name first, so the lines of other events are not parsed.
    pub fn guard_decisions(&self, run: &str) -> Result<Vec<RecordedDecision>, StoreError> {
        let conn = self.connect()?;
        let mut statement = conn
            .prepare(
                "SELECT seq, line FROM events WHERE line LIKE '%\"guard.decision\"%' ORDER BY seq",
            )
            .map_err(|e| sql_error("reading the decisions", e))?;
        let lines = statement
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| sql_error("reading the decisions", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| sql_error("reading the decisions", e))?;
        let mut decisions = Vec::new();
        for (seq, line) in lines {
            let event: Event = serde_json::from_str(&line).map_err(|error| StoreError::Io {
                context: format!("reading event {seq} of the event log"),
                source: io::Error::new(io::ErrorKind::InvalidData, error),
            })?;
            if let EventBody::GuardDecision {
                run: of,
                phase,
                tool_call_id,
                layer,
                verdict,
                rule,
                scope,
                actor,
                program,
                host,
            } = event.body
                && of == run
            {
                decisions.push(RecordedDecision {
                    phase,
                    tool_call_id,
                    layer,
                    verdict,
                    rule,
                    scope,
                    actor,
                    program,
                    host,
                    at_ms: event.wall_ms,
                });
            }
        }
        Ok(decisions)
    }

    /// Every host asked for by a run of `board`, from its `guard.decision` events, each once with its latest answer,
    /// newest first (ts-0486-hk). `git` is left false: the caller checks the board's remotes.
    pub fn asked_hosts(&self, board: &str) -> Result<Vec<AskedHost>, StoreError> {
        let conn = self.connect()?;
        let mut run_stmt = conn
            .prepare(
                "SELECT r.run, (SELECT rt.task FROM run_tasks rt WHERE rt.run = r.run ORDER BY rt.ord LIMIT 1) \
                 FROM runs r WHERE r.board = ?1",
            )
            .map_err(|e| sql_error("reading the board's runs", e))?;
        let runs: HashMap<String, Option<String>> = run_stmt
            .query_map([board], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
            })
            .map_err(|e| sql_error("reading the board's runs", e))?
            .collect::<Result<HashMap<_, _>, _>>()
            .map_err(|e| sql_error("reading the board's runs", e))?;
        if runs.is_empty() {
            return Ok(Vec::new());
        }
        let mut statement = conn
            .prepare(
                "SELECT seq, line FROM events WHERE line LIKE '%\"guard.decision\"%' ORDER BY seq",
            )
            .map_err(|e| sql_error("reading the host decisions", e))?;
        let lines = statement
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| sql_error("reading the host decisions", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| sql_error("reading the host decisions", e))?;
        let mut by_host: BTreeMap<String, AskedHost> = BTreeMap::new();
        for (seq, line) in lines {
            let event: Event = serde_json::from_str(&line).map_err(|error| StoreError::Io {
                context: format!("reading event {seq} of the event log"),
                source: io::Error::new(io::ErrorKind::InvalidData, error),
            })?;
            let EventBody::GuardDecision {
                run,
                layer,
                verdict,
                rule,
                scope,
                host: Some(host),
                ..
            } = event.body
            else {
                continue;
            };
            let Some(task) = runs.get(&run) else {
                continue;
            };
            let answer = match (layer, verdict, scope, rule.as_deref()) {
                (GuardLayer::Person, GuardVerdict::Allow, GuardScope::Run, _) => {
                    AskedHostAnswer::AllowedRun
                }
                (GuardLayer::Person, GuardVerdict::Allow, GuardScope::Phase, _) => {
                    AskedHostAnswer::AllowedPhase
                }
                (GuardLayer::Person, GuardVerdict::Deny, GuardScope::Run, _) => {
                    AskedHostAnswer::Revoked
                }
                (GuardLayer::Person, GuardVerdict::Deny, _, _) => AskedHostAnswer::Denied,
                (GuardLayer::Harness, GuardVerdict::Deny, _, Some("no-person-present")) => {
                    AskedHostAnswer::DeniedNoPerson
                }
                (GuardLayer::Harness, GuardVerdict::Deny, _, _) => AskedHostAnswer::Denied,
                // Daemon `harness` allows for a held host do not ask the person and can race a Revoke (held_hosts.rs).
                _ => continue,
            };
            let lower = host.to_lowercase();
            by_host.insert(
                lower.clone(),
                AskedHost {
                    host: lower,
                    last_asked_ms: event.wall_ms,
                    run,
                    task: task.clone(),
                    answer,
                    git: false,
                },
            );
        }
        let mut list: Vec<AskedHost> = by_host.into_values().collect();
        list.sort_by(|a, b| {
            b.last_asked_ms
                .cmp(&a.last_asked_ms)
                .then_with(|| a.host.cmp(&b.host))
        });
        Ok(list)
    }

    /// Writes the phase's record, replacing the one it had: the daemon writes it each time the session reports usage,
    /// and once more when the phase ends.
    pub fn set_phase_record(
        &self,
        run: &str,
        phase: &str,
        record: &PhaseRecord,
    ) -> Result<(), StoreError> {
        let usage = record
            .usage
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| StoreError::Io {
                context: "writing a phase record".to_string(),
                source: io::Error::new(io::ErrorKind::InvalidData, error),
            })?;
        self.connect()?
            .execute(
                "INSERT INTO phase_records (run, phase, usage, failure, failure_evidence, report)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (run, phase) DO UPDATE SET
                     usage = excluded.usage, failure = excluded.failure,
                     failure_evidence = excluded.failure_evidence, report = excluded.report",
                params![
                    run,
                    phase,
                    usage,
                    record.failure,
                    record.failure_evidence,
                    record.report
                ],
            )
            .map_err(|e| sql_error("writing a phase record", e))?;
        Ok(())
    }

    /// Keeps what a file-task run needs to go on after a restart (its params, its session, its workspace): `json` is
    /// the daemon's own text. One row for each run, replaced by the next write.
    pub fn set_run_context(&self, run: &str, json: &str) -> Result<(), StoreError> {
        self.connect()?
            .execute(
                "INSERT INTO run_contexts (run, json) VALUES (?1, ?2)
                 ON CONFLICT (run) DO UPDATE SET json = excluded.json",
                params![run, json],
            )
            .map_err(|e| sql_error("writing a run's context", e))?;
        Ok(())
    }

    /// Takes a run's context out. A run that has none is not an error.
    pub fn delete_run_context(&self, run: &str) -> Result<(), StoreError> {
        self.connect()?
            .execute("DELETE FROM run_contexts WHERE run = ?1", params![run])
            .map_err(|e| sql_error("deleting a run's context", e))?;
        Ok(())
    }

    /// Every run's context as `(run, json)`, in the order the runs were first written.
    pub fn run_contexts(&self) -> Result<Vec<(String, String)>, StoreError> {
        self.pairs(
            "SELECT run, json FROM run_contexts ORDER BY rowid",
            "reading the runs' contexts",
        )
    }

    /// Keeps a Queue item so a restart does not lose it. `json` is the item. Writing the same `id` again replaces it.
    pub fn set_queue_item(
        &self,
        id: &str,
        run: Option<&str>,
        json: &str,
    ) -> Result<(), StoreError> {
        self.connect()?
            .execute(
                "INSERT INTO queue_items (id, run, json) VALUES (?1, ?2, ?3)
                 ON CONFLICT (id) DO UPDATE SET run = excluded.run, json = excluded.json",
                params![id, run, json],
            )
            .map_err(|e| sql_error("writing a queue item", e))?;
        Ok(())
    }

    /// Keeps a Queue item with the `payload` it carries (a queued write, ts-0114-hr) in one row. Writing the same `id`
    /// again replaces both. [`Store::set_queue_item`] leaves a payload that is there alone.
    pub fn set_queue_item_with_payload(
        &self,
        id: &str,
        run: Option<&str>,
        json: &str,
        payload: &str,
    ) -> Result<(), StoreError> {
        self.connect()?
            .execute(
                "INSERT INTO queue_items (id, run, json, payload) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (id) DO UPDATE
                 SET run = excluded.run, json = excluded.json, payload = excluded.payload",
                params![id, run, json, payload],
            )
            .map_err(|e| sql_error("writing a queue item with its payload", e))?;
        Ok(())
    }

    /// The payload of the Queue item `id`, when it has one.
    pub fn queue_payload(&self, id: &str) -> Result<Option<String>, StoreError> {
        let conn = self.connect()?;
        let found = conn.query_row(
            "SELECT payload FROM queue_items WHERE id = ?1",
            params![id],
            |row| row.get::<_, Option<String>>(0),
        );
        match found {
            Ok(payload) => Ok(payload),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(error) => Err(sql_error("reading a queue item's payload", error)),
        }
    }

    /// The payload of every Queue item that has one, as `(id, payload)`, in the order the items were first written.
    pub fn queue_payloads(&self) -> Result<Vec<(String, String)>, StoreError> {
        self.pairs(
            "SELECT id, payload FROM queue_items WHERE payload IS NOT NULL ORDER BY rowid",
            "reading the queue items' payloads",
        )
    }

    /// Takes one Queue item out. An `id` that is not there is not an error.
    pub fn delete_queue_item(&self, id: &str) -> Result<(), StoreError> {
        self.connect()?
            .execute("DELETE FROM queue_items WHERE id = ?1", params![id])
            .map_err(|e| sql_error("deleting a queue item", e))?;
        Ok(())
    }

    /// Every stored Queue item as `(id, json)`, in the order they were first written.
    pub fn queue_items(&self) -> Result<Vec<(String, String)>, StoreError> {
        self.pairs(
            "SELECT id, json FROM queue_items ORDER BY rowid",
            "reading the queue items",
        )
    }

    /// Appends an entry to an interactive session's queue with status `queued` (0.11, Session queues; ts-0463-jg).
    pub fn session_queue_add(
        &self,
        session: &str,
        task: Option<&str>,
        text: &str,
        now_ms: u64,
    ) -> Result<collide_core::owner::SessionQueueEntry, StoreError> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| sql_error("starting session queue add", e))?;
        let next_pos: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(position), 0) + 1 FROM session_queue_entries WHERE session = ?1",
                params![session],
                |row| row.get(0),
            )
            .map_err(|e| sql_error("reading session queue position", e))?;
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        tx.execute(
            "INSERT INTO session_queue_entries (session, position, task, text, status, created_ms, updated_ms)
             VALUES (?1, ?2, ?3, ?4, 'queued', ?5, ?5)",
            params![session, next_pos, task, text, now],
        )
        .map_err(|e| sql_error("inserting session queue entry", e))?;
        let seq = tx.last_insert_rowid();
        tx.commit()
            .map_err(|e| sql_error("committing session queue add", e))?;
        Ok(collide_core::owner::SessionQueueEntry {
            id: format!("sq-{seq}"),
            session: session.to_string(),
            position: u32::try_from(next_pos).unwrap_or(u32::MAX),
            task: task.map(str::to_string),
            text: text.to_string(),
            status: collide_core::owner::SessionQueueStatus::Queued,
            created_ms: now_ms,
            updated_ms: now_ms,
        })
    }

    /// Lists every entry of `session` in queue order.
    pub fn session_queue_list(
        &self,
        session: &str,
    ) -> Result<Vec<collide_core::owner::SessionQueueEntry>, StoreError> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare(
                "SELECT seq, session, position, task, text, status, created_ms, updated_ms
                 FROM session_queue_entries
                 WHERE session = ?1
                 ORDER BY position ASC, seq ASC",
            )
            .map_err(|e| sql_error("preparing session queue list", e))?;
        let rows = stmt
            .query_map(params![session], read_session_queue_row)
            .map_err(|e| sql_error("querying session queue list", e))?;
        let mut entries = Vec::new();
        for row in rows {
            entries.push(row.map_err(|e| sql_error("reading session queue row", e))?);
        }
        Ok(entries)
    }

    /// Marks the first `queued` entry of `session` as `in_progress`, enforcing at most one `in_progress` entry per
    /// session inside a single transaction. Returns `Err(SessionQueueError::AlreadyInProgress(id))` if one is already
    /// in progress, or `Ok(None)` when the queue has no queued entry.
    pub fn session_queue_next(
        &self,
        session: &str,
        now_ms: u64,
    ) -> Result<Option<collide_core::owner::SessionQueueEntry>, SessionQueueStoreError> {
        let mut conn = self.connect().map_err(SessionQueueStoreError::Store)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| {
                SessionQueueStoreError::Store(sql_error("starting session queue next", e))
            })?;
        let active: Option<i64> = match tx.query_row(
            "SELECT seq FROM session_queue_entries
             WHERE session = ?1 AND status = 'in_progress'
             ORDER BY position ASC, seq ASC
             LIMIT 1",
            params![session],
            |row| row.get(0),
        ) {
            Ok(seq) => Some(seq),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(e) => {
                return Err(SessionQueueStoreError::Store(sql_error(
                    "checking active session queue entry",
                    e,
                )));
            }
        };
        if let Some(seq) = active {
            return Err(SessionQueueStoreError::AlreadyInProgress(format!(
                "sq-{seq}"
            )));
        }
        let next_seq: Option<i64> = match tx.query_row(
            "SELECT seq FROM session_queue_entries
             WHERE session = ?1 AND status = 'queued'
             ORDER BY position ASC, seq ASC
             LIMIT 1",
            params![session],
            |row| row.get(0),
        ) {
            Ok(seq) => Some(seq),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(e) => {
                return Err(SessionQueueStoreError::Store(sql_error(
                    "reading next queued session queue entry",
                    e,
                )));
            }
        };
        let Some(seq) = next_seq else {
            return Ok(None);
        };
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        tx.execute(
            "UPDATE session_queue_entries SET status = 'in_progress', updated_ms = ?1
             WHERE seq = ?2 AND session = ?3",
            params![now, seq, session],
        )
        .map_err(|e| {
            SessionQueueStoreError::Store(sql_error("updating session queue entry", e))
        })?;
        let entry = tx
            .query_row(
                "SELECT seq, session, position, task, text, status, created_ms, updated_ms
                 FROM session_queue_entries
                 WHERE seq = ?1 AND session = ?2",
                params![seq, session],
                read_session_queue_row,
            )
            .map_err(|e| {
                SessionQueueStoreError::Store(sql_error("reading updated session queue entry", e))
            })?;
        tx.commit().map_err(|e| {
            SessionQueueStoreError::Store(sql_error("committing session queue next", e))
        })?;
        Ok(Some(entry))
    }

    /// Marks an entry of `session` as `done` without touching any task status.
    /// Scoped strictly by `session`: an entry id belonging to another session yields `NotFound`.
    pub fn session_queue_done(
        &self,
        session: &str,
        seq: Option<i64>,
        now_ms: u64,
    ) -> Result<collide_core::owner::SessionQueueEntry, SessionQueueStoreError> {
        let mut conn = self.connect().map_err(SessionQueueStoreError::Store)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| {
                SessionQueueStoreError::Store(sql_error("starting session queue done", e))
            })?;
        let target_seq = match seq {
            Some(seq) => {
                let exists: Option<i64> = match tx.query_row(
                    "SELECT seq FROM session_queue_entries WHERE seq = ?1 AND session = ?2",
                    params![seq, session],
                    |row| row.get(0),
                ) {
                    Ok(seq) => Some(seq),
                    Err(rusqlite::Error::QueryReturnedNoRows) => None,
                    Err(e) => {
                        return Err(SessionQueueStoreError::Store(sql_error(
                            "checking session queue entry",
                            e,
                        )));
                    }
                };
                exists.ok_or_else(|| SessionQueueStoreError::NotFound(format!("sq-{seq}")))?
            }
            None => match tx.query_row(
                "SELECT seq FROM session_queue_entries
                 WHERE session = ?1 AND status = 'in_progress'
                 ORDER BY position ASC, seq ASC
                 LIMIT 1",
                params![session],
                |row| row.get(0),
            ) {
                Ok(seq) => seq,
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    return Err(SessionQueueStoreError::NoneInProgress);
                }
                Err(e) => {
                    return Err(SessionQueueStoreError::Store(sql_error(
                        "finding active session queue entry",
                        e,
                    )));
                }
            },
        };
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        tx.execute(
            "UPDATE session_queue_entries SET status = 'done', updated_ms = ?1
             WHERE seq = ?2 AND session = ?3",
            params![now, target_seq, session],
        )
        .map_err(|e| {
            SessionQueueStoreError::Store(sql_error("marking session queue entry done", e))
        })?;
        let entry = tx
            .query_row(
                "SELECT seq, session, position, task, text, status, created_ms, updated_ms
                 FROM session_queue_entries
                 WHERE seq = ?1 AND session = ?2",
                params![target_seq, session],
                read_session_queue_row,
            )
            .map_err(|e| {
                SessionQueueStoreError::Store(sql_error("reading done session queue entry", e))
            })?;
        tx.commit().map_err(|e| {
            SessionQueueStoreError::Store(sql_error("committing session queue done", e))
        })?;
        Ok(entry)
    }

    /// Loads one board's Up next list, returning an empty default list if none has been written yet.
    pub fn up_next_list(&self, board: &str) -> Result<collide_core::owner::UpNextList, StoreError> {
        let conn = self.connect()?;
        read_up_next_list(&conn, board)
    }

    /// Returns every board's Up next list that is currently paused (used to derive `QueueKind::UpNextPaused` items).
    pub fn up_next_paused_lists(
        &self,
        board: Option<&str>,
    ) -> Result<Vec<collide_core::owner::UpNextList>, StoreError> {
        let conn = self.connect()?;
        let boards: Vec<String> = match board {
            Some(board) => {
                let mut stmt = conn
                    .prepare(
                        "SELECT board FROM up_next_lists
                         WHERE board = ?1 AND paused_reason IS NOT NULL",
                    )
                    .map_err(|e| sql_error("preparing paused up_next query", e))?;
                stmt.query_map(params![board], |row| row.get(0))
                    .map_err(|e| sql_error("querying paused up_next lists", e))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| sql_error("reading paused up_next board", e))?
            }
            None => {
                let mut stmt = conn
                    .prepare(
                        "SELECT board FROM up_next_lists
                         WHERE paused_reason IS NOT NULL
                         ORDER BY paused_since_ms ASC, board ASC",
                    )
                    .map_err(|e| sql_error("preparing paused up_next query", e))?;
                stmt.query_map([], |row| row.get(0))
                    .map_err(|e| sql_error("querying paused up_next lists", e))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| sql_error("reading paused up_next board", e))?
            }
        };
        let mut out = Vec::with_capacity(boards.len());
        for b in boards {
            out.push(read_up_next_list(&conn, &b)?);
        }
        Ok(out)
    }

    /// Returns every `group_id` referenced by an `up_next_entries` row that `group.advance` must skip:
    /// groups on a paused Up next list, or groups whose entry status is not `'running'`
    /// (e.g., resumed `'pending'` entries waiting for their turn, `'paused'`, or stale `'skipped'`/`'landed'`).
    pub fn up_next_held_group_ids(&self) -> Result<std::collections::BTreeSet<String>, StoreError> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT e.group_id
                 FROM up_next_entries e
                 LEFT JOIN up_next_lists l ON l.board = e.board
                 WHERE e.group_id IS NOT NULL
                   AND (l.paused_reason IS NOT NULL OR e.status != 'running')",
            )
            .map_err(|e| sql_error("preparing held up_next group ids query", e))?;
        let ids = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| sql_error("querying held up_next group ids", e))?
            .collect::<Result<std::collections::BTreeSet<_>, _>>()
            .map_err(|e| sql_error("reading held up_next group id", e))?;
        Ok(ids)
    }

    /// Appends a new `pending` entry to `entry.board`'s Up next list.
    pub fn up_next_add(
        &self,
        entry: &UpNextNewEntry,
    ) -> Result<collide_core::owner::UpNextEntry, StoreError> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| sql_error("starting up_next add", e))?;
        let now = i64::try_from(entry.now_ms).unwrap_or(i64::MAX);
        ensure_up_next_list_row(&tx, &entry.board, now)?;
        let next_pos: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM up_next_entries WHERE board = ?1",
                params![entry.board],
                |row| row.get(0),
            )
            .map_err(|e| sql_error("reading up_next position", e))?;
        let tasks_json = serde_json::to_string(&entry.tasks).unwrap_or_else(|_| "[]".to_string());
        let blocked_by_json =
            serde_json::to_string(&entry.blocked_by).unwrap_or_else(|_| "[]".to_string());
        let mode = entry.mode.map(up_next_mode_str);
        tx.execute(
            "INSERT INTO up_next_entries
             (board, position, kind, label, tasks_json, blocked_by_json, mode, workflow, added_by,
              status, created_ms, updated_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10, ?10)",
            params![
                entry.board,
                next_pos,
                up_next_kind_str(entry.kind),
                entry.label,
                tasks_json,
                blocked_by_json,
                mode,
                entry.workflow,
                up_next_added_by_str(entry.added_by),
                now
            ],
        )
        .map_err(|e| sql_error("inserting up_next entry", e))?;
        let seq = tx.last_insert_rowid();
        let inserted = tx
            .query_row(
                "SELECT seq, board, position, kind, label, tasks_json, blocked_by_json, mode,
                        workflow, added_by, status, run_id, group_id, merge_commit, pause_reason,
                        created_ms, updated_ms
                 FROM up_next_entries WHERE seq = ?1",
                params![seq],
                read_up_next_entry_row,
            )
            .map_err(|e| sql_error("reading inserted up_next entry", e))?;
        tx.commit()
            .map_err(|e| sql_error("committing up_next add", e))?;
        Ok(inserted)
    }

    /// Reorders a `pending` entry on `board` to 0-based `target_position`.
    pub fn up_next_move(
        &self,
        board: &str,
        seq: i64,
        target_position: usize,
        now_ms: u64,
    ) -> Result<collide_core::owner::UpNextList, UpNextStoreError> {
        let mut conn = self.connect().map_err(UpNextStoreError::Store)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| UpNextStoreError::Store(sql_error("starting up_next move", e)))?;
        let mut entries = read_up_next_entries(&tx, board).map_err(UpNextStoreError::Store)?;
        let id = format!("un-{seq}");
        let Some(from_idx) = entries.iter().position(|e| e.id == id) else {
            return Err(UpNextStoreError::NotFound(id));
        };
        if entries[from_idx].status != collide_core::owner::UpNextStatus::Pending {
            return Err(UpNextStoreError::Conflict(format!(
                "entry {id} has already started and cannot be moved"
            )));
        }
        let item = entries.remove(from_idx);
        let to_idx = target_position.min(entries.len());
        entries.insert(to_idx, item);
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        reindex_up_next_entries(&tx, &entries, now).map_err(UpNextStoreError::Store)?;
        let list = read_up_next_list(&tx, board).map_err(UpNextStoreError::Store)?;
        tx.commit()
            .map_err(|e| UpNextStoreError::Store(sql_error("committing up_next move", e)))?;
        Ok(list)
    }

    /// Removes a `pending` or `paused` entry from `board`. Removing the paused entry clears the list's pause state.
    pub fn up_next_remove(
        &self,
        board: &str,
        seq: i64,
        now_ms: u64,
    ) -> Result<collide_core::owner::UpNextList, UpNextStoreError> {
        let mut conn = self.connect().map_err(UpNextStoreError::Store)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| UpNextStoreError::Store(sql_error("starting up_next remove", e)))?;
        let mut entries = read_up_next_entries(&tx, board).map_err(UpNextStoreError::Store)?;
        let id = format!("un-{seq}");
        let Some(idx) = entries.iter().position(|e| e.id == id) else {
            return Err(UpNextStoreError::NotFound(id));
        };
        match entries[idx].status {
            collide_core::owner::UpNextStatus::Pending
            | collide_core::owner::UpNextStatus::Paused => {}
            _ => {
                return Err(UpNextStoreError::Conflict(format!(
                    "entry {id} cannot be removed after it has started"
                )));
            }
        }
        tx.execute(
            "DELETE FROM up_next_entries WHERE seq = ?1 AND board = ?2",
            params![seq, board],
        )
        .map_err(|e| UpNextStoreError::Store(sql_error("deleting up_next entry", e)))?;
        entries.remove(idx);
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        reindex_up_next_entries(&tx, &entries, now).map_err(UpNextStoreError::Store)?;
        tx.execute(
            "UPDATE up_next_lists
             SET paused_reason = NULL, paused_entry_id = NULL, paused_run = NULL,
                 paused_since_ms = NULL, updated_ms = ?1
             WHERE board = ?2 AND paused_entry_id = ?3",
            params![now, board, id],
        )
        .map_err(|e| UpNextStoreError::Store(sql_error("clearing up_next pause on remove", e)))?;
        let list = read_up_next_list(&tx, board).map_err(UpNextStoreError::Store)?;
        tx.commit()
            .map_err(|e| UpNextStoreError::Store(sql_error("committing up_next remove", e)))?;
        Ok(list)
    }

    /// Updates `overlap` and/or `cap` for `board`'s Up next list.
    pub fn up_next_set_options(
        &self,
        board: &str,
        overlap: Option<bool>,
        cap: Option<u32>,
        now_ms: u64,
    ) -> Result<collide_core::owner::UpNextList, UpNextStoreError> {
        if cap == Some(0) {
            return Err(UpNextStoreError::Invalid(
                "the concurrency cap must be at least 1".to_string(),
            ));
        }
        let mut conn = self.connect().map_err(UpNextStoreError::Store)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| UpNextStoreError::Store(sql_error("starting up_next set_options", e)))?;
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        ensure_up_next_list_row(&tx, board, now).map_err(UpNextStoreError::Store)?;
        if let Some(overlap) = overlap {
            tx.execute(
                "UPDATE up_next_lists SET overlap = ?1, updated_ms = ?2 WHERE board = ?3",
                params![i64::from(overlap), now, board],
            )
            .map_err(|e| UpNextStoreError::Store(sql_error("updating up_next overlap", e)))?;
        }
        if let Some(cap) = cap {
            tx.execute(
                "UPDATE up_next_lists SET cap = ?1, updated_ms = ?2 WHERE board = ?3",
                params![i64::from(cap), now, board],
            )
            .map_err(|e| UpNextStoreError::Store(sql_error("updating up_next cap", e)))?;
        }
        let list = read_up_next_list(&tx, board).map_err(UpNextStoreError::Store)?;
        tx.commit()
            .map_err(|e| UpNextStoreError::Store(sql_error("committing up_next set_options", e)))?;
        Ok(list)
    }

    /// Marks an entry as `running` with either `run_id` or `group_id`.
    pub fn up_next_mark_running(
        &self,
        board: &str,
        seq: i64,
        run_id: Option<&str>,
        group_id: Option<&str>,
        now_ms: u64,
    ) -> Result<(), StoreError> {
        let conn = self.connect()?;
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        conn.execute(
            "UPDATE up_next_entries
             SET status = 'running', run_id = ?1, group_id = ?2, pause_reason = NULL, updated_ms = ?3
             WHERE seq = ?4 AND board = ?5",
            params![run_id, group_id, now, seq, board],
        )
        .map_err(|e| sql_error("marking up_next entry running", e))?;
        Ok(())
    }

    /// Marks an entry as `landed` with its optional `merge_commit`.
    pub fn up_next_mark_landed(
        &self,
        board: &str,
        seq: i64,
        merge_commit: Option<&str>,
        now_ms: u64,
    ) -> Result<(), StoreError> {
        let conn = self.connect()?;
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        conn.execute(
            "UPDATE up_next_entries
             SET status = 'landed', merge_commit = ?1, pause_reason = NULL, updated_ms = ?2
             WHERE seq = ?3 AND board = ?4",
            params![merge_commit, now, seq, board],
        )
        .map_err(|e| sql_error("marking up_next entry landed", e))?;
        Ok(())
    }

    /// Marks an entry as `paused` and pauses the board's Up next list until the person resumes, skips, or removes it.
    pub fn up_next_pause(
        &self,
        board: &str,
        seq: i64,
        reason: &str,
        run_id: Option<&str>,
        now_ms: u64,
    ) -> Result<(), StoreError> {
        let mut conn = self.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| sql_error("starting up_next pause", e))?;
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        ensure_up_next_list_row(&tx, board, now)?;
        let id = format!("un-{seq}");
        tx.execute(
            "UPDATE up_next_entries
             SET status = 'paused', pause_reason = ?1, updated_ms = ?2
             WHERE seq = ?3 AND board = ?4",
            params![reason, now, seq, board],
        )
        .map_err(|e| sql_error("marking up_next entry paused", e))?;
        tx.execute(
            "UPDATE up_next_lists
             SET paused_reason = ?1, paused_entry_id = ?2, paused_run = ?3,
                 paused_since_ms = ?4, updated_ms = ?4
             WHERE board = ?5",
            params![reason, id, run_id, now, board],
        )
        .map_err(|e| sql_error("pausing up_next list", e))?;
        tx.commit()
            .map_err(|e| sql_error("committing up_next pause", e))?;
        Ok(())
    }

    /// Resumes a paused Up next list by clearing the pause and resetting the paused entry to `pending`.
    pub fn up_next_resume(
        &self,
        board: &str,
        target_seq: Option<i64>,
        now_ms: u64,
    ) -> Result<collide_core::owner::UpNextList, UpNextStoreError> {
        let mut conn = self.connect().map_err(UpNextStoreError::Store)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| UpNextStoreError::Store(sql_error("starting up_next resume", e)))?;
        let list = read_up_next_list(&tx, board).map_err(UpNextStoreError::Store)?;
        let entry_id = resolve_paused_entry_id(&list, target_seq)?;
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        if let Some(id) = &entry_id
            && let Ok(seq) = parse_up_next_seq_raw(id)
        {
            tx.execute(
                "UPDATE up_next_entries
                 SET status = 'pending', run_id = NULL, pause_reason = NULL, updated_ms = ?1
                 WHERE seq = ?2 AND board = ?3",
                params![now, seq, board],
            )
            .map_err(|e| UpNextStoreError::Store(sql_error("resetting paused up_next entry", e)))?;
        }
        tx.execute(
            "UPDATE up_next_lists
             SET paused_reason = NULL, paused_entry_id = NULL, paused_run = NULL,
                 paused_since_ms = NULL, updated_ms = ?1
             WHERE board = ?2",
            params![now, board],
        )
        .map_err(|e| UpNextStoreError::Store(sql_error("clearing up_next pause", e)))?;
        let updated = read_up_next_list(&tx, board).map_err(UpNextStoreError::Store)?;
        tx.commit()
            .map_err(|e| UpNextStoreError::Store(sql_error("committing up_next resume", e)))?;
        Ok(updated)
    }

    /// Skips the paused entry and clears the pause so later entries can proceed.
    pub fn up_next_skip(
        &self,
        board: &str,
        target_seq: Option<i64>,
        now_ms: u64,
    ) -> Result<collide_core::owner::UpNextList, UpNextStoreError> {
        let mut conn = self.connect().map_err(UpNextStoreError::Store)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| UpNextStoreError::Store(sql_error("starting up_next skip", e)))?;
        let list = read_up_next_list(&tx, board).map_err(UpNextStoreError::Store)?;
        let entry_id = resolve_paused_entry_id(&list, target_seq)?;
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX);
        if let Some(id) = &entry_id
            && let Ok(seq) = parse_up_next_seq_raw(id)
        {
            tx.execute(
                "UPDATE up_next_entries
                 SET status = 'skipped', pause_reason = NULL, updated_ms = ?1
                 WHERE seq = ?2 AND board = ?3",
                params![now, seq, board],
            )
            .map_err(|e| UpNextStoreError::Store(sql_error("skipping paused up_next entry", e)))?;
        }
        tx.execute(
            "UPDATE up_next_lists
             SET paused_reason = NULL, paused_entry_id = NULL, paused_run = NULL,
                 paused_since_ms = NULL, updated_ms = ?1
             WHERE board = ?2",
            params![now, board],
        )
        .map_err(|e| UpNextStoreError::Store(sql_error("clearing up_next pause on skip", e)))?;
        let updated = read_up_next_list(&tx, board).map_err(UpNextStoreError::Store)?;
        tx.commit()
            .map_err(|e| UpNextStoreError::Store(sql_error("committing up_next skip", e)))?;
        Ok(updated)
    }

    /// Stores a question a run asked a person (0.8, Question; ts-0391-ep). Every ask inserts its own row so
    /// re-asking the same `QueueItem.id` preserves prior answered rows. Returns the inserted row's `seq`.
    pub fn record_question_asked(
        &self,
        question: &RunQuestion,
        board: Option<&str>,
    ) -> Result<i64, StoreError> {
        let kind = match question.kind {
            RunQuestionKind::AskHuman => "ask_human",
            RunQuestionKind::HumanPhase => "human_phase",
            RunQuestionKind::FollowUp => "follow_up",
        };
        let tokens = serde_json::to_string(&question.tokens).unwrap_or_else(|_| "[]".to_string());
        let asked_ms = i64::try_from(question.asked_ms).unwrap_or(i64::MAX);
        let round = question.round.map(i64::from);
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO run_questions
             (id, board, kind, task, run, phase, round, asked_ms, text, tokens, answer, answered_by, answered_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, NULL, NULL)",
            params![
                question.id,
                board,
                kind,
                question.task,
                question.run,
                question.phase,
                round,
                asked_ms,
                question.text,
                tokens
            ],
        )
        .map_err(|e| sql_error("writing a run question", e))?;
        Ok(conn.last_insert_rowid())
    }

    /// The `seq` of the newest unanswered question row with `id`, if any.
    pub fn open_question_seq(&self, id: &str) -> Result<Option<i64>, StoreError> {
        let conn = self.connect()?;
        match conn.query_row(
            "SELECT seq FROM run_questions
             WHERE id = ?1 AND answer IS NULL
             ORDER BY seq DESC
             LIMIT 1",
            params![id],
            |row| row.get::<_, i64>(0),
        ) {
            Ok(seq) => Ok(Some(seq)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(sql_error("reading an open run question", e)),
        }
    }

    /// Records the answer to the specific question row identified by `seq`. Returns whether a row was updated.
    pub fn answer_question_seq(
        &self,
        seq: i64,
        answer: &str,
        answered_by: &str,
        answered_ms: u64,
    ) -> Result<bool, StoreError> {
        let answered_ms = i64::try_from(answered_ms).unwrap_or(i64::MAX);
        let updated = self
            .connect()?
            .execute(
                "UPDATE run_questions
                 SET answer = ?2, answered_by = ?3, answered_ms = ?4
                 WHERE seq = ?1 AND answer IS NULL",
                params![seq, answer, answered_by, answered_ms],
            )
            .map_err(|e| sql_error("updating a run question answer", e))?;
        Ok(updated > 0)
    }

    /// Clears a recorded answer on `seq` when a transition that saved it ahead of time is refused or rolled back.
    pub fn clear_question_answer_seq(&self, seq: i64) -> Result<(), StoreError> {
        self.connect()?
            .execute(
                "UPDATE run_questions
                 SET answer = NULL, answered_by = NULL, answered_ms = NULL
                 WHERE seq = ?1",
                params![seq],
            )
            .map_err(|e| sql_error("clearing a run question answer", e))?;
        Ok(())
    }

    /// Records the answer to the specific question row identified by `seq`.
    pub fn record_question_answered_seq(
        &self,
        seq: i64,
        answer: &str,
        answered_by: &str,
        answered_ms: u64,
    ) -> Result<(), StoreError> {
        self.answer_question_seq(seq, answer, answered_by, answered_ms)
            .map(|_| ())
    }

    /// Records the answer to the newest unanswered question row with `id`, who answered it, and when.
    pub fn record_question_answered(
        &self,
        id: &str,
        answer: &str,
        answered_by: &str,
        answered_ms: u64,
    ) -> Result<(), StoreError> {
        let answered_ms = i64::try_from(answered_ms).unwrap_or(i64::MAX);
        self.connect()?
            .execute(
                "UPDATE run_questions
                 SET answer = ?2, answered_by = ?3, answered_ms = ?4
                 WHERE seq = (
                     SELECT seq FROM run_questions
                     WHERE id = ?1 AND answer IS NULL
                     ORDER BY seq DESC
                     LIMIT 1
                 )",
                params![id, answer, answered_by, answered_ms],
            )
            .map_err(|e| sql_error("updating a run question answer", e))?;
        Ok(())
    }

    /// All questions runs asked about any of `tasks` on `board`, newest first.
    pub fn run_questions_for_tasks(
        &self,
        board: &str,
        tasks: &[String],
    ) -> Result<Vec<RunQuestion>, StoreError> {
        if tasks.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = std::iter::repeat_n("?", tasks.len())
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT q.id, q.kind, q.task, q.run, q.phase, q.round, q.asked_ms, q.text, q.tokens,
                    q.answer, q.answered_by, q.answered_ms
             FROM run_questions q
             LEFT JOIN runs r ON r.run = q.run
             WHERE COALESCE(NULLIF(q.board, ''), r.board) = ?1
               AND q.task IN ({placeholders})
             ORDER BY q.asked_ms DESC, q.seq DESC"
        );
        let conn = self.connect()?;
        let mut statement = conn
            .prepare(&sql)
            .map_err(|e| sql_error("reading run questions", e))?;
        let mut bound: Vec<&dyn rusqlite::ToSql> = Vec::with_capacity(tasks.len() + 1);
        bound.push(&board);
        for t in tasks {
            bound.push(t);
        }
        let rows = statement
            .query_map(bound.as_slice(), |row| {
                let kind_str: String = row.get(1)?;
                let kind = match kind_str.as_str() {
                    "human_phase" => RunQuestionKind::HumanPhase,
                    "follow_up" => RunQuestionKind::FollowUp,
                    _ => RunQuestionKind::AskHuman,
                };
                let round: Option<i64> = row.get(5)?;
                let asked_ms: i64 = row.get(6)?;
                let tokens_json: String = row.get(8)?;
                let tokens: Vec<String> = serde_json::from_str(&tokens_json).unwrap_or_default();
                let answered_ms: Option<i64> = row.get(11)?;
                Ok(RunQuestion {
                    id: row.get(0)?,
                    kind,
                    task: row.get(2)?,
                    run: row.get(3)?,
                    phase: row.get(4)?,
                    round: round.and_then(|r| u32::try_from(r).ok()),
                    asked_ms: u64::try_from(asked_ms).unwrap_or(0),
                    text: row.get(7)?,
                    tokens,
                    answer: row.get(9)?,
                    answered_by: row.get(10)?,
                    answered_ms: answered_ms.and_then(|ms| u64::try_from(ms).ok()),
                })
            })
            .map_err(|e| sql_error("reading run questions", e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| sql_error("reading run questions", e))
    }

    /// Reads one run question by its surrogate `seq`, along with its board and `kept_ms` marker when exported.
    pub fn question_by_seq(
        &self,
        seq: i64,
    ) -> Result<Option<(String, RunQuestion, Option<u64>)>, StoreError> {
        let conn = self.connect()?;
        match conn.query_row(
            "SELECT q.board, q.id, q.kind, q.task, q.run, q.phase, q.round, q.asked_ms, q.text, q.tokens,
                    q.answer, q.answered_by, q.answered_ms, q.kept_ms
             FROM run_questions q
             WHERE q.seq = ?1",
            params![seq],
            |row| {
                let board: Option<String> = row.get(0)?;
                let kind_str: String = row.get(2)?;
                let kind = match kind_str.as_str() {
                    "human_phase" => RunQuestionKind::HumanPhase,
                    "follow_up" => RunQuestionKind::FollowUp,
                    _ => RunQuestionKind::AskHuman,
                };
                let round: Option<i64> = row.get(6)?;
                let asked_ms: i64 = row.get(7)?;
                let tokens_json: String = row.get(9)?;
                let tokens: Vec<String> = serde_json::from_str(&tokens_json).unwrap_or_default();
                let answered_ms: Option<i64> = row.get(12)?;
                let kept_ms: Option<i64> = row.get(13)?;
                Ok((
                    board.unwrap_or_default(),
                    RunQuestion {
                        id: row.get(1)?,
                        kind,
                        task: row.get(3)?,
                        run: row.get(4)?,
                        phase: row.get(5)?,
                        round: round.and_then(|r| u32::try_from(r).ok()),
                        asked_ms: u64::try_from(asked_ms).unwrap_or(0),
                        text: row.get(8)?,
                        tokens,
                        answer: row.get(10)?,
                        answered_by: row.get(11)?,
                        answered_ms: answered_ms.and_then(|ms| u64::try_from(ms).ok()),
                    },
                    kept_ms.and_then(|ms| u64::try_from(ms).ok()),
                ))
            },
        ) {
            Ok(row) => Ok(Some(row)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(sql_error("reading a run question by seq", e)),
        }
    }

    /// All questions of `run` that have not yet been exported (`kept_ms IS NULL`), oldest first.
    pub fn unkept_questions_for_run(
        &self,
        run: &str,
    ) -> Result<Vec<(i64, RunQuestion)>, StoreError> {
        let conn = self.connect()?;
        let mut statement = conn
            .prepare(
                "SELECT seq, id, kind, task, run, phase, round, asked_ms, text, tokens,
                        answer, answered_by, answered_ms
                 FROM run_questions
                 WHERE run = ?1 AND kept_ms IS NULL
                 ORDER BY asked_ms ASC, seq ASC",
            )
            .map_err(|e| sql_error("preparing unkept run questions query", e))?;
        let rows = statement
            .query_map(params![run], |row| {
                let seq: i64 = row.get(0)?;
                let kind_str: String = row.get(2)?;
                let kind = match kind_str.as_str() {
                    "human_phase" => RunQuestionKind::HumanPhase,
                    "follow_up" => RunQuestionKind::FollowUp,
                    _ => RunQuestionKind::AskHuman,
                };
                let round: Option<i64> = row.get(6)?;
                let asked_ms: i64 = row.get(7)?;
                let tokens_json: String = row.get(9)?;
                let tokens: Vec<String> = serde_json::from_str(&tokens_json).unwrap_or_default();
                let answered_ms: Option<i64> = row.get(12)?;
                Ok((
                    seq,
                    RunQuestion {
                        id: row.get(1)?,
                        kind,
                        task: row.get(3)?,
                        run: row.get(4)?,
                        phase: row.get(5)?,
                        round: round.and_then(|r| u32::try_from(r).ok()),
                        asked_ms: u64::try_from(asked_ms).unwrap_or(0),
                        text: row.get(8)?,
                        tokens,
                        answer: row.get(10)?,
                        answered_by: row.get(11)?,
                        answered_ms: answered_ms.and_then(|ms| u64::try_from(ms).ok()),
                    },
                ))
            })
            .map_err(|e| sql_error("reading unkept run questions", e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| sql_error("reading unkept run questions", e))
    }

    /// Marks the question row `seq` as exported to its configured destination at `kept_ms`.
    pub fn mark_question_kept(&self, seq: i64, kept_ms: u64) -> Result<(), StoreError> {
        let kept_ms = i64::try_from(kept_ms).unwrap_or(i64::MAX);
        self.connect()?
            .execute(
                "UPDATE run_questions SET kept_ms = ?2 WHERE seq = ?1",
                params![seq, kept_ms],
            )
            .map_err(|e| sql_error("marking a run question kept", e))?;
        Ok(())
    }

    /// Deletes all stored questions for `run` (used for `questions.keep: none` when a run ends).
    pub fn delete_run_questions(&self, run: &str) -> Result<usize, StoreError> {
        self.connect()?
            .execute("DELETE FROM run_questions WHERE run = ?1", params![run])
            .map_err(|e| sql_error("deleting run questions", e))
    }

    fn pairs(&self, sql: &str, context: &str) -> Result<Vec<(String, String)>, StoreError> {
        let conn = self.connect()?;
        let mut statement = conn.prepare(sql).map_err(|e| sql_error(context, e))?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| sql_error(context, e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| sql_error(context, e))
    }

    /// Keeps a warning of a run (ts-0104-gx), after the ones it already has. The warning is its own JSON, so a new kind
    /// or field needs no migration.
    pub fn add_run_warning(&self, run: &str, warning: &RunWarning) -> Result<(), StoreError> {
        let json = serde_json::to_string(warning).map_err(|error| StoreError::Io {
            context: format!("writing a warning of run {run}"),
            source: io::Error::new(io::ErrorKind::InvalidData, error),
        })?;
        self.connect()?
            .execute(
                "INSERT INTO run_warnings (run, json) VALUES (?1, ?2)",
                params![run, json],
            )
            .map_err(|e| sql_error("writing a run's warning", e))?;
        Ok(())
    }

    /// The warnings of `run`, oldest first. A run with none (every run from before the table) has an empty list.
    pub fn run_warnings(&self, run: &str) -> Result<Vec<RunWarning>, StoreError> {
        let conn = self.connect()?;
        let mut statement = conn
            .prepare("SELECT json FROM run_warnings WHERE run = ?1 ORDER BY id")
            .map_err(|e| sql_error("reading a run's warnings", e))?;
        let rows = statement
            .query_map(params![run], |row| row.get::<_, String>(0))
            .map_err(|e| sql_error("reading a run's warnings", e))?;
        let texts = rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| sql_error("reading a run's warnings", e))?;
        texts
            .iter()
            .map(|text| serde_json::from_str::<RunWarning>(text))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| StoreError::Io {
                context: format!("reading the warnings of run {run}"),
                source: io::Error::new(io::ErrorKind::InvalidData, error),
            })
    }

    /// The phase's record, or `None` for a phase that has none.
    pub fn phase_record(&self, run: &str, phase: &str) -> Result<Option<PhaseRecord>, StoreError> {
        let conn = self.connect()?;
        let row = conn.query_row(
            "SELECT usage, failure, failure_evidence, report FROM phase_records WHERE run = ?1 AND phase = ?2",
            params![run, phase],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            },
        );
        let (usage, failure, failure_evidence, report) = match row {
            Ok(row) => row,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
            Err(error) => return Err(sql_error("reading a phase record", error)),
        };
        let usage = usage
            .map(|text| serde_json::from_str::<Usage>(&text))
            .transpose()
            .map_err(|error| StoreError::Io {
                context: format!("reading the record of phase {run}/{phase}"),
                source: io::Error::new(io::ErrorKind::InvalidData, error),
            })?;
        Ok(Some(PhaseRecord {
            usage,
            failure,
            failure_evidence,
            report,
        }))
    }

    /// The number of the last event, or 0 when the log is empty.
    pub fn last_seq(&self) -> Result<u64, StoreError> {
        last_seq(&self.connect()?)
    }

    /// Writes the events with `seq` above `after` to `out`, one JSON line each, and returns how many. A write that
    /// fails (a full disk, a closed pipe) is a [`StoreError::Io`] that carries the writer's own error, and nothing more
    /// is written after it.
    pub fn write_events_since(
        &self,
        after: u64,
        out: &mut dyn io::Write,
    ) -> Result<usize, StoreError> {
        let lines = lines_since(&self.connect()?, after)?;
        let fail = |source| StoreError::Io {
            context: "writing the event log".to_string(),
            source,
        };
        for (_, line) in &lines {
            out.write_all(format!("{line}\n").as_bytes())
                .map_err(fail)?;
        }
        out.flush().map_err(fail)?;
        Ok(lines.len())
    }

    /// A connection for one call. Opened without `CREATE`: the file was made by [`Store::open`], and a call that finds
    /// it gone is an error and not a second, empty store.
    pub(crate) fn connect(&self) -> Result<Connection, StoreError> {
        let conn = Connection::open_with_flags(
            self.db_path(),
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| sql_error("opening the store", e))?;
        conn.busy_timeout(BUSY_TIMEOUT)
            .map_err(|e| sql_error("opening the store", e))?;
        Ok(conn)
    }
}

/// Why [`prepare`] did not give a usable database.
enum Unusable {
    /// SQLite says the file is not a database or is damaged.
    Unreadable(String),
    Failed(StoreError),
}

/// Opens `path` (making it when it is not there), checks that it can be read, puts it in WAL mode and runs the
/// migrations that are due. The connection is closed on return.
fn prepare(path: &Path) -> Result<(), Unusable> {
    let judge = |context: &str, error: rusqlite::Error| match error {
        rusqlite::Error::SqliteFailure(ref failure, _)
            if matches!(
                failure.code,
                ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt
            ) =>
        {
            Unusable::Unreadable(error.to_string())
        }
        other => Unusable::Failed(sql_error(context, other)),
    };
    let mut conn = Connection::open(path).map_err(|e| judge("opening the store", e))?;
    conn.busy_timeout(BUSY_TIMEOUT)
        .map_err(|e| judge("opening the store", e))?;
    let check: String = conn
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(|e| judge("checking the store", e))?;
    if check != "ok" {
        return Err(Unusable::Unreadable(check));
    }
    let mode: String = conn
        .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
        .map_err(|e| judge("switching the store to WAL", e))?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(Unusable::Failed(StoreError::Io {
            context: "switching the store to WAL".to_string(),
            source: io::Error::other(format!("the journal mode is {mode}")),
        }));
    }
    migrate(&mut conn, &MIGRATIONS).map_err(Unusable::Failed)?;
    Ok(())
}

/// Runs the `migrations` above the store's `user_version`, in order, each in one transaction that also sets the
/// version, and returns how many ran. A store above the newest migration is [`StoreError::TooNew`]. The version is read
/// again inside the transaction, so a second process that opens at the same moment does not run a migration twice.
fn migrate(conn: &mut Connection, migrations: &[Migration]) -> Result<usize, StoreError> {
    let version = |conn: &Connection| -> Result<u32, StoreError> {
        conn.query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|e| sql_error("reading the store's version", e))
    };
    let found = version(conn)?;
    let known = migrations.last().map_or(0, |m| m.version);
    if found > known {
        return Err(StoreError::TooNew { found, known });
    }
    let mut ran = 0;
    for migration in migrations.iter().filter(|m| m.version > found) {
        let context = format!(
            "running migration {} ({})",
            migration.version, migration.name
        );
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| sql_error(&context, e))?;
        if version(&tx)? >= migration.version {
            continue;
        }
        tx.execute_batch(migration.sql)
            .map_err(|e| sql_error(&context, e))?;
        tx.pragma_update(None, "user_version", migration.version)
            .map_err(|e| sql_error(&context, e))?;
        tx.commit().map_err(|e| sql_error(&context, e))?;
        ran += 1;
    }
    Ok(ran)
}

/// The insert of [`Store::append_event`]: one statement that takes the number only if it is the next.
fn insert_event(conn: &Connection, event: &Event) -> Result<(), StoreError> {
    let line = serde_json::to_string(event).map_err(|error| StoreError::Io {
        context: "writing an event".to_string(),
        source: io::Error::new(io::ErrorKind::InvalidData, error),
    })?;
    // A number SQLite cannot hold is above any number the log has.
    let (Ok(seq), Ok(wall_ms)) = (i64::try_from(event.seq), i64::try_from(event.wall_ms)) else {
        return Err(StoreError::OutOfOrder {
            expected: last_seq(conn)? + 1,
            found: event.seq,
        });
    };
    let inserted = conn
        .execute(
            "INSERT INTO events (seq, wall_ms, line)
             SELECT ?1, ?2, ?3 WHERE ?1 = (SELECT COALESCE(MAX(seq), 0) + 1 FROM events)",
            params![seq, wall_ms, line],
        )
        .map_err(|e| sql_error("writing an event", e))?;
    if inserted == 0 {
        return Err(StoreError::OutOfOrder {
            expected: last_seq(conn)? + 1,
            found: event.seq,
        });
    }
    Ok(())
}

fn last_seq(conn: &Connection) -> Result<u64, StoreError> {
    conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM events", [], |row| {
        row.get::<_, i64>(0)
    })
    .map(|seq| seq as u64)
    .map_err(|e| sql_error("reading the last event number", e))
}

/// The stored `(seq, line)` pairs above `after`, in order.
fn lines_since(conn: &Connection, after: u64) -> Result<Vec<(u64, String)>, StoreError> {
    let Ok(after) = i64::try_from(after) else {
        return Ok(Vec::new());
    };
    let context = "reading the event log";
    let mut statement = conn
        .prepare("SELECT seq, line FROM events WHERE seq > ?1 ORDER BY seq")
        .map_err(|e| sql_error(context, e))?;
    let rows = statement
        .query_map([after], |row| {
            Ok((row.get::<_, i64>(0)? as u64, row.get::<_, String>(1)?))
        })
        .map_err(|e| sql_error(context, e))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| sql_error(context, e))
}

/// A SQLite error as a [`StoreError::Io`]. A full database (`SQLITE_FULL`) is [`io::ErrorKind::StorageFull`], so a
/// caller handles a full disk the same whether it came from a writer or from SQLite.
pub(crate) fn sql_error(context: &str, error: rusqlite::Error) -> StoreError {
    let full = matches!(
        error,
        rusqlite::Error::SqliteFailure(ref failure, _) if failure.code == ErrorCode::DiskFull
    );
    let source = if full {
        io::Error::new(io::ErrorKind::StorageFull, error)
    } else {
        io::Error::other(error)
    };
    StoreError::Io {
        context: context.to_string(),
        source,
    }
}

/// Moves `path` aside, to a name beside it that holds the time and the reason it was moved, and returns that name.
/// Nothing is deleted or overwritten, and the move is reported to the caller so that it reaches the log and the
/// Queue. The name is `<file>.unreadable-<wall ms>-<reason>`, with `-2`, `-3` and so on added when an earlier move
/// already took it.
pub fn quarantine(path: &Path, reason: &str) -> Result<PathBuf, StoreError> {
    let wall_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    quarantine_at(path, reason, wall_ms)
}

/// [`quarantine`] at a chosen time, so a test can make two moves collide.
fn quarantine_at(path: &Path, reason: &str, wall_ms: u64) -> Result<PathBuf, StoreError> {
    let io_error = |source| StoreError::Io {
        context: format!("moving {} aside", path.display()),
        source,
    };
    let Some(name) = path.file_name() else {
        return Err(io_error(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the path has no file name",
        )));
    };
    let mut base = name.to_os_string();
    base.push(format!(".unreadable-{wall_ms}-{}", reason_slug(reason)));
    for attempt in 1..=QUARANTINE_NAMES {
        let mut candidate = base.clone();
        if attempt > 1 {
            candidate.push(format!("-{attempt}"));
        }
        let target = path.with_file_name(candidate);
        match move_without_replacing(path, &target) {
            Ok(()) => return Ok(target),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(io_error(error)),
        }
    }
    Err(io_error(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "every name tried was taken",
    )))
}

/// A hard link to `to`, then the removal of `from`: the link fails when `to` exists, where a rename would replace it,
/// and the file's bytes are never without a name.
fn move_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)?;
    fs::remove_file(from)
}

/// The reason as it goes into a file name: lower-case letters and digits, one `-` between runs of anything else,
/// at most 32 characters.
fn reason_slug(reason: &str) -> String {
    let mut slug = String::new();
    for c in reason.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.truncate(32);
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "unknown".to_string()
    } else {
        slug.to_string()
    }
}

/// [`quarantine`] for the database, which takes its WAL files with it: a fresh database beside an old WAL could replay
/// it. They get the moved name with their own suffix, which is the name SQLite looks for if the file is opened later.
/// A WAL file SQLite removed while it failed to open the database is moved from its [`keep_side_files`] name.
fn quarantine_database(path: &Path, reason: &str) -> Result<PathBuf, StoreError> {
    let moved_to = quarantine(path, reason)?;
    for suffix in SIDE_FILES {
        let original = with_suffix(path, suffix);
        let keep = with_suffix(path, &format!("{suffix}{KEEP}"));
        let source = if original.exists() { &original } else { &keep };
        if source.exists() {
            move_without_replacing(source, &with_suffix(&moved_to, suffix))
                .map_err(|source_error| io_context(source, source_error))?;
        }
        // The file just moved had two names. Removing this one deletes no bytes.
        if keep.exists() {
            fs::remove_file(&keep).map_err(|source_error| io_context(&keep, source_error))?;
        }
    }
    Ok(moved_to)
}

/// SQLite deletes the WAL file of a database it cannot read, and a WAL holds writes the database file does not yet.
/// So before the open the WAL file gets a second name (a hard link, no copy), and [`quarantine_database`] moves from
/// it when the open fails. A name left by an open that died is kept as it is. The shared-memory file is only an index
/// that SQLite rewrites in place, so it is moved when it is still there and not kept.
///
/// The link is tried, not checked first: another connection to the database (the daemon's, while a test reads the
/// store) can close between a check and the link, and SQLite then deletes the WAL. A WAL that is not there has
/// nothing to keep.
fn keep_side_files(db: &Path) -> Result<(), StoreError> {
    let original = with_suffix(db, WAL);
    let keep = with_suffix(db, &format!("{WAL}{KEEP}"));
    match fs::hard_link(&original, &keep) {
        Ok(()) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::AlreadyExists
            ) =>
        {
            Ok(())
        }
        Err(source) => Err(io_context(&keep, source)),
    }
}

/// Removes the second names of [`keep_side_files`] once the open is over and the database is usable. A name that is
/// already gone was released by another open of the same store.
fn release_side_files(db: &Path) -> Result<(), StoreError> {
    let keep = with_suffix(db, &format!("{WAL}{KEEP}"));
    match fs::remove_file(&keep) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(io_context(&keep, source)),
    }
}

fn io_context(path: &Path, source: io::Error) -> StoreError {
    StoreError::Io {
        context: format!("moving {} aside", path.display()),
        source,
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name: OsString = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch_store::Removal;
    use collide_core::change::{Actor, ActorKind};
    use collide_core::events::{BudgetScope, EventBody, StepKind};
    use collide_core::hook::HookExperiment;
    use collide_core::non_empty::NonEmpty;
    use collide_core::state::{PauseCause, RunState};
    use rusqlite::{Connection, OpenFlags};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    /// ENOSPC is 28 on macOS and on Linux; Windows says ERROR_DISK_FULL.
    const ENOSPC: i32 = if cfg!(windows) { 112 } else { 28 };

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    /// A folder made for one test, in the system's temp folder. `Drop` removes the files in it by their own paths and
    /// then the folder (never a recursive delete).
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> TempDir {
            let n = COUNTER.fetch_add(1, Ordering::SeqCst);
            let dir =
                std::env::temp_dir().join(format!("collide-store-{}-{n}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }

        fn path(&self) -> &Path {
            &self.0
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

    fn actor(kind: ActorKind) -> Actor {
        Actor {
            kind,
            run: None,
            phase: None,
        }
    }

    fn event(seq: u64, wall_ms: u64) -> Event {
        Event {
            seq,
            wall_ms,
            actor: actor(ActorKind::Workflow),
            experiment: None,
            body: EventBody::BudgetExceeded {
                run: format!("r-{seq}"),
                scope: BudgetScope::Run,
            },
        }
    }

    fn raw(store: &Store) -> Connection {
        Connection::open_with_flags(store.db_path(), OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap()
    }

    fn user_version(conn: &Connection) -> u32 {
        conn.query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap()
    }

    fn table_exists(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |row| row.get::<_, u32>(0),
        )
        .unwrap()
            == 1
    }

    /// A database file at `version`: the first `version` migrations applied by hand, as an older build would have left it.
    fn store_at_version(dir: &Path, version: usize) {
        let conn = Connection::open(dir.join(DB_FILE)).unwrap();
        for migration in &MIGRATIONS[..version] {
            conn.execute_batch(migration.sql).unwrap();
            conn.pragma_update(None, "user_version", migration.version)
                .unwrap();
        }
    }

    fn known_version() -> u32 {
        MIGRATIONS.last().map_or(0, |m| m.version)
    }

    fn transition(seq: u64, run: &str, to: RunState) -> Event {
        Event {
            seq,
            wall_ms: 1000 + seq,
            actor: actor(ActorKind::Workflow),
            experiment: None,
            body: EventBody::RunTransition {
                run: run.to_string(),
                from: None,
                to,
            },
        }
    }

    // ---- shape ----------------------------------------------------------------------------------------------

    #[test]
    fn migrations_are_numbered_from_one_without_a_gap() {
        for (index, migration) in MIGRATIONS.iter().enumerate() {
            assert_eq!(migration.version as usize, index + 1, "{}", migration.name);
        }
    }

    #[test]
    fn a_quarantine_error_names_where_the_store_went() {
        let error = StoreError::Quarantined {
            moved_to: PathBuf::from("/x/store.db.unreadable-1"),
            reason: "not a database".to_string(),
        }
        .to_string();
        assert!(error.contains("/x/store.db.unreadable-1") && error.contains("not a database"));
    }

    #[test]
    fn a_store_from_a_newer_build_is_described_by_both_versions() {
        let error = StoreError::TooNew { found: 4, known: 2 }.to_string();
        assert!(error.contains('4') && error.contains('2'), "{error}");
    }

    #[test]
    fn an_out_of_order_event_is_described_by_both_numbers() {
        let error = StoreError::OutOfOrder {
            expected: 3,
            found: 7,
        }
        .to_string();
        assert!(error.contains('3') && error.contains('7'), "{error}");
    }

    // ---- open and migrate -----------------------------------------------------------------------------------

    #[test]
    fn a_new_store_migrates_to_the_current_version() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(user_version(&raw(&store)), known_version());
    }

    #[test]
    fn opening_makes_the_folder_when_it_is_not_there() {
        let dir = TempDir::new();
        let inner = dir.path().join("daemon");
        let store = Store::open(&inner).unwrap();
        assert!(store.db_path().exists());
        let _ = fs::remove_file(store.db_path());
        for suffix in ["-wal", "-shm"] {
            let mut side = store.db_path().into_os_string();
            side.push(suffix);
            let _ = fs::remove_file(PathBuf::from(side));
        }
        let _ = fs::remove_dir(&inner);
    }

    #[test]
    fn the_store_is_in_wal_mode() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let mode: String = raw(&store)
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn opening_again_runs_no_migration() {
        let dir = TempDir::new();
        let first = Store::open(dir.path()).unwrap();
        let mut conn = raw(&first);
        assert_eq!(migrate(&mut conn, &MIGRATIONS).unwrap(), 0);
        drop(conn);
        let second = Store::open(dir.path()).unwrap();
        assert_eq!(user_version(&raw(&second)), known_version());
    }

    #[test]
    fn opening_again_keeps_what_was_written() {
        let dir = TempDir::new();
        Store::open(dir.path())
            .unwrap()
            .append_event(&event(1, 10))
            .unwrap();
        let again = Store::open(dir.path()).unwrap();
        assert_eq!(again.events_since(0).unwrap(), vec![event(1, 10)]);
    }

    #[test]
    fn a_store_at_version_ten_gains_the_task_file_column_and_keeps_its_runs() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 10);
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        conn.execute(
            "INSERT INTO runs (run, state, live, opened_seq, started_ms) VALUES ('r', '{}', 1, 1, 5)",
            [],
        )
        .unwrap();
        drop(conn);
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(user_version(&raw(&store)), known_version());
        assert_eq!(
            MIGRATIONS.get(10).map(|migration| migration.name),
            Some("run_task_file")
        );
        let row: Option<String> = raw(&store)
            .query_row("SELECT task_file FROM runs WHERE run = 'r'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(row, None, "a run from before has no task file");
    }

    #[test]
    fn a_store_at_version_eleven_gains_phase_heads_and_keeps_its_runs() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 11);
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        conn.execute(
            "INSERT INTO runs (run, state, live, opened_seq, started_ms)
             VALUES ('r', '{\"state\":\"stopped\"}', 0, 1, 5)",
            [],
        )
        .unwrap();
        drop(conn);
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(user_version(&raw(&store)), known_version());
        assert_eq!(
            MIGRATIONS.get(11).map(|migration| migration.name),
            Some("phase_heads")
        );
        assert!(store.run("r").unwrap().is_some(), "the old run is read");
        assert_eq!(
            store.phase_heads("r").unwrap(),
            Vec::new(),
            "it has no heads"
        );
    }

    #[test]
    fn a_store_from_each_older_version_migrates_forward() {
        for older in 0..MIGRATIONS.len() {
            let dir = TempDir::new();
            store_at_version(dir.path(), older);
            let store = Store::open(dir.path()).unwrap();
            let conn = raw(&store);
            assert_eq!(user_version(&conn), known_version(), "from version {older}");
            assert!(table_exists(&conn, "events"), "from version {older}");
        }
    }

    fn usage(output: u64) -> Usage {
        Usage {
            scope: collide_core::agent::UsageScope::Turn,
            input: Some(10),
            output: Some(output),
            cache_read: None,
            cache_write: None,
            cache_write_1h: None,
            cache_write_5m: None,
            thought: None,
            context_used: None,
            context_size: None,
            cost: None,
            model_time_ms: None,
            first_answer_ms: None,
            model: None,
            quality: collide_core::agent::UsageQuality::Exact,
        }
    }

    #[test]
    fn a_phase_record_is_written_replaced_and_read_back() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(store.phase_record("r", "p").unwrap(), None);
        let first = PhaseRecord {
            usage: Some(usage(5)),
            failure: None,
            failure_evidence: None,
            report: None,
        };
        store.set_phase_record("r", "p", &first).unwrap();
        assert_eq!(store.phase_record("r", "p").unwrap(), Some(first));
        let last = PhaseRecord {
            usage: Some(usage(9)),
            failure: Some("no_result".to_string()),
            failure_evidence: Some("the end of stderr".to_string()),
            report: Some("done".to_string()),
        };
        store.set_phase_record("r", "p", &last).unwrap();
        assert_eq!(store.phase_record("r", "p").unwrap(), Some(last));
        assert_eq!(store.phase_record("r", "other").unwrap(), None);
    }

    #[test]
    fn a_phase_record_without_evidence_reads_back_without_it() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let record = PhaseRecord {
            failure: Some("no_result".to_string()),
            ..PhaseRecord::default()
        };
        store.set_phase_record("r", "p", &record).unwrap();
        assert_eq!(store.phase_record("r", "p").unwrap(), Some(record));
    }

    #[test]
    fn a_store_at_version_six_gains_the_failure_evidence_column_and_keeps_its_records() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 6);
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        conn.execute(
            "INSERT INTO phase_records (run, phase, usage, failure, report) VALUES ('r', 'p', NULL, 'empty_turn', 'x')",
            [],
        )
        .unwrap();
        drop(conn);
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(user_version(&raw(&store)), known_version());
        assert_eq!(
            MIGRATIONS.get(6).map(|migration| migration.name),
            Some("phase_record_failure_evidence")
        );
        let old = store.phase_record("r", "p").unwrap().unwrap();
        assert_eq!(old.failure.as_deref(), Some("empty_turn"));
        assert_eq!(old.failure_evidence, None, "a record from before has none");
        let record = PhaseRecord {
            failure: Some("empty_turn".to_string()),
            failure_evidence: Some("model not found".to_string()),
            ..PhaseRecord::default()
        };
        store.set_phase_record("r", "p", &record).unwrap();
        assert_eq!(store.phase_record("r", "p").unwrap(), Some(record));
    }

    #[test]
    fn a_store_at_version_nine_gains_the_corpus_tables_and_keeps_what_it_held() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 9);
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        conn.execute(
            "INSERT INTO queue_items (id, run, json, payload) VALUES ('q-1', NULL, '{}', 'p')",
            [],
        )
        .unwrap();
        drop(conn);
        let store = Store::open(dir.path()).unwrap();
        let conn = raw(&store);
        assert_eq!(user_version(&conn), known_version());
        assert_eq!(
            MIGRATIONS.get(9).map(|migration| migration.name),
            Some("corpus_cache")
        );
        assert!(table_exists(&conn, "corpus_tasks"));
        assert!(table_exists(&conn, "corpus_invalid"));
        assert!(table_exists(&conn, "corpus_sources"));
        assert_eq!(store.queue_payload("q-1").unwrap().as_deref(), Some("p"));
    }

    fn warning(phase: &str, files: &[&str]) -> RunWarning {
        RunWarning {
            kind: collide_core::owner::RunWarningKind::InstructionFilesChanged,
            phase: phase.to_string(),
            files: files.iter().map(|file| file.to_string()).collect(),
        }
    }

    #[test]
    fn a_store_at_version_seven_gains_the_run_warnings_table_and_every_run_has_an_empty_list() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 7);
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        conn.execute(
            "INSERT INTO phase_records (run, phase, usage, failure, report) VALUES ('r', 'p', NULL, NULL, 'x')",
            [],
        )
        .unwrap();
        drop(conn);
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(user_version(&raw(&store)), known_version());
        assert_eq!(
            MIGRATIONS.get(7).map(|migration| migration.name),
            Some("run_warnings")
        );
        assert!(table_exists(&raw(&store), "run_warnings"));
        assert_eq!(store.run_warnings("r").unwrap(), Vec::new());
        assert_eq!(
            store
                .phase_record("r", "p")
                .unwrap()
                .unwrap()
                .report
                .as_deref(),
            Some("x"),
            "what the old store held is kept"
        );
    }

    #[test]
    fn a_runs_warnings_are_read_back_oldest_first_and_only_that_runs() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let first = warning("build", &["CLAUDE.md"]);
        let second = warning("review", &["sub/CLAUDE.md", ".claude/skills/a/SKILL.md"]);
        store.add_run_warning("r", &first).unwrap();
        store
            .add_run_warning("other", &warning("build", &["x/CLAUDE.md"]))
            .unwrap();
        store.add_run_warning("r", &second).unwrap();
        assert_eq!(store.run_warnings("r").unwrap(), vec![first, second]);
        assert_eq!(store.run_warnings("none").unwrap(), Vec::new());
    }

    #[test]
    fn a_runs_warnings_are_there_when_the_store_is_opened_again() {
        let dir = TempDir::new();
        let kept = warning("build", &["CLAUDE.md"]);
        Store::open(dir.path())
            .unwrap()
            .add_run_warning("r", &kept)
            .unwrap();
        assert_eq!(
            Store::open(dir.path()).unwrap().run_warnings("r").unwrap(),
            vec![kept]
        );
    }

    #[test]
    fn a_store_at_version_one_gains_the_phase_record_table() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 1);
        let store = Store::open(dir.path()).unwrap();
        assert!(table_exists(&raw(&store), "phase_records"));
        assert_eq!(user_version(&raw(&store)), known_version());
    }

    #[test]
    fn a_store_at_version_four_gains_the_board_and_scratch_task_tables() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 4);
        let store = Store::open(dir.path()).unwrap();
        assert!(table_exists(&raw(&store), "boards"));
        assert!(table_exists(&raw(&store), "scratch_tasks"));
        assert_eq!(user_version(&raw(&store)), known_version());
    }

    /// A store as an older build left it (version 12), with boards that have no name of their own, each with a task.
    fn store_of_numbered_boards(dir: &Path, roots: &[&str]) {
        store_at_version(dir, 12);
        let conn = Connection::open(dir.join(DB_FILE)).unwrap();
        for (index, root) in roots.iter().enumerate() {
            conn.execute("INSERT INTO boards (root) VALUES (?1)", [root])
                .unwrap();
            conn.execute(
                "INSERT INTO scratch_tasks (board, num, title, prompt, status, version)
                 VALUES (?1, 1, 'Old', 'Old', 'ready', 1)",
                [index as i64 + 1],
            )
            .unwrap();
        }
    }

    #[test]
    fn a_merged_and_a_discarded_run_are_read_from_the_outcomes_actor() {
        use collide_core::events::{StepKind, StepResult};
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        for (seq, run, kind) in [(1, "a", StepKind::Integrate), (2, "b", StepKind::Discard)] {
            let mut outcome = event(seq, 1_000 + seq);
            outcome.actor.run = Some(run.to_string());
            outcome.body = EventBody::StepOutcome {
                step: "collide/step".to_string(),
                kind,
                result: StepResult::Succeeded,
                detail: String::new(),
            };
            store.append_event(&outcome).unwrap();
        }
        let only = |run: &str, at| std::collections::HashMap::from([(run.to_string(), at)]);
        assert_eq!(store.merged_runs().unwrap(), only("a", 1_001));
        assert_eq!(store.discarded_runs().unwrap(), only("b", 1_002));
    }

    #[test]
    fn a_turn_takes_its_model_from_the_step_rows_without_adding_their_tokens() {
        use collide_core::agent::{AgentEvent, Usage, UsageQuality, UsageScope};
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let usage = |scope, input, model: Option<&str>| AgentEvent::Usage {
            usage: Usage {
                scope,
                input: Some(input),
                output: None,
                cache_read: None,
                cache_write: None,
                cache_write_1h: None,
                cache_write_5m: None,
                thought: None,
                context_used: None,
                context_size: None,
                cost: None,
                model_time_ms: None,
                first_answer_ms: None,
                model: model.map(Into::into),
                quality: UsageQuality::Exact,
            },
        };
        let step = usage(UsageScope::Step, 5, Some("model-a"));
        let turn = usage(UsageScope::Turn, 7, None);
        store
            .record_agent_events("run", "build", &[(1, &step), (2, &turn)])
            .unwrap();
        let points = store.usage_points("run").unwrap();
        assert_eq!(points.len(), 1);
        assert_eq!(
            (points[0].model.as_deref(), points[0].tokens),
            (Some("model-a"), Some(7))
        );
    }

    #[test]
    fn a_reported_limit_is_kept_latest_per_window_until_it_resets() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let limit = |used: f64| collide_core::agent::AgentEvent::Other {
            raw_type: "rate_limit_event".to_string(),
            raw: Some(serde_json::json!({"limit": {
                "agent": "Claude", "window": "five_hour", "used": used, "resets_ms": 100
            }})),
        };
        store
            .record_agent_events("run", "build", &[(1, &limit(0.2)), (2, &limit(0.7))])
            .unwrap();
        let kept = store.agent_limits(50).unwrap();
        assert_eq!((kept.len(), kept[0].used, kept[0].wall_ms), (1, 0.7, 2));
        assert!(store.agent_limits(100).unwrap().is_empty());
        assert!(store.merged_runs().unwrap().is_empty());
    }

    #[test]
    fn a_board_from_before_names_were_stored_keeps_its_numbered_name_and_its_tasks() {
        let dir = TempDir::new();
        store_of_numbered_boards(dir.path(), &["/old/one", "/old/two"]);

        let store = Store::open(dir.path()).unwrap();

        let names: Vec<String> = store.boards().unwrap().into_iter().map(|b| b.id).collect();
        assert_eq!(names, ["board-1", "board-2"]);
        assert_eq!(store.open_board("/old/two", &|_| false).unwrap(), "board-2");
        assert_eq!(
            store.scratch_task("board-2", 1).unwrap().unwrap().title,
            "Old"
        );
        assert_eq!(
            store.board_root("board-1").unwrap().as_deref(),
            Some("/old/one")
        );
        assert_eq!(store.root_commits("board-1").unwrap(), None);
    }

    #[test]
    fn a_new_board_beside_numbered_ones_is_never_a_number_and_numbered_boards_keep_working() {
        let dir = TempDir::new();
        store_of_numbered_boards(dir.path(), &["/old/one"]);
        let store = Store::open(dir.path()).unwrap();

        let new = store.open_board("/new", &|_| false).unwrap();
        store.add_scratch_task(&new, "New", "New", "ready").unwrap();
        store
            .add_scratch_task("board-1", "More", "More", "ready")
            .unwrap();

        assert!(
            new.strip_prefix("board-")
                .unwrap()
                .chars()
                .all(|c| c.is_ascii_lowercase())
        );
        assert_eq!(store.scratch_tasks("board-1").unwrap().len(), 2);
        assert_eq!(store.scratch_tasks(&new).unwrap().len(), 1);
    }

    #[test]
    fn a_boards_root_commits_are_recorded_once_and_never_replaced() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let board = store.open_board("/a", &|_| false).unwrap();
        let one = vec!["1111".to_string()];
        let two = vec!["2222".to_string(), "3333".to_string()];

        assert!(!store.record_root_commits(&board, &[]).unwrap());
        assert_eq!(store.root_commits(&board).unwrap(), None);
        assert!(store.record_root_commits(&board, &one).unwrap());
        assert!(!store.record_root_commits(&board, &two).unwrap());
        assert_eq!(store.root_commits(&board).unwrap(), Some(one));
        assert_eq!(
            store.boards().unwrap()[0]
                .root_commits
                .as_ref()
                .map(Vec::len),
            Some(1)
        );
    }

    #[test]
    fn a_store_at_version_thirteen_gains_the_last_opened_time_and_its_boards_have_none() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 13);
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        conn.execute(
            "INSERT INTO boards (root, name) VALUES ('/old/one', 'board-aaaaaa')",
            [],
        )
        .unwrap();
        drop(conn);

        let store = Store::open(dir.path()).unwrap();

        assert_eq!(user_version(&raw(&store)), known_version());
        assert_eq!(
            MIGRATIONS.get(13).map(|migration| migration.name),
            Some("board_last_opened")
        );
        let boards = store.boards().unwrap();
        assert_eq!(boards.len(), 1);
        assert_eq!(
            boards[0].last_opened_ms, None,
            "a board from before has no time"
        );
    }

    #[test]
    fn a_store_at_version_fourteen_gains_the_removed_time_and_its_boards_are_all_listed() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 14);
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        conn.execute(
            "INSERT INTO boards (root, name) VALUES ('/old/one', 'board-aaaaaa')",
            [],
        )
        .unwrap();
        drop(conn);

        let store = Store::open(dir.path()).unwrap();

        assert_eq!(user_version(&raw(&store)), known_version());
        assert_eq!(
            MIGRATIONS.get(14).map(|migration| migration.name),
            Some("board_removed")
        );
        assert_eq!(store.boards().unwrap().len(), 1);
    }

    #[test]
    fn a_removed_board_leaves_boards_and_opening_its_root_brings_back_the_same_name() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let one = store.open_board("/one", &|_| false).unwrap();
        let two = store.open_board("/two", &|_| false).unwrap();
        store
            .add_scratch_task(&one, "Keep", "Keep", "ready")
            .unwrap();

        assert_eq!(store.remove_board(&one, 5_000).unwrap(), Removal::Removed);

        let listed: Vec<String> = store.boards().unwrap().into_iter().map(|b| b.id).collect();
        assert_eq!(listed, std::slice::from_ref(&two));
        assert_eq!(
            store.board_root(&one).unwrap(),
            None,
            "unknown while removed"
        );
        assert_eq!(store.removed_board_at("/one").unwrap(), Some(one.clone()));
        assert_eq!(
            store.scratch_tasks(&one).unwrap().len(),
            1,
            "its tasks are kept"
        );
        assert_eq!(store.open_board("/one", &|_| false).unwrap(), one);
        assert_eq!(store.boards().unwrap().len(), 2);
        assert_eq!(store.removed_board_at("/one").unwrap(), None);
    }

    #[test]
    fn removing_says_whether_the_board_was_unknown_or_already_removed() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let one = store.open_board("/one", &|_| false).unwrap();

        assert_eq!(
            store.remove_board("board-nope", 1).unwrap(),
            Removal::Unknown
        );
        assert_eq!(store.remove_board(&one, 1).unwrap(), Removal::Removed);
        assert_eq!(
            store.remove_board(&one, 2).unwrap(),
            Removal::AlreadyRemoved
        );
    }

    #[test]
    fn a_removed_boards_name_is_never_given_to_a_new_board() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let one = store.open_board("/one", &|_| false).unwrap();
        store.remove_board(&one, 1).unwrap();
        let letters = one.trim_start_matches("board-").to_string();
        let mut next = vec!["bbbbbb".to_string(), letters];
        let two = store
            .open_board_with("/two", &|_| false, &mut || next.pop().unwrap())
            .unwrap();

        assert_eq!(two, "board-bbbbbb", "the removed board's name was skipped");
    }

    #[test]
    fn a_marked_board_has_the_time_and_an_unmarked_one_has_none() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let one = store.open_board("/one", &|_| false).unwrap();
        let two = store.open_board("/two", &|_| false).unwrap();

        assert_eq!(store.mark_board_opened(&two, 5_000).unwrap(), Some(5_000));

        let times: Vec<Option<u64>> = store
            .boards()
            .unwrap()
            .iter()
            .map(|b| b.last_opened_ms)
            .collect();
        assert_eq!(times, [None, Some(5_000)], "{one} is unmarked");
    }

    #[test]
    fn the_board_marked_last_has_the_latest_time_when_the_clock_stands_still_or_goes_back() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let one = store.open_board("/one", &|_| false).unwrap();
        let two = store.open_board("/two", &|_| false).unwrap();
        let latest = |store: &Store| {
            store
                .boards()
                .unwrap()
                .into_iter()
                .max_by_key(|b| b.last_opened_ms)
                .unwrap()
                .id
        };

        store.mark_board_opened(&one, 7_000).unwrap();
        store.mark_board_opened(&two, 7_000).unwrap();
        assert_eq!(latest(&store), two, "the same millisecond");
        store.mark_board_opened(&one, 6_000).unwrap();
        assert_eq!(latest(&store), one, "a clock that went back");
        let times: Vec<u64> = store
            .boards()
            .unwrap()
            .iter()
            .map(|b| b.last_opened_ms.unwrap())
            .collect();
        assert_ne!(times[0], times[1], "no two boards share a time");
    }

    #[test]
    fn marking_a_board_the_store_does_not_have_changes_nothing() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let one = store.open_board("/one", &|_| false).unwrap();

        assert_eq!(store.mark_board_opened("board-nope", 9_000).unwrap(), None);

        assert_eq!(store.boards().unwrap()[0].last_opened_ms, None, "{one}");
    }

    #[test]
    fn a_moved_board_keeps_its_name_and_its_tasks_and_the_old_root_opens_a_new_board() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let board = store.open_board("/before", &|_| false).unwrap();
        store
            .add_scratch_task(&board, "Keep", "Keep", "ready")
            .unwrap();

        assert!(store.move_board(&board, "/after").unwrap());
        assert!(!store.move_board("board-nope", "/elsewhere").unwrap());

        assert_eq!(store.open_board("/after", &|_| false).unwrap(), board);
        assert_eq!(store.board_root(&board).unwrap().as_deref(), Some("/after"));
        assert_eq!(store.scratch_tasks(&board).unwrap().len(), 1);
        assert_ne!(store.open_board("/before", &|_| false).unwrap(), board);
    }

    #[test]
    fn the_first_migration_makes_the_event_table() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 1);
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        assert!(table_exists(&conn, "events"));
        assert_eq!(user_version(&conn), 1);
    }

    #[test]
    fn migrations_run_in_order_from_the_version_the_store_is_at() {
        let list = [
            Migration {
                version: 1,
                name: "a",
                sql: "CREATE TABLE a (x)",
            },
            Migration {
                version: 2,
                name: "b",
                sql: "CREATE TABLE b (x)",
            },
            Migration {
                version: 3,
                name: "c",
                sql: "CREATE TABLE c (x)",
            },
        ];
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE a (x)").unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        assert_eq!(migrate(&mut conn, &list).unwrap(), 2);
        assert_eq!(user_version(&conn), 3);
        assert!(table_exists(&conn, "b") && table_exists(&conn, "c"));
    }

    #[test]
    fn a_migration_that_fails_leaves_the_store_at_the_version_before() {
        let list = [
            Migration {
                version: 1,
                name: "a",
                sql: "CREATE TABLE a (x)",
            },
            Migration {
                version: 2,
                name: "broken",
                sql: "CREATE TABLE b (x); NOT SQL",
            },
        ];
        let mut conn = Connection::open_in_memory().unwrap();
        assert!(matches!(
            migrate(&mut conn, &list),
            Err(StoreError::Io { .. })
        ));
        assert_eq!(user_version(&conn), 1);
        assert!(!table_exists(&conn, "b"));
    }

    #[test]
    fn a_store_newer_than_the_build_is_refused_and_left_where_it_is() {
        let dir = TempDir::new();
        drop(Store::open(dir.path()).unwrap());
        let path = dir.path().join(DB_FILE);
        let newer = known_version() + 1;
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", newer)
            .unwrap();
        match Store::open(dir.path()) {
            Err(StoreError::TooNew { found, known }) => {
                assert_eq!((found, known), (newer, known_version()));
            }
            other => panic!("expected TooNew, got {other:?}"),
        }
        assert!(path.exists(), "a newer store is not moved aside");
    }

    // ---- the event log --------------------------------------------------------------------------------------

    #[test]
    fn events_come_back_in_the_order_they_were_written() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        for seq in 1..=20 {
            store.append_event(&event(seq, 1000 + seq)).unwrap();
        }
        let seqs: Vec<u64> = store
            .events_since(0)
            .unwrap()
            .iter()
            .map(|e| e.seq)
            .collect();
        assert_eq!(seqs, (1..=20).collect::<Vec<u64>>());
    }

    #[test]
    fn an_event_comes_back_with_its_actor_experiment_and_time() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let first = Event {
            seq: 1,
            wall_ms: 1_700_000_000_500,
            actor: Actor {
                kind: ActorKind::Agent,
                run: Some("r-1".to_string()),
                phase: Some("build".to_string()),
            },
            experiment: Some(HookExperiment {
                id: "e-1".to_string(),
                arm: "a".to_string(),
                dir: "/arms/a".to_string(),
            }),
            body: EventBody::StepIntent {
                step: "s-1".to_string(),
                kind: StepKind::Integrate,
                action: "merge".to_string(),
            },
        };
        // The wall clock can jump back, so a later event may carry an earlier time. It is stored as it was written.
        let second = Event {
            actor: actor(ActorKind::Person),
            ..event(2, 1_700_000_000_100)
        };
        store.append_event(&first).unwrap();
        store.append_event(&second).unwrap();
        assert_eq!(store.events_since(0).unwrap(), vec![first, second]);
    }

    #[test]
    fn events_since_returns_only_the_events_after_the_number() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        for seq in 1..=5 {
            store.append_event(&event(seq, seq)).unwrap();
        }
        let seqs: Vec<u64> = store
            .events_since(3)
            .unwrap()
            .iter()
            .map(|e| e.seq)
            .collect();
        assert_eq!(seqs, vec![4, 5]);
        assert!(store.events_since(5).unwrap().is_empty());
        assert!(store.events_since(u64::MAX).unwrap().is_empty());
    }

    #[test]
    fn an_empty_log_has_last_number_zero() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(store.last_seq().unwrap(), 0);
        store.append_event(&event(1, 1)).unwrap();
        assert_eq!(store.last_seq().unwrap(), 1);
    }

    #[test]
    fn a_repeated_event_number_is_refused() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        store.append_event(&event(1, 1)).unwrap();
        match store.append_event(&event(1, 2)) {
            Err(StoreError::OutOfOrder { expected, found }) => {
                assert_eq!((expected, found), (2, 1))
            }
            other => panic!("expected OutOfOrder, got {other:?}"),
        }
        assert_eq!(store.events_since(0).unwrap().len(), 1);
    }

    #[test]
    fn a_gap_in_the_event_numbers_is_refused() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        store.append_event(&event(1, 1)).unwrap();
        match store.append_event(&event(3, 2)) {
            Err(StoreError::OutOfOrder { expected, found }) => {
                assert_eq!((expected, found), (2, 3))
            }
            other => panic!("expected OutOfOrder, got {other:?}"),
        }
    }

    #[test]
    fn the_first_event_is_number_one() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        assert!(matches!(
            store.append_event(&event(0, 1)),
            Err(StoreError::OutOfOrder {
                expected: 1,
                found: 0
            })
        ));
        assert!(matches!(
            store.append_event(&event(u64::MAX, 1)),
            Err(StoreError::OutOfOrder { .. })
        ));
    }

    #[test]
    fn a_line_this_build_cannot_read_is_an_error_naming_its_number() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        raw(&store)
            .execute(
                "INSERT INTO events (seq, wall_ms, line) VALUES (1, 1, '{\"event\":\"from.the.future\"}')",
                [],
            )
            .unwrap();
        match store.events_since(0) {
            Err(StoreError::Io { context, source }) => {
                assert!(context.contains('1'), "{context}");
                assert_eq!(source.kind(), io::ErrorKind::InvalidData);
            }
            other => panic!("expected Io, got {other:?}"),
        }
    }

    // ---- the log through a writer, and a full disk ----------------------------------------------------------

    /// Fails with `ENOSPC` on the write numbered `fail_on` (from 0), and keeps what the writes before it took.
    struct FullDisk {
        fail_on: usize,
        writes: usize,
        taken: Vec<u8>,
    }

    impl FullDisk {
        fn on_write(fail_on: usize) -> FullDisk {
            FullDisk {
                fail_on,
                writes: 0,
                taken: Vec::new(),
            }
        }
    }

    impl io::Write for FullDisk {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.writes == self.fail_on {
                return Err(io::Error::from_raw_os_error(ENOSPC));
            }
            self.writes += 1;
            self.taken.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn store_with_events(dir: &TempDir, count: u64) -> Store {
        let store = Store::open(dir.path()).unwrap();
        for seq in 1..=count {
            store.append_event(&event(seq, seq)).unwrap();
        }
        store
    }

    #[test]
    fn the_log_is_written_as_one_json_line_per_event() {
        let dir = TempDir::new();
        let store = store_with_events(&dir, 3);
        let mut out = Vec::new();
        assert_eq!(store.write_events_since(1, &mut out).unwrap(), 2);
        let text = String::from_utf8(out).unwrap();
        let events: Vec<Event> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(events, vec![event(2, 2), event(3, 3)]);
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn a_write_that_fails_with_enospc_is_a_store_error_whichever_write_it_is() {
        let dir = TempDir::new();
        let store = store_with_events(&dir, 3);
        for fail_on in 0..3 {
            let mut disk = FullDisk::on_write(fail_on);
            match store.write_events_since(0, &mut disk) {
                Err(StoreError::Io { source, .. }) => {
                    assert_eq!(source.raw_os_error(), Some(ENOSPC), "write {fail_on}");
                    assert_eq!(source.kind(), io::ErrorKind::StorageFull);
                }
                other => panic!("write {fail_on}: expected Io, got {other:?}"),
            }
            assert_eq!(disk.writes, fail_on, "nothing is written after the failure");
        }
    }

    #[test]
    fn a_flush_that_fails_is_a_store_error() {
        struct FlushFails;
        impl io::Write for FlushFails {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::Error::from_raw_os_error(ENOSPC))
            }
        }
        let dir = TempDir::new();
        let store = store_with_events(&dir, 1);
        assert!(matches!(
            store.write_events_since(0, &mut FlushFails),
            Err(StoreError::Io { .. })
        ));
    }

    #[test]
    fn a_database_that_is_full_is_a_store_error_and_keeps_its_events() {
        let dir = TempDir::new();
        let store = store_with_events(&dir, 1);
        let conn = raw(&store);
        // SQLite's own full disk, on demand: the file may not grow past the pages it has.
        let pages: i64 = conn
            .query_row("PRAGMA page_count", [], |row| row.get(0))
            .unwrap();
        conn.pragma_update(None, "max_page_count", pages).unwrap();
        let big = Event {
            body: EventBody::StepIntent {
                step: "s".to_string(),
                kind: StepKind::SourceOp,
                action: "x".repeat(64 * 1024),
            },
            ..event(2, 2)
        };
        match insert_event(&conn, &big) {
            Err(StoreError::Io { source, .. }) => {
                assert_eq!(source.kind(), io::ErrorKind::StorageFull);
            }
            other => panic!("expected Io, got {other:?}"),
        }
        assert_eq!(store.events_since(0).unwrap(), vec![event(1, 1)]);
    }

    // ---- quarantine -----------------------------------------------------------------------------------------

    fn write_file(path: &Path, bytes: &[u8]) {
        fs::write(path, bytes).unwrap();
    }

    fn quarantined(result: Result<Store, StoreError>) -> PathBuf {
        match result {
            Err(StoreError::Quarantined { moved_to, .. }) => moved_to,
            other => panic!("expected Quarantined, got {other:?}"),
        }
    }

    #[test]
    fn a_store_of_garbage_bytes_is_moved_aside_whole_and_a_fresh_store_opens() {
        let dir = TempDir::new();
        let garbage: Vec<u8> = (0..20_000u32).map(|n| (n * 31 % 251) as u8).collect();
        write_file(&dir.path().join(DB_FILE), &garbage);
        let moved_to = quarantined(Store::open(dir.path()));
        assert_eq!(fs::read(&moved_to).unwrap(), garbage);
        assert_eq!(moved_to.parent(), Some(dir.path()));
        let fresh = Store::open(dir.path()).unwrap();
        assert!(fresh.events_since(0).unwrap().is_empty());
        assert_eq!(fs::read(&moved_to).unwrap(), garbage, "left whole");
    }

    #[test]
    fn a_store_of_a_few_bytes_is_moved_aside() {
        let dir = TempDir::new();
        write_file(&dir.path().join(DB_FILE), b"not sqlite");
        let moved_to = quarantined(Store::open(dir.path()));
        assert_eq!(fs::read(&moved_to).unwrap(), b"not sqlite");
        assert!(Store::open(dir.path()).is_ok());
    }

    #[test]
    fn a_truncated_store_is_moved_aside_whole_and_a_fresh_store_opens() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        for seq in 1..=60 {
            let big = Event {
                body: EventBody::StepIntent {
                    step: format!("s-{seq}"),
                    kind: StepKind::RemoteWrite,
                    action: "y".repeat(2000),
                },
                ..event(seq, seq)
            };
            store.append_event(&big).unwrap();
        }
        let path = store.db_path();
        raw(&store)
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
        let mut bytes = fs::read(&path).unwrap();
        assert!(bytes.len() > 40_000, "the file holds many pages");
        bytes.truncate(bytes.len() / 2);
        drop(store);
        for suffix in ["-wal", "-shm"] {
            let mut side = path.clone().into_os_string();
            side.push(suffix);
            let _ = fs::remove_file(PathBuf::from(side));
        }
        write_file(&path, &bytes);
        let moved_to = quarantined(Store::open(dir.path()));
        assert_eq!(fs::read(&moved_to).unwrap(), bytes);
        let fresh = Store::open(dir.path()).unwrap();
        assert!(fresh.events_since(0).unwrap().is_empty());
    }

    #[test]
    fn a_database_file_cut_to_one_page_is_moved_aside() {
        let dir = TempDir::new();
        let store = store_with_events(&dir, 1);
        let path = store.db_path();
        raw(&store)
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
        drop(store);
        let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(512).unwrap();
        drop(file);
        quarantined(Store::open(dir.path()));
    }

    #[test]
    fn the_wal_files_of_an_unreadable_store_move_with_it() {
        let dir = TempDir::new();
        let path = dir.path().join(DB_FILE);
        write_file(&path, &vec![7u8; 5000]);
        write_file(&dir.path().join("store.db-wal"), b"wal bytes");
        write_file(&dir.path().join("store.db-shm"), b"shm bytes");
        let moved_to = quarantined(Store::open(dir.path()));
        // SQLite removes a WAL it cannot use while it opens the file, so the WAL is checked here and the index is not.
        assert_eq!(
            fs::read(with_suffix(&moved_to, "-wal")).unwrap(),
            b"wal bytes"
        );
        // The fresh store starts without the old WAL, so it cannot replay it.
        let fresh = Store::open(dir.path()).unwrap();
        assert!(fresh.events_since(0).unwrap().is_empty());
    }

    #[test]
    fn opening_a_store_with_a_wal_leaves_no_second_names_behind() {
        let dir = TempDir::new();
        let store = store_with_events(&dir, 3);
        // While this connection is open the WAL file stays, as it does after a crash.
        let held = raw(&store);
        held.execute_batch("BEGIN").unwrap();
        held.query_row("SELECT COUNT(*) FROM events", [], |row| {
            row.get::<_, u32>(0)
        })
        .unwrap();
        assert!(with_suffix(&store.db_path(), "-wal").exists());
        let again = Store::open(dir.path()).unwrap();
        assert_eq!(again.events_since(0).unwrap().len(), 3);
        assert!(!with_suffix(&store.db_path(), &format!("{WAL}{KEEP}")).exists());
        held.execute_batch("COMMIT").unwrap();
    }

    #[test]
    fn keeping_the_side_files_of_a_database_with_no_wal_makes_no_second_name() {
        let dir = TempDir::new();
        let path = dir.path().join(DB_FILE);
        keep_side_files(&path).unwrap();
        assert!(!with_suffix(&path, &format!("{WAL}{KEEP}")).exists());
    }

    #[test]
    fn a_second_name_left_by_an_open_that_died_is_kept_as_it_is() {
        let dir = TempDir::new();
        let path = dir.path().join(DB_FILE);
        write_file(&with_suffix(&path, WAL), b"new wal");
        write_file(&with_suffix(&path, &format!("{WAL}{KEEP}")), b"old wal");
        keep_side_files(&path).unwrap();
        assert_eq!(
            fs::read(with_suffix(&path, &format!("{WAL}{KEEP}"))).unwrap(),
            b"old wal"
        );
    }

    #[test]
    fn releasing_a_second_name_that_is_already_gone_is_not_an_error() {
        let dir = TempDir::new();
        release_side_files(&dir.path().join(DB_FILE)).unwrap();
    }

    #[test]
    fn a_second_quarantine_of_the_same_name_gets_a_different_path() {
        let dir = TempDir::new();
        let path = dir.path().join("exit.json");
        write_file(&path, b"first");
        let first = quarantine_at(&path, "not json", 1234).unwrap();
        write_file(&path, b"second");
        let second = quarantine_at(&path, "not json", 1234).unwrap();
        write_file(&path, b"third");
        let third = quarantine_at(&path, "not json", 1234).unwrap();
        assert!(first != second && second != third && first != third);
        assert_eq!(fs::read(&first).unwrap(), b"first");
        assert_eq!(fs::read(&second).unwrap(), b"second");
        assert_eq!(fs::read(&third).unwrap(), b"third");
        assert!(!path.exists());
    }

    #[test]
    fn two_unreadable_stores_in_a_row_are_both_kept() {
        let dir = TempDir::new();
        let path = dir.path().join(DB_FILE);
        write_file(&path, b"first garbage");
        let first = quarantined(Store::open(dir.path()));
        // The fresh store is made only on the next open, so garbage can be put back in its place.
        let _ = fs::remove_file(&path);
        write_file(&path, b"second garbage");
        let second = quarantined(Store::open(dir.path()));
        assert_ne!(first, second);
        assert_eq!(fs::read(&first).unwrap(), b"first garbage");
        assert_eq!(fs::read(&second).unwrap(), b"second garbage");
    }

    #[test]
    fn the_new_name_holds_the_time_and_the_reason() {
        let dir = TempDir::new();
        let path = dir.path().join("exit.json");
        write_file(&path, b"{");
        let moved = quarantine_at(&path, "Not JSON: EOF at line 1!", 1_700_000_000_123).unwrap();
        let name = moved.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(
            name,
            "exit.json.unreadable-1700000000123-not-json-eof-at-line-1"
        );
    }

    #[test]
    fn quarantining_a_file_that_is_not_there_is_an_io_error() {
        let dir = TempDir::new();
        assert!(matches!(
            quarantine(&dir.path().join("missing.json"), "gone"),
            Err(StoreError::Io { .. })
        ));
    }

    #[test]
    fn a_reason_with_nothing_to_keep_still_gives_a_name() {
        let dir = TempDir::new();
        let path = dir.path().join("a");
        write_file(&path, b"x");
        let moved = quarantine_at(&path, "???", 5).unwrap();
        assert_eq!(moved.file_name().unwrap(), "a.unreadable-5-unknown");
    }

    // ---- no lock other work waits on ------------------------------------------------------------------------

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn the_store_can_be_shared_between_threads_without_a_lock() {
        assert_send_sync::<Store>();
    }

    #[test]
    fn nothing_is_held_between_calls() {
        let dir = TempDir::new();
        let store = store_with_events(&dir, 2);
        // An exclusive transaction from another connection would wait on any lock the store kept.
        let mut conn = raw(&store);
        conn.busy_timeout(Duration::from_millis(0)).unwrap();
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Exclusive)
            .unwrap();
        tx.rollback().unwrap();
    }

    #[test]
    fn an_append_does_not_wait_for_a_reader_that_stays_open() {
        let dir = TempDir::new();
        let store = store_with_events(&dir, 1);
        // A reader inside a transaction, which it never ends while the append runs.
        let reader = raw(&store);
        reader.execute_batch("BEGIN").unwrap();
        let before: u32 = reader
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        let (done, finished) = mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                done.send(store.append_event(&event(2, 2))).unwrap();
            });
            let result = finished
                .recv_timeout(Duration::from_secs(3))
                .expect("the append waited for the reader");
            result.unwrap();
        });
        let during: u32 = reader
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .unwrap();
        assert_eq!((before, during), (1, 1), "the reader keeps its snapshot");
        reader.execute_batch("COMMIT").unwrap();
        assert_eq!(store.last_seq().unwrap(), 2);
    }

    #[test]
    fn reads_go_on_while_events_are_appended_from_another_thread() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let total = 150u64;
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for seq in 1..=total {
                    store.append_event(&event(seq, seq)).unwrap();
                }
            });
            scope.spawn(|| {
                let mut seen = 0u64;
                while seen < total {
                    for e in store.events_since(seen).unwrap() {
                        assert_eq!(e.seq, seen + 1, "events come back in order, with no gap");
                        seen = e.seq;
                    }
                }
            });
        });
        assert_eq!(store.last_seq().unwrap(), total);
    }
    // ---- the index of runs ------------------------------------------------------------------------------------

    #[test]
    fn migrating_a_store_that_has_events_gives_each_run_its_row_from_its_first_and_last_transition()
    {
        let dir = TempDir::new();
        store_at_version(dir.path(), 5);
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        let ended = RunState::Ended {
            outcome: NonEmpty::new("done").unwrap(),
        };
        let paused = RunState::Paused {
            cause: PauseCause::Disk,
        };
        let events = [
            transition(1, "a", RunState::Running {}),
            transition(2, "b", RunState::Running {}),
            event(3, 3),
            transition(4, "a", ended.clone()),
            transition(5, "b", paused.clone()),
        ];
        for event in &events {
            insert_event(&conn, event).unwrap();
        }
        drop(conn);

        let store = Store::open(dir.path()).unwrap();
        assert_eq!(store.run_state("a").unwrap(), Some(ended));
        assert_eq!(store.run_state("b").unwrap(), Some(paused));
        let a = store.run("a").unwrap().unwrap();
        assert_eq!(
            (a.opened_seq, a.started_ms, a.ended_ms),
            (1, 1001, Some(1004))
        );
        let b = store.run("b").unwrap().unwrap();
        assert_eq!((b.opened_seq, b.started_ms, b.ended_ms), (2, 1002, None));
        assert_eq!(
            (b.board, b.line, b.workflow),
            (None, String::new(), String::new())
        );
    }

    #[test]
    fn migrating_a_store_with_no_runs_leaves_the_index_empty() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 5);
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(store.run_state("a").unwrap(), None);
        assert_eq!(user_version(&raw(&store)), known_version());
    }

    #[test]
    fn a_run_transition_moves_the_row_with_the_event_and_an_event_that_is_refused_moves_nothing() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        store
            .append_event(&transition(1, "a", RunState::Running {}))
            .unwrap();
        let refused = store.append_event(&transition(5, "a", RunState::Failed {}));
        assert!(matches!(refused, Err(StoreError::OutOfOrder { .. })));
        assert_eq!(store.run_state("a").unwrap(), Some(RunState::Running {}));
        store
            .append_event(&transition(2, "a", RunState::Failed {}))
            .unwrap();
        assert_eq!(store.run_state("a").unwrap(), Some(RunState::Failed {}));
    }

    #[test]
    fn an_event_that_is_not_a_run_transition_makes_no_row() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        store.append_event(&event(1, 1)).unwrap();
        assert_eq!(store.run_state("r-1").unwrap(), None);
    }

    #[test]
    fn the_oldest_seq_is_the_first_events_and_for_an_empty_log_the_one_after_the_head() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(store.oldest_seq().unwrap(), 1);
        store.append_event(&event(1, 1)).unwrap();
        store.append_event(&event(2, 2)).unwrap();
        assert_eq!(store.oldest_seq().unwrap(), 1);
        raw(&store)
            .execute("DELETE FROM events WHERE seq = 1", [])
            .unwrap();
        assert_eq!(store.oldest_seq().unwrap(), 2);
    }

    #[test]
    fn session_seen_round_trips_and_last_write_wins() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        assert_eq!(store.session_seen("run-1").unwrap(), None);
        store.set_session_seen("run-1", 4).unwrap();
        assert_eq!(store.session_seen("run-1").unwrap(), Some(4));
        // Mark unread sets it back one turn: last write wins even when smaller.
        store.set_session_seen("run-1", 3).unwrap();
        assert_eq!(store.session_seen("run-1").unwrap(), Some(3));
        store.set_session_seen("run-2", 1).unwrap();
        let all = store.all_session_seen().unwrap();
        assert_eq!(all.get("run-1"), Some(&3));
        assert_eq!(all.get("run-2"), Some(&1));
    }

    #[test]
    fn run_questions_record_answer_and_order_newest_first() {
        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let q1 = RunQuestion {
            id: "r1-ask-a".to_string(),
            kind: RunQuestionKind::AskHuman,
            task: "plan:ts-1".to_string(),
            run: "r1".to_string(),
            phase: Some("make-1".to_string()),
            round: Some(1),
            asked_ms: 100,
            text: "First?".to_string(),
            tokens: vec!["yes".to_string(), "no".to_string()],
            answer: None,
            answered_by: None,
            answered_ms: None,
        };
        let q2 = RunQuestion {
            id: "r2-human-check-2".to_string(),
            kind: RunQuestionKind::HumanPhase,
            task: "plan:ts-1".to_string(),
            run: "r2".to_string(),
            phase: Some("check".to_string()),
            round: Some(2),
            asked_ms: 200,
            text: "Second?".to_string(),
            tokens: vec!["accept".to_string()],
            answer: None,
            answered_by: None,
            answered_ms: None,
        };
        let other = RunQuestion {
            id: "r3-ask-b".to_string(),
            kind: RunQuestionKind::AskHuman,
            task: "plan:ts-2".to_string(),
            run: "r3".to_string(),
            phase: None,
            round: None,
            asked_ms: 300,
            text: "Other?".to_string(),
            tokens: Vec::new(),
            answer: None,
            answered_by: None,
            answered_ms: None,
        };
        let seq1 = store.record_question_asked(&q1, Some("b-alpha")).unwrap();
        store.record_question_asked(&q2, Some("b-alpha")).unwrap();
        store.record_question_asked(&other, Some("b-alpha")).unwrap();
        store
            .record_question_answered("r1-ask-a", "yes", "person", 150)
            .unwrap();

        let listed = store
            .run_questions_for_tasks("b-alpha", &["plan:ts-1".to_string()])
            .unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "r2-human-check-2");
        assert_eq!(listed[0].answer, None);
        assert_eq!(listed[1].id, "r1-ask-a");
        assert_eq!(listed[1].answer.as_deref(), Some("yes"));
        assert_eq!(listed[1].answered_by.as_deref(), Some("person"));
        assert_eq!(listed[1].answered_ms, Some(150));

        // Re-asking the same id adds a new open row and preserves the answered historical row.
        let mut q1_again = q1.clone();
        q1_again.asked_ms = 250;
        q1_again.text = "First asked again?".to_string();
        let seq1_again = store
            .record_question_asked(&q1_again, Some("b-alpha"))
            .unwrap();
        assert_ne!(seq1, seq1_again);

        let relisted = store
            .run_questions_for_tasks("b-alpha", &["plan:ts-1".to_string()])
            .unwrap();
        assert_eq!(relisted.len(), 3);
        assert_eq!(relisted[0].id, "r1-ask-a");
        assert_eq!(relisted[0].text, "First asked again?");
        assert_eq!(relisted[0].answer, None);
        assert_eq!(relisted[2].id, "r1-ask-a");
        assert_eq!(relisted[2].text, "First?");
        assert_eq!(relisted[2].answer.as_deref(), Some("yes"));
        assert_eq!(relisted[2].answered_by.as_deref(), Some("person"));
        assert_eq!(relisted[2].answered_ms, Some(150));

        // Answering the captured seq updates only the earlier row even if a newer row with the same id was pushed.
        let open_seq = store.open_question_seq("r1-ask-a").unwrap().unwrap();
        assert_eq!(open_seq, seq1_again);
        let mut q1_third = q1.clone();
        q1_third.asked_ms = 275;
        q1_third.text = "Third ask with same id?".to_string();
        store
            .record_question_asked(&q1_third, Some("b-alpha"))
            .unwrap();
        store
            .record_question_answered_seq(open_seq, "no", "person", 260)
            .unwrap();

        let final_list = store
            .run_questions_for_tasks("b-alpha", &["plan:ts-1".to_string()])
            .unwrap();
        assert_eq!(final_list.len(), 4);
        assert_eq!(final_list[0].text, "Third ask with same id?");
        assert_eq!(final_list[0].answer, None);
        assert_eq!(final_list[1].text, "First asked again?");
        assert_eq!(final_list[1].answer.as_deref(), Some("no"));
        assert_eq!(final_list[1].answered_by.as_deref(), Some("person"));
        assert_eq!(final_list[1].answered_ms, Some(260));
        assert_eq!(final_list[3].text, "First?");
        assert_eq!(final_list[3].answer.as_deref(), Some("yes"));
    }

    #[test]
    fn run_questions_are_scoped_by_board_and_migration_backfills_board() {
        let dir = TempDir::new();
        store_at_version(dir.path(), 22);
        {
            let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
            conn.execute(
                "INSERT INTO runs (run, board, line, workflow, state, live, opened_seq, started_ms)
                 VALUES ('r-alpha', 'b-alpha', 'main', 'wf', '{\"state\":\"running\"}', 1, 1, 100)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO run_questions (id, kind, task, run, phase, round, asked_ms, text, tokens)
                 VALUES ('r-alpha-ask-budget', 'ask_human', 'plan:ts-1', 'r-alpha', 'make-1', 1, 120, 'Legacy budget?', '[]')",
                [],
            )
            .unwrap();
        }
        let store = Store::open(dir.path()).unwrap();
        let q_alpha = RunQuestion {
            id: "r-alpha-ask-budget".to_string(),
            kind: RunQuestionKind::AskHuman,
            task: "plan:ts-1".to_string(),
            run: "r-alpha".to_string(),
            phase: Some("make-2".to_string()),
            round: Some(2),
            asked_ms: 200,
            text: "Alpha budget again?".to_string(),
            tokens: Vec::new(),
            answer: None,
            answered_by: None,
            answered_ms: None,
        };
        let q_beta = RunQuestion {
            id: "r-beta-ask-budget".to_string(),
            kind: RunQuestionKind::AskHuman,
            task: "plan:ts-1".to_string(),
            run: "r-beta".to_string(),
            phase: Some("make-1".to_string()),
            round: Some(1),
            asked_ms: 210,
            text: "Beta budget?".to_string(),
            tokens: Vec::new(),
            answer: None,
            answered_by: None,
            answered_ms: None,
        };
        store
            .record_question_asked(&q_alpha, Some("b-alpha"))
            .unwrap();
        store
            .record_question_asked(&q_beta, Some("b-beta"))
            .unwrap();

        let alpha = store
            .run_questions_for_tasks("b-alpha", &["plan:ts-1".to_string()])
            .unwrap();
        assert_eq!(alpha.len(), 2);
        assert_eq!(alpha[0].text, "Alpha budget again?");
        assert_eq!(alpha[1].text, "Legacy budget?");

        let beta = store
            .run_questions_for_tasks("b-beta", &["plan:ts-1".to_string()])
            .unwrap();
        assert_eq!(beta.len(), 1);
        assert_eq!(beta[0].text, "Beta budget?");
    }

    #[test]
    fn asked_hosts_reads_each_host_once_with_its_latest_answer_for_that_board() {
        use collide_core::change::{Actor, ActorKind};
        use collide_core::state::RunState;

        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let mut seq = 0u64;
        let mut add = |board: &str,
                       run: &str,
                       task: Option<&str>,
                       host: &str,
                       layer: GuardLayer,
                       verdict: GuardVerdict,
                       scope: GuardScope,
                       rule: Option<&str>,
                       wall_ms: u64| {
            let conn = store.connect().unwrap();
            let state = serde_json::to_string(&RunState::Stopped {}).unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO runs (run, board, line, workflow, state, live, opened_seq, started_ms)
                 VALUES (?1, ?2, 'main', 'collide/quick', ?3, 0, ?4, ?5)",
                params![run, board, state, seq as i64, wall_ms as i64],
            )
            .unwrap();
            if let Some(task) = task {
                conn.execute(
                    "INSERT OR IGNORE INTO run_tasks (run, ord, task, status) VALUES (?1, 0, ?2, 'ready')",
                    params![run, task],
                )
                .unwrap();
            }
            drop(conn);
            seq += 1;
            let actor_kind = if layer == GuardLayer::Person {
                ActorKind::Person
            } else {
                ActorKind::Workflow
            };
            store
                .append_event(&Event {
                    seq,
                    wall_ms,
                    actor: Actor {
                        kind: actor_kind,
                        run: Some(run.into()),
                        phase: Some("build".into()),
                    },
                    experiment: None,
                    body: EventBody::GuardDecision {
                        run: run.into(),
                        phase: "build".into(),
                        tool_call_id: format!("tc-{seq}"),
                        layer,
                        verdict,
                        rule: rule.map(Into::into),
                        scope,
                        actor: actor_kind,
                        program: None,
                        host: Some(host.into()),
                    },
                })
                .unwrap();
        };

        // Board 1: pypi.org denied first, then allowed for the run later.
        add("board-1", "r-1", Some("plan:ts-1"), "PyPI.org", GuardLayer::Person, GuardVerdict::Deny, GuardScope::Once, None, 1_000);
        add("board-1", "r-2", Some("plan:ts-2"), "pypi.org", GuardLayer::Person, GuardVerdict::Allow, GuardScope::Run, None, 5_000);
        // Board 1: cdn.example allowed for the run, then revoked later.
        add("board-1", "r-2", Some("plan:ts-2"), "cdn.example", GuardLayer::Person, GuardVerdict::Allow, GuardScope::Run, None, 2_000);
        add("board-1", "r-2", Some("plan:ts-2"), "cdn.example", GuardLayer::Person, GuardVerdict::Deny, GuardScope::Run, None, 6_000);
        // Board 1: absent run denied by harness.
        add("board-1", "r-3", Some("plan:ts-3"), "docs.rs", GuardLayer::Harness, GuardVerdict::Deny, GuardScope::Once, Some("no-person-present"), 4_000);
        // Board 2: must not leak into Board 1.
        add("board-2", "r-9", Some("plan:ts-9"), "other-board.example", GuardLayer::Person, GuardVerdict::Deny, GuardScope::Once, None, 9_000);

        let asked = store.asked_hosts("board-1").unwrap();
        assert_eq!(asked.len(), 3, "{asked:?}");
        assert_eq!(asked[0].host, "cdn.example");
        assert_eq!(asked[0].answer, AskedHostAnswer::Revoked);
        assert_eq!(asked[0].last_asked_ms, 6_000);
        assert_eq!(asked[0].task.as_deref(), Some("plan:ts-2"));

        assert_eq!(asked[1].host, "pypi.org");
        assert_eq!(asked[1].answer, AskedHostAnswer::AllowedRun);
        assert_eq!(asked[1].last_asked_ms, 5_000);
        assert_eq!(asked[1].run, "r-2");
        assert_eq!(asked[1].task.as_deref(), Some("plan:ts-2"));

        assert_eq!(asked[2].host, "docs.rs");
        assert_eq!(asked[2].answer, AskedHostAnswer::DeniedNoPerson);
        assert_eq!(asked[2].last_asked_ms, 4_000);
        assert_eq!(asked[2].task.as_deref(), Some("plan:ts-3"));
    }

    #[test]
    fn asked_hosts_ignores_harness_allow_for_run() {
        use collide_core::change::{Actor, ActorKind};
        use collide_core::state::RunState;

        let dir = TempDir::new();
        let store = Store::open(dir.path()).unwrap();
        let mut seq = 0u64;
        let mut add = |run: &str,
                       task: Option<&str>,
                       host: &str,
                       layer: GuardLayer,
                       verdict: GuardVerdict,
                       scope: GuardScope,
                       wall_ms: u64| {
            let conn = store.connect().unwrap();
            let state = serde_json::to_string(&RunState::Stopped {}).unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO runs (run, board, line, workflow, state, live, opened_seq, started_ms)
                 VALUES (?1, 'board-1', 'main', 'collide/quick', ?2, 0, ?3, ?4)",
                params![run, state, seq as i64, wall_ms as i64],
            )
            .unwrap();
            if let Some(task) = task {
                conn.execute(
                    "INSERT OR IGNORE INTO run_tasks (run, ord, task, status) VALUES (?1, 0, ?2, 'ready')",
                    params![run, task],
                )
                .unwrap();
            }
            drop(conn);
            seq += 1;
            let actor_kind = if layer == GuardLayer::Person {
                ActorKind::Person
            } else {
                ActorKind::Workflow
            };
            store
                .append_event(&Event {
                    seq,
                    wall_ms,
                    actor: Actor {
                        kind: actor_kind,
                        run: Some(run.into()),
                        phase: Some("build".into()),
                    },
                    experiment: None,
                    body: EventBody::GuardDecision {
                        run: run.into(),
                        phase: "build".into(),
                        tool_call_id: format!("tc-{seq}"),
                        layer,
                        verdict,
                        rule: None,
                        scope,
                        actor: actor_kind,
                        program: None,
                        host: Some(host.into()),
                    },
                })
                .unwrap();
        };

        // A daemon harness allow written after a revoke (e.g., racing allow_held) must not restore AllowedRun or move last_asked_ms.
        add("r-1", Some("plan:ts-1"), "cdn.example", GuardLayer::Person, GuardVerdict::Allow, GuardScope::Run, 1_000);
        add("r-1", Some("plan:ts-1"), "cdn.example", GuardLayer::Person, GuardVerdict::Deny, GuardScope::Run, 2_000);
        add("r-2", Some("plan:ts-2"), "cdn.example", GuardLayer::Harness, GuardVerdict::Allow, GuardScope::Run, 3_000);

        // A silent daemon harness allow after a person allow must not overwrite last_asked_ms, run or task.
        add("r-1", Some("plan:ts-1"), "pypi.org", GuardLayer::Person, GuardVerdict::Allow, GuardScope::Run, 4_000);
        add("r-2", Some("plan:ts-2"), "pypi.org", GuardLayer::Harness, GuardVerdict::Allow, GuardScope::Run, 9_000);

        // A standalone daemon harness allow with no person decision must not appear as an asked host.
        add("r-2", Some("plan:ts-2"), "silent.example", GuardLayer::Harness, GuardVerdict::Allow, GuardScope::Run, 10_000);

        let asked = store.asked_hosts("board-1").unwrap();
        assert_eq!(asked.len(), 2, "{asked:?}");

        assert_eq!(asked[0].host, "pypi.org");
        assert_eq!(asked[0].answer, AskedHostAnswer::AllowedRun);
        assert_eq!(asked[0].last_asked_ms, 4_000);
        assert_eq!(asked[0].run, "r-1");
        assert_eq!(asked[0].task.as_deref(), Some("plan:ts-1"));

        assert_eq!(asked[1].host, "cdn.example");
        assert_eq!(asked[1].answer, AskedHostAnswer::Revoked);
        assert_eq!(asked[1].last_asked_ms, 2_000);
        assert_eq!(asked[1].run, "r-1");
        assert_eq!(asked[1].task.as_deref(), Some("plan:ts-1"));
    }
}
