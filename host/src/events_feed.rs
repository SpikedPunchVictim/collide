//! Board events feed (0.11; ts-0506-ev): an append-only, content-agnostic log of major happenings posted by the Desk
//! (or a workflow step the Desk wrote while the Desk is idle). There is no enum of event kinds: only `title` is
//! required, `body` is Markdown, and optional `label` / `icon` are caller-supplied strings.
//!
//! Collide sets `posted_at_ms` and `poster` (neither may be provided by the caller). Events cannot be edited; a later
//! event can reference `parent_id` to attach beneath an earlier one.

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

/// Maximum length of an event title, in bytes.
pub const MAX_TITLE_BYTES: usize = 240;
/// Maximum length of an event Markdown body, in bytes.
pub const MAX_BODY_BYTES: usize = 64 * 1024;
/// Maximum length of an optional label or icon string, in bytes.
pub const MAX_META_BYTES: usize = 64;

/// Who posted an event (assigned by Collide, never by the caller).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventPoster {
    Desk,
    Person,
    WorkflowRun { run: String },
}

/// A single event entry stored on a board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardEvent {
    pub id: String,
    pub board: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Optional id of an earlier event this entry adds to (for example, "merged").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// Optional id of a Collide-recorded action that confirms this event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_record: Option<String>,
    /// Timestamp assigned by Collide.
    pub posted_at_ms: u64,
    /// Poster assigned by Collide.
    pub poster: EventPoster,
}

/// Input accepted when posting an event (contains no time or poster fields).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostBoardEventInput {
    pub board: String,
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
}

/// Errors returned by [`validate_post`] or [`append_event`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventFeedError {
    NotPermitted(String),
    Invalid(String),
    Io(String),
}

impl std::fmt::Display for EventFeedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EventFeedError::NotPermitted(msg)
            | EventFeedError::Invalid(msg)
            | EventFeedError::Io(msg) => f.write_str(msg),
        }
    }
}

/// Decides whether a caller may post an event: the Desk may always post; a workflow run may post only when it belongs
/// to a workflow the Desk wrote and the Desk is idle. Any other run's agent is refused.
pub fn authorize_poster(
    is_desk: bool,
    run_id: Option<&str>,
    from_desk_workflow: bool,
    desk_idle: bool,
) -> Result<EventPoster, EventFeedError> {
    if is_desk {
        return Ok(EventPoster::Desk);
    }
    if let Some(run) = run_id {
        if from_desk_workflow && desk_idle {
            return Ok(EventPoster::WorkflowRun {
                run: run.to_string(),
            });
        }
        return Err(EventFeedError::NotPermitted(
            "only the Desk, or a step of a Desk-written workflow while the Desk is idle, may post events"
                .to_string(),
        ));
    }
    Err(EventFeedError::NotPermitted(
        "only the Desk may post events".to_string(),
    ))
}

/// Validates event fields and constructs a [`BoardEvent`] with Collide-assigned `id`, `posted_at_ms`, and `poster`.
pub fn build_event(
    id: String,
    input: PostBoardEventInput,
    poster: EventPoster,
    posted_at_ms: u64,
    confirmed_record: Option<String>,
) -> Result<BoardEvent, EventFeedError> {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err(EventFeedError::Invalid("event title cannot be empty".to_string()));
    }
    if title.len() > MAX_TITLE_BYTES {
        return Err(EventFeedError::Invalid(format!(
            "event title exceeds {MAX_TITLE_BYTES} bytes"
        )));
    }
    if let Some(body) = &input.body
        && body.len() > MAX_BODY_BYTES
    {
        return Err(EventFeedError::Invalid(format!(
            "event body exceeds {MAX_BODY_BYTES} bytes"
        )));
    }
    if let Some(label) = &input.label
        && label.len() > MAX_META_BYTES
    {
        return Err(EventFeedError::Invalid(format!(
            "event label exceeds {MAX_META_BYTES} bytes"
        )));
    }
    if let Some(icon) = &input.icon
        && icon.len() > MAX_META_BYTES
    {
        return Err(EventFeedError::Invalid(format!(
            "event icon exceeds {MAX_META_BYTES} bytes"
        )));
    }
    Ok(BoardEvent {
        id,
        board: input.board,
        title,
        body: input.body,
        label: input.label,
        icon: input.icon,
        parent_id: input.parent_id,
        confirmed_record,
        posted_at_ms,
        poster,
    })
}

