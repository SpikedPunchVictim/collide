//! Puts the decisions of the shims' `egress.jsonl` logs in the store, each one once (ts-0346-bt).
//!
//! Tolerates a torn trailing JSON line and strips URL userinfo (`user:pass@`), paths, queries, fragments, and
//! backslashes so recorded entries hold only host, decision verdict, sanitized reason, and timestamp.

use crate::shim::files;
use crate::store::{Store, StoreError};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_REASON_LEN: usize = 256;

/// A sanitized egress decision safe to store in `run.record`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedEgress {
    pub host: String,
    pub allowed: bool,
    pub reason: String,
    pub at_ms: u64,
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
        trimmed.split_once(']').map_or(trimmed, |(v6, _)| {
            trimmed.get(..v6.len() + 1).unwrap_or(trimmed)
        })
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

/// One line of a shim's log as a decision, or `None` for a line that is not one.
fn parse_line(line: &str) -> Option<RecordedEgress> {
    let value = serde_json::from_str::<serde_json::Value>(line.trim()).ok()?;
    let raw_host = value.get("host").and_then(|v| v.as_str())?;
    // Never fake a missing timestamp as epoch 0.
    let at_ms = value
        .get("at_ms")
        .or_else(|| value.get("unix_ms"))
        .or_else(|| value.get("ts_ms"))
        .and_then(|v| v.as_u64())?;
    let allowed = value
        .get("allowed")
        .and_then(|v| v.as_bool())
        .or_else(|| {
            value
                .get("outcome")
                .and_then(|v| v.as_str())
                // A connection that failed upstream was let through: it is not a refusal.
                .map(|s| s == "allowed" || s == "upstream_error")
        })
        .or_else(|| {
            value
                .get("decision")
                .and_then(|v| v.as_str())
                .map(|s| s == "allow")
        })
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
    Some(RecordedEgress {
        host: sanitize_host(raw_host),
        allowed,
        reason: sanitize_reason(&raw_reason),
        at_ms,
    })
}

/// The decisions in the log at `path`, each with its line number. A last line with no newline is torn or still being
/// written, and is left for a later read.
pub fn read_egress_log(path: &Path) -> Vec<(u64, RecordedEgress)> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&bytes)
        .split_inclusive('\n')
        .zip(1u64..)
        .filter(|(line, _)| line.ends_with('\n'))
        .filter_map(|(line, number)| Some((number, parse_line(line)?)))
        .collect()
}

/// Puts in the store every decision that the shims of `run` logged under `runs_dir`, in `<run>`, `<run>/<phase>` and
/// `<run>/<phase>/<attempt>`. A line the store already has is left as it is, so this may run any number of times.
pub fn record_run_egress(store: &Store, runs_dir: &Path, run: &str) -> Result<(), StoreError> {
    let root = runs_dir.join(run);
    let mut dirs = vec![root.clone()];
    for phase in subdirs(&root) {
        dirs.extend(subdirs(&phase));
        dirs.push(phase);
    }
    for dir in dirs {
        let path = dir.join(files::EGRESS_LOG);
        let entries = read_egress_log(&path);
        if !entries.is_empty() {
            let log = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy();
            store.record_egress(run, &log, &entries)?;
        }
    }
    Ok(())
}

/// The directories directly in `dir`; a symlink is not followed.
fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_log_idempotently_skips_torn_line_and_strips_userinfo_and_paths() {
        let path =
            std::env::temp_dir().join(format!("collide-egress-{}.jsonl", std::process::id()));
        let content = concat!(
            r#"{"host":"https://user:secret@api.example.com:443/secret/path?token=xyz","allowed":true,"reason":"connect https://u:p@api.example.com/tok?k=1","at_ms":100}"#,
            "\n",
            r#"{"host":"evil.example\\a\\b","decision":"deny","reason":"daemon down","at_ms":200}"#,
            "\n",
            r#"{"host":"no-ts.example","allowed":false,"reason":"missing timestamp"}"#,
            "\n",
            r#"{"host":"torn.example","allowed":true,"at_ms":300}"#,
        );
        fs::write(&path, content).unwrap();

        // The last line has no newline: it is not read yet.
        let records: Vec<_> = read_egress_log(&path).into_iter().map(|(_, e)| e).collect();
        assert_eq!(records.len(), 2);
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

        let path = std::env::temp_dir().join(format!(
            "collide-egress-native-{}.jsonl",
            std::process::id()
        ));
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
            EgressDecision {
                unix_ms: 4000,
                method: "CONNECT".into(),
                host: "down.example.com".into(),
                port: 443,
                outcome: EgressOutcome::UpstreamError {
                    message: "could not connect".into(),
                },
            },
        ];
        let body: String = entries
            .iter()
            .map(|e| format!("{}\n", serde_json::to_string(e).unwrap()))
            .collect();
        fs::write(&path, body).unwrap();

        let records: Vec<_> = read_egress_log(&path).into_iter().map(|(_, e)| e).collect();
        assert_eq!(records.len(), 4);
        assert!(records[3].allowed, "let through, then failed upstream");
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

    #[test]
    fn recording_twice_adds_nothing_and_keeps_equal_decisions_apart() {
        let dir = std::env::temp_dir().join(format!("collide-egress-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let phase = dir.join("runs/r1/work");
        fs::create_dir_all(&phase).unwrap();
        let log = phase.join(files::EGRESS_LOG);
        // Two connections in the same millisecond are two decisions.
        let line = "{\"host\":\"a.example\",\"outcome\":\"allowed\",\"unix_ms\":5}\n";
        fs::write(&log, format!("{line}{line}{{\"host\":\"b.exa")).unwrap();

        let store = Store::open(&dir.join("store")).unwrap();
        record_run_egress(&store, &dir.join("runs"), "r1").unwrap();
        record_run_egress(&store, &dir.join("runs"), "r1").unwrap();
        assert_eq!(store.egress_decisions("r1").unwrap().len(), 2);

        // The torn line is finished, and the log is read again.
        fs::write(
            &log,
            format!(
                "{line}{line}{{\"host\":\"b.example\",\"outcome\":\"allowed\",\"unix_ms\":6}}\n"
            ),
        )
        .unwrap();
        record_run_egress(&store, &dir.join("runs"), "r1").unwrap();
        let recorded = store.egress_decisions("r1").unwrap();
        assert_eq!(recorded.len(), 3);
        assert_eq!(recorded[2].host, "b.example");
        let _ = fs::remove_dir_all(&dir);
    }
}
