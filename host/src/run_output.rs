//! `run.output` (0.11, Agent output): one page of a phase's normalized stream, read from the shim's journal, and the
//! bound on one entry that the page and the live notification share. A page is made by replaying the journal into a
//! fresh session, as a restart does, so an entry has the same `index` in a page and in its notification.

use crate::adapters::claude::session::ClaudeSession;
use crate::shim::files;
use collide_core::adapter::StampedEvent;
use collide_core::agent::{AgentEvent, SessionStart};
use collide_core::owner::{OutputEntry, RunOutputResult};
use collide_core::replay::replay_journal_bytes;
use std::fs;
use std::path::Path;

/// The most bytes of text one entry carries. What is over is cut off and counted in `cut_bytes`.
pub const MAX_ENTRY_BYTES: usize = 32 * 1024;

/// The most entries of one page, and the number a page has when none is asked for.
pub const MAX_PAGE_ENTRIES: usize = 200;

/// A page stops before the entry that would take it past this many bytes. It always holds at least one entry.
pub const MAX_PAGE_BYTES: usize = 256 * 1024;

/// The entry of one event, cut to [`MAX_ENTRY_BYTES`]. A tool call whose input is over the bound carries the start of
/// its JSON as a string.
pub fn entry(index: u64, stamped: &StampedEvent) -> OutputEntry {
    let mut event = stamped.event.clone();
    let cut_bytes = match &mut event {
        AgentEvent::Message { text } | AgentEvent::FinalReport { text, .. } => cut(text),
        AgentEvent::ToolCall { input, .. } => match input {
            Some(value) => {
                let mut json = value.to_string();
                let cut_bytes = cut(&mut json);
                if cut_bytes.is_some() {
                    *value = json.into();
                }
                cut_bytes
            }
            None => None,
        },
        _ => None,
    };
    OutputEntry {
        index,
        wall_ms: stamped.wall_ns.unwrap_or(0) / 1_000_000,
        event,
        cut_bytes,
    }
}

/// Cuts `text` at the last character boundary within the bound, and gives the number of bytes cut off.
fn cut(text: &mut String) -> Option<u64> {
    if text.len() <= MAX_ENTRY_BYTES {
        return None;
    }
    let keep = text.floor_char_boundary(MAX_ENTRY_BYTES);
    let cut_bytes = (text.len() - keep) as u64;
    text.truncate(keep);
    Some(cut_bytes)
}

/// A page of the log in `phase_dir`. With `before`, the newest entries under that index; else the entries from `from`
/// on. A phase with no journal yet has an empty log.
pub fn page(
    phase_dir: &Path,
    from: Option<u64>,
    before: Option<u64>,
    limit: Option<u32>,
) -> Result<RunOutputResult, String> {
    let journal = phase_dir.join(files::JOURNAL);
    let bytes = match fs::read(&journal) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(format!("reading {}: {error}", journal.display())),
    };
    // The start decides only how usage totals are counted, and the id is not read.
    let mut session = ClaudeSession::new(SessionStart::Assign {
        uuid: String::new(),
    })
    .expecting_canary();
    let events = replay_journal_bytes(&mut session, &bytes)
        .map_err(|error| format!("replaying {}: {error}", journal.display()))?
        .step
        .events;
    Ok(slice(&events, from, before, limit))
}

fn slice(
    events: &[StampedEvent],
    from: Option<u64>,
    before: Option<u64>,
    limit: Option<u32>,
) -> RunOutputResult {
    let limit = limit.map_or(MAX_PAGE_ENTRIES, |n| {
        (n as usize).clamp(1, MAX_PAGE_ENTRIES)
    });
    let len = events.len();
    let clamp = |index: u64| usize::try_from(index).map_or(len, |index| index.min(len));
    let start = from.map_or(0, clamp);
    let end = before.map_or(len, clamp).max(start);
    let indices: Box<dyn Iterator<Item = usize>> = match before {
        Some(_) => Box::new((start..end).rev()),
        None => Box::new(start..end),
    };
    let mut entries = Vec::new();
    let mut size = 0;
    for index in indices.take(limit) {
        let entry = entry(index as u64, &events[index]);
        size += serde_json::to_vec(&entry).map_or(0, |json| json.len());
        if size > MAX_PAGE_BYTES && !entries.is_empty() {
            break;
        }
        entries.push(entry);
    }
    if before.is_some() {
        entries.reverse();
    }
    let next = entries
        .last()
        .map(|entry| entry.index + 1)
        .filter(|next| *next < len as u64);
    RunOutputResult { entries, next }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_feed::AgentFeed;
    use collide_core::journal::{Direction, JournalRecord, encode_record};
    use std::sync::{Arc, Mutex};

    fn message(text: &str) -> StampedEvent {
        StampedEvent {
            wall_ns: Some(5_000_000),
            event: AgentEvent::Message { text: text.into() },
        }
    }

    fn indices(page: &RunOutputResult) -> Vec<u64> {
        page.entries.iter().map(|entry| entry.index).collect()
    }

    #[test]
    fn pages_go_forward_from_an_index_and_backward_from_one() {
        let events: Vec<_> = (0..10).map(|_| message("x")).collect();
        let forward = slice(&events, Some(2), None, Some(3));
        assert_eq!((indices(&forward), forward.next), (vec![2, 3, 4], Some(5)));
        let newest = slice(&events, None, Some(u64::MAX), Some(3));
        assert_eq!((indices(&newest), newest.next), (vec![7, 8, 9], None));
        assert_eq!(indices(&slice(&events, None, Some(2), Some(3))), [0, 1]);
        assert!(slice(&events, Some(99), None, None).entries.is_empty());
    }

    #[test]
    fn a_ten_megabyte_result_is_cut_and_pages_are_bounded() {
        let big = "é".repeat(5 * 1024 * 1024);
        let cut = entry(0, &message(&big));
        let AgentEvent::Message { text } = &cut.event else {
            panic!("a message")
        };
        assert!(text.len() <= MAX_ENTRY_BYTES);
        assert_eq!(cut.cut_bytes, Some((big.len() - text.len()) as u64));
        assert_eq!(cut.wall_ms, 5);
        let events: Vec<_> = (0..50).map(|_| message(&big)).collect();
        let page = slice(&events, None, Some(u64::MAX), None);
        assert!(page.entries.len() < 10, "{}", page.entries.len());
        assert_eq!(page.entries.last().map(|entry| entry.index), Some(49));
    }

    #[test]
    fn a_page_and_the_live_feed_give_an_event_the_same_index() {
        let dir = std::env::temp_dir().join(format!("collide-run-output-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let line =
            br#"{"type":"assistant","message":{"content":[{"type":"text","text":"hello"}]}}"#;
        let journal: Vec<u8> = (0..3)
            .flat_map(|seq| {
                encode_record(&JournalRecord {
                    seq,
                    wall_ns: 1,
                    direction: Direction::Out,
                    bytes: line.to_vec(),
                })
                .unwrap()
            })
            .collect();
        fs::write(dir.join(files::JOURNAL), journal).unwrap();
        let session = ClaudeSession::new(SessionStart::Assign {
            uuid: String::new(),
        });
        let mut feed = AgentFeed::new(Box::new(session), &dir);
        let told = Arc::new(Mutex::new(Vec::new()));
        let sink = told.clone();
        feed.tell(Box::new(move |index, event| {
            sink.lock().unwrap().push(entry(index, event))
        }));
        feed.pump();
        let paged = page(&dir, None, None, None).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(paged.entries.len(), 3);
        assert_eq!(*told.lock().unwrap(), paged.entries);
    }
}