/// Appends one event as a JSON line so events survive a daemon restart.
pub fn append_event(path: &Path, event: &BoardEvent) -> Result<(), EventFeedError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| EventFeedError::Io(e.to_string()))?;
    }
    let mut line = serde_json::to_string(event).map_err(|e| EventFeedError::Io(e.to_string()))?;
    line.push('\n');
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| EventFeedError::Io(e.to_string()))?;
    file.write_all(line.as_bytes())
        .map_err(|e| EventFeedError::Io(e.to_string()))?;
    file.sync_all()
        .map_err(|e| EventFeedError::Io(e.to_string()))
}

/// Reads all valid events for `board` (newest first), skipping torn/corrupt JSONL lines so one partial write never
/// bricks the feed. Returns an empty list if the file does not exist yet.
pub fn list_events(path: &Path, board: Option<&str>) -> Result<Vec<BoardEvent>, EventFeedError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let file = fs::File::open(path).map_err(|e| EventFeedError::Io(e.to_string()))?;
    let mut events = Vec::new();
    for line in BufReader::new(file).lines() {
        let line = line.map_err(|e| EventFeedError::Io(e.to_string()))?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(event) = serde_json::from_str::<BoardEvent>(&line) else {
            continue;
        };
        if board.is_none_or(|b| b == event.board) {
            events.push(event);
        }
    }
    events.sort_by(|a, b| b.posted_at_ms.cmp(&a.posted_at_ms).then_with(|| b.id.cmp(&a.id)));
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("collide-ev-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn posts_persists_across_restart_and_orders_newest_first() {
        let path = temp_file("events.jsonl");
        let _ = fs::remove_file(&path);
        let first = build_event(
            "ev-1".into(),
            PostBoardEventInput {
                board: "b1".into(),
                title: "Opened PR #12".into(),
                body: Some("Summary table".into()),
                label: Some("pull-request".into()),
                icon: None,
                parent_id: None,
            },
            authorize_poster(true, None, false, false).unwrap(),
            1000,
            None,
        )
        .unwrap();
        let second = build_event(
            "ev-2".into(),
            PostBoardEventInput {
                board: "b1".into(),
                title: "Merged".into(),
                body: None,
                label: None,
                icon: None,
                parent_id: Some("ev-1".into()),
            },
            authorize_poster(false, Some("run-7"), true, true).unwrap(),
            2000,
            Some("rec-9".into()),
        )
        .unwrap();
        append_event(&path, &first).unwrap();
        append_event(&path, &second).unwrap();

        let listed = list_events(&path, Some("b1")).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "ev-2");
        assert_eq!(listed[0].parent_id.as_deref(), Some("ev-1"));
        assert_eq!(listed[0].confirmed_record.as_deref(), Some("rec-9"));
        assert_eq!(listed[0].poster, EventPoster::WorkflowRun { run: "run-7".into() });
        assert_eq!(listed[1].id, "ev-1");
        assert_eq!(listed[1].poster, EventPoster::Desk);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn refuses_unauthorized_callers_and_oversized_fields() {
        assert!(matches!(
            authorize_poster(false, Some("run-1"), false, true),
            Err(EventFeedError::NotPermitted(_))
        ));
        assert!(matches!(
            authorize_poster(false, Some("run-1"), true, false),
            Err(EventFeedError::NotPermitted(_))
        ));
        assert!(matches!(
            authorize_poster(false, None, false, false),
            Err(EventFeedError::NotPermitted(_))
        ));
        let too_big = build_event(
            "ev-big".into(),
            PostBoardEventInput {
                board: "b1".into(),
                title: "x".repeat(MAX_TITLE_BYTES + 1),
                body: None,
                label: None,
                icon: None,
                parent_id: None,
            },
            EventPoster::Desk,
            1000,
            None,
        );
        assert!(matches!(too_big, Err(EventFeedError::Invalid(_))));
        // Caller-supplied posted_at_ms or poster must be rejected by deny_unknown_fields.
        let spoofed = serde_json::from_value::<PostBoardEventInput>(serde_json::json!({
            "board": "b1",
            "title": "hi",
            "posted_at_ms": 1,
        }));
        assert!(spoofed.is_err());
    }
}
