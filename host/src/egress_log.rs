//! Reads shim `egress.jsonl` logs without duplicating decisions across daemon restarts (ts-0346-bt).
//!
//! Tolerates a torn trailing JSON line and strips any URL path, query, header, or body so recorded entries hold only
//! host, decision verdict, reason, and timestamp.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// A sanitized egress decision safe to store in `run.record`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedEgress {
    pub host: String,
    pub allowed: bool,
    pub reason: String,
    pub at_ms: u64,
}

impl RecordedEgress {
    /// Stable dedupe key for idempotent ingestion across restarts.
    pub fn dedupe_key(&self) -> String {
        format!("{}:{}:{}:{}", self.at_ms, self.host, self.allowed, self.reason)
    }
}

/// Keeps only the host portion of a host/URL string (never a path, query, or fragment).
pub fn sanitize_host(raw: &str) -> String {
    let without_scheme = raw
        .split_once("://")
        .map_or(raw, |(_, rest)| rest);
    without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(without_scheme)
        .trim()
        .to_ascii_lowercase()
}

/// Reads valid JSON lines from `path`, ignoring a torn last line, and appends only unseen decisions to `existing`.
/// Returns how many new decisions were added.
pub fn ingest_egress_log(path: &Path, existing: &mut Vec<RecordedEgress>) -> usize {
    let Ok(text) = fs::read_to_string(path) else {
        return 0;
    };
    let mut seen: BTreeSet<String> = existing.iter().map(RecordedEgress::dedupe_key).collect();
    let mut added = 0;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            // Torn or corrupt line (typically the last line mid-write): skip without dropping prior lines.
            continue;
        };
        let Some(raw_host) = value.get("host").and_then(|v| v.as_str()) else {
            continue;
        };
        let allowed = value
            .get("allowed")
            .and_then(|v| v.as_bool())
            .or_else(|| value.get("decision").and_then(|v| v.as_str()).map(|s| s == "allow"))
            .unwrap_or(false);
        let reason = value
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or(if allowed { "allowed" } else { "denied" })
            .to_string();
        let at_ms = value
            .get("at_ms")
            .or_else(|| value.get("ts_ms"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let entry = RecordedEgress {
            host: sanitize_host(raw_host),
            allowed,
            reason,
            at_ms,
        };
        if seen.insert(entry.dedupe_key()) {
            existing.push(entry);
            added += 1;
        }
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_log_idempotently_skips_torn_line_and_strips_paths() {
        let path = std::env::temp_dir().join(format!("collide-egress-{}.jsonl", std::process::id()));
        let content = concat!(
            r#"{"host":"https://api.example.com/secret/path?token=xyz","allowed":true,"reason":"list","at_ms":100}"#,
            "\n",
            r#"{"host":"evil.example/a/b","decision":"deny","reason":"daemon down","at_ms":200}"#,
            "\n",
            r#"{"host":"torn.example","allow"#,
        );
        fs::write(&path, content).unwrap();

        let mut records = Vec::new();
        assert_eq!(ingest_egress_log(&path, &mut records), 2);
        // Second read (e.g. after a second restart) adds no duplicates.
        assert_eq!(ingest_egress_log(&path, &mut records), 0);
        assert_eq!(records[0].host, "api.example.com");
        assert!(records[0].allowed);
        assert!(!records[0].host.contains("secret"));
        assert!(!records[0].host.contains("token"));
        assert_eq!(records[1].host, "evil.example");
        assert!(!records[1].allowed);
        assert_eq!(records[1].reason, "daemon down");
        let _ = fs::remove_file(&path);
    }
}
