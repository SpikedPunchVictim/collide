//! Reads shim `egress.jsonl` logs without duplicating decisions across daemon restarts (ts-0346-bt).
//!
//! Tolerates a torn trailing JSON line and strips URL userinfo (`user:pass@`), paths, queries, fragments, and
//! backslashes so recorded entries hold only host, decision verdict, sanitized reason, and timestamp.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const MAX_REASON_LEN: usize = 256;

/// A sanitized egress decision safe to store in `run.record`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedEgress {
    pub host: String,
    pub allowed: bool,
    pub reason: String,
    pub at_ms: u64,
}

impl RecordedEgress {
    /// Unambiguous dedupe key for idempotent ingestion across restarts (handles IPv6 and `:` in reasons).
    pub fn dedupe_key(&self) -> String {
        serde_json::to_string(&(&self.at_ms, &self.host, &self.allowed, &self.reason))
            .unwrap_or_else(|_| format!("{}|{}|{}|{}", self.at_ms, self.host, self.allowed, self.reason))
    }
}

/// Keeps only the host portion of a host/URL string (never userinfo, path, query, fragment, or port).
pub fn sanitize_host(raw: &str) -> String {
    let without_scheme = raw.split_once("://").map_or(raw, |(_, rest)| rest);
    let authority = without_scheme
        .split(['/', '?', '#', '\\'])
        .next()
        .unwrap_or(without_scheme);
    let without_userinfo = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let trimmed = without_userinfo.trim();
    // Strip trailing `:port` while preserving bracketed IPv6 literals like `[::1]`.
    let host_only = if trimmed.starts_with('[') {
        trimmed
            .split_once(']')
            .map_or(trimmed, |(v6, _)| trimmed.get(..v6.len() + 1).unwrap_or(trimmed))
    } else if trimmed.matches(':').count() == 1 {
        trimmed.split_once(':').map_or(trimmed, |(h, _)| h)
    } else {
        trimmed
    };
    host_only.trim().to_ascii_lowercase()
}

fn sanitize_reason(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_REASON_LEN)
        .collect();
    // Redact any embedded URL path/query/userinfo after `://`.
    let mut out = String::with_capacity(cleaned.len());
    let mut rest = cleaned.as_str();
    while let Some(idx) = rest.find("://") {
        out.push_str(&rest[..idx]);
        out.push_str("://");
        let after = &rest[idx + 3..];
        let end = after
            .find(|c: char| c.is_whitespace() || c == ',' || c == ';')
            .unwrap_or(after.len());
        out.push_str(&sanitize_host(&after[..end]));
        rest = &after[end..];
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// Reads valid JSON lines from `path`, ignoring a torn last line and lines without a real timestamp, and appends
/// only unseen decisions to `existing`. Returns how many new decisions were added.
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
        // Never fake a missing timestamp as epoch 0.
        let Some(at_ms) = value
            .get("at_ms")
            .or_else(|| value.get("unix_ms"))
            .or_else(|| value.get("ts_ms"))
            .and_then(|v| v.as_u64())
        else {
            continue;
        };
        let allowed = value
            .get("allowed")
            .and_then(|v| v.as_bool())
            .or_else(|| value.get("outcome").and_then(|v| v.as_str()).map(|s| s == "allowed"))
            .or_else(|| value.get("decision").and_then(|v| v.as_str()).map(|s| s == "allow"))
            .unwrap_or(false);
        let raw_reason = value
            .get("reason")
            .or_else(|| value.get("message"))
            .and_then(|v| v.as_str())
            .map(String::from)
            .or_else(|| {
                value
                    .get("outcome")
                    .and_then(|v| v.as_str())
                    .map(|outcome| match outcome {
                        "sni_mismatch" => match value.get("sni").and_then(|v| v.as_str()) {
                            Some(sni) => format!("sni_mismatch: {}", sanitize_host(sni)),
                            None => "sni_mismatch".to_string(),
                        },
                        other => other.to_string(),
                    })
            })
            .unwrap_or_else(|| if allowed { "allowed" } else { "denied" }.to_string());
        let entry = RecordedEgress {
            host: sanitize_host(raw_host),
            allowed,
            reason: sanitize_reason(&raw_reason),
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
    fn reads_log_idempotently_skips_torn_line_and_strips_userinfo_and_paths() {
        let path = std::env::temp_dir().join(format!("collide-egress-{}.jsonl", std::process::id()));
        let content = concat!(
            r#"{"host":"https://user:secret@api.example.com:443/secret/path?token=xyz","allowed":true,"reason":"connect https://u:p@api.example.com/tok?k=1","at_ms":100}"#,
            "\n",
            r#"{"host":"evil.example\\a\\b","decision":"deny","reason":"daemon down","at_ms":200}"#,
            "\n",
            r#"{"host":"no-ts.example","allowed":false,"reason":"missing timestamp"}"#,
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
        assert!(!records[0].host.contains("user"));
        assert!(!records[0].reason.contains("tok"));
        assert!(!records[0].reason.contains("u:p"));
        assert_eq!(records[1].host, "evil.example");
        assert!(!records[1].allowed);
        assert_eq!(records[1].reason, "daemon down");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn reads_egress_proxy_native_jsonl_decisions() {
        use crate::egress_proxy::{EgressDecision, EgressOutcome};

        let path = std::env::temp_dir().join(format!("collide-egress-native-{}.jsonl", std::process::id()));
        let entries = [
            EgressDecision {
                unix_ms: 1000,
                method: "CONNECT".into(),
                host: "api.example.com".into(),
                port: 443,
                outcome: EgressOutcome::Allowed,
            },
            EgressDecision {
                unix_ms: 2000,
                method: "CONNECT".into(),
                host: "blocked.example.com".into(),
                port: 443,
                outcome: EgressOutcome::DaemonDown {
                    reason: "daemon unreachable".into(),
                },
            },
            EgressDecision {
                unix_ms: 3000,
                method: "CONNECT".into(),
                host: "spoof.example.com".into(),
                port: 443,
                outcome: EgressOutcome::SniMismatch {
                    sni: "https://other.example.com/path".into(),
                },
            },
        ];
        let body: String = entries
            .iter()
            .map(|e| format!("{}\n", serde_json::to_string(e).unwrap()))
            .collect();
        fs::write(&path, body).unwrap();

        let mut records = Vec::new();
        assert_eq!(ingest_egress_log(&path, &mut records), 3);
        assert_eq!(records[0].at_ms, 1000);
        assert!(records[0].allowed);
        assert_eq!(records[0].reason, "allowed");
        assert_eq!(records[1].at_ms, 2000);
        assert!(!records[1].allowed);
        assert_eq!(records[1].reason, "daemon unreachable");
        assert_eq!(records[2].at_ms, 3000);
        assert!(!records[2].allowed);
        assert_eq!(records[2].reason, "sni_mismatch: other.example.com");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn sanitize_host_preserves_ipv6_literal() {
        assert_eq!(sanitize_host("https://[::1]:8443/path"), "[::1]");
    }
}
