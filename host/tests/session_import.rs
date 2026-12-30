//! Tests for opt-in import of past Claude transcripts (0.13, ts-0447-mw):
//! - repeated usage rows count once;
//! - torn/truncated lines and unknown records are tolerated and counted;
//! - zero prompt, reply, thinking, tool input/output, hook output or unknown-record body strings enter the store;
//! - off until asked for, reports the exact folder it reads, and removes whole across every metrics table.

use collide_core::agent::UsageScope;
use collide_core::owner::{RunCallResult, RunCallsParams};
use collide_host::metrics_store::SpanKind;
use collide_host::run_record::{attach_phase_contexts, recorded_calls, recorded_phases};
use collide_host::session_import::{
    IMPORTED_PHASE, RateCard, import_folder, import_run_id, parse_transcript, remove_board_imports,
    sessions_folder, status,
};
use collide_host::store::Store;
use rusqlite::Connection;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> TempDir {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "collide-session-import-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const SEEDED_PROMPT: &str = "SEEDED_PROMPT_CANARY_9821";
const SEEDED_REPLY: &str = "SEEDED_REPLY_CANARY_4713";
const SEEDED_THINKING: &str = "SEEDED_THINKING_CANARY_2209";
const SEEDED_TOOL_INPUT: &str = "SEEDED_TOOL_INPUT_SECRET_7741";
const SEEDED_TOOL_OUTPUT: &str = "SEEDED_TOOL_OUTPUT_CANARY_6612";
const SEEDED_HOOK_STDOUT: &str = "SEEDED_HOOK_STDOUT_CANARY_3308";
const SEEDED_HOOK_STDERR: &str = "SEEDED_HOOK_STDERR_CANARY_5590";
const SEEDED_UNKNOWN_BODY: &str = "SEEDED_UNKNOWN_BODY_CANARY_8842";
const SEEDED_UNKNOWN_TYPE: &str = "SEEDED_UNKNOWN_TYPE!CANARY 1104";

/// Fixture transcript containing:
/// - repeated usage rows for `msg_01` across 3 content blocks (text, thinking, tool_use),
/// - a torn JSON line mid-file AND at EOF,
/// - an unknown record type with a seeded body, plus a hostile unknown type name,
/// - a compaction mid-task followed by a second response `msg_02`,
/// - a Bash call with secret arguments and an oversized error result,
/// - a hook_response with seeded stdout/stderr/output.
fn fixture_transcript() -> String {
    let lines = [
        serde_json::json!({
            "type": "system",
            "subtype": "init",
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:00.000Z",
            "tools": ["Bash", "Read"]
        })
        .to_string(),
        serde_json::json!({
            "type": "user",
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:01.000Z",
            "message": { "role": "user", "content": SEEDED_PROMPT }
        })
        .to_string(),
        // Content block 1 for msg_01: thinking
        serde_json::json!({
            "type": "assistant",
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:02.000Z",
            "message": {
                "id": "msg_01",
                "model": "claude-sonnet-4-5",
                "content": [{ "type": "thinking", "thinking": SEEDED_THINKING }],
                "usage": {
                    "input_tokens": 100,
                    "output_tokens": 20,
                    "cache_read_input_tokens": 15000,
                    "cache_creation_input_tokens": 2000,
                    "cache_creation": {
                        "ephemeral_1h_input_tokens": 0,
                        "ephemeral_5m_input_tokens": 2000
                    }
                }
            }
        })
        .to_string(),
        // Torn line mid-file
        "{\"type\":\"assistant\",\"message\":{\"id\":\"torn".to_string(),
        // Content block 2 for msg_01: text (repeats identical input/cache usage, higher output_tokens)
        serde_json::json!({
            "type": "assistant",
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:02.500Z",
            "message": {
                "id": "msg_01",
                "model": "claude-sonnet-4-5",
                "content": [{ "type": "text", "text": SEEDED_REPLY }],
                "usage": {
                    "input_tokens": 100,
                    "output_tokens": 50,
                    "cache_read_input_tokens": 15000,
                    "cache_creation_input_tokens": 2000,
                    "cache_creation": {
                        "ephemeral_1h_input_tokens": 0,
                        "ephemeral_5m_input_tokens": 2000
                    }
                }
            }
        })
        .to_string(),
        // Content block 3 for msg_01: tool_use (repeats usage again, same msg_01)
        serde_json::json!({
            "type": "assistant",
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:03.000Z",
            "message": {
                "id": "msg_01",
                "model": "claude-sonnet-4-5",
                "content": [{
                    "type": "tool_use",
                    "id": "call_1",
                    "name": "Bash",
                    "input": { "command": format!("cargo test --filter {SEEDED_TOOL_INPUT}") }
                }],
                "usage": {
                    "input_tokens": 100,
                    "output_tokens": 80,
                    "cache_read_input_tokens": 15000,
                    "cache_creation_input_tokens": 2000,
                    "cache_creation": {
                        "ephemeral_1h_input_tokens": 0,
                        "ephemeral_5m_input_tokens": 2000
                    }
                }
            }
        })
        .to_string(),
        // Compaction landing while call_1 is still open (mid_task = true)
        serde_json::json!({
            "type": "system",
            "subtype": "compact_boundary",
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:04.000Z",
            "compact_metadata": {
                "trigger": "auto",
                "pre_tokens": 17100,
                "duration_ms": 900
            }
        })
        .to_string(),
        // Hook response with seeded stdout/stderr/output
        serde_json::json!({
            "type": "system",
            "subtype": "hook_response",
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:04.500Z",
            "hook_name": "PreToolUse:Bash",
            "hook_event": "PreToolUse",
            "outcome": "success",
            "exit_code": 0,
            "stdout": format!("{{\"decision\":\"approve\",\"note\":\"{SEEDED_HOOK_STDOUT}\"}}"),
            "stderr": SEEDED_HOOK_STDERR,
            "output": SEEDED_HOOK_STDOUT
        })
        .to_string(),
        // Tool result (oversized via persistedOutputPath)
        serde_json::json!({
            "type": "user",
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:06.000Z",
            "tool_use_result": { "persistedOutputPath": "/tmp/out.txt" },
            "message": {
                "role": "user",
                "content": [{
                    "type": "tool_result",
                    "tool_use_id": "call_1",
                    "is_error": true,
                    "content": SEEDED_TOOL_OUTPUT
                }]
            }
        })
        .to_string(),
        // Unknown record with seeded body
        serde_json::json!({
            "type": "future_record_kind",
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:07.000Z",
            "payload": SEEDED_UNKNOWN_BODY
        })
        .to_string(),
        // Unknown record with hostile type containing spaces/punctuation
        serde_json::json!({
            "type": SEEDED_UNKNOWN_TYPE,
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:08.000Z"
        })
        .to_string(),
        // Second unique response msg_02 (sets tokens_after for the compaction)
        serde_json::json!({
            "type": "assistant",
            "sessionId": "sess-alpha-01",
            "timestamp": "2026-11-15T10:00:10.000Z",
            "message": {
                "id": "msg_02",
                "model": "claude-sonnet-4-5",
                "content": [{ "type": "text", "text": SEEDED_REPLY }],
                "usage": {
                    "input_tokens": 50,
                    "output_tokens": 20,
                    "cache_read_input_tokens": 4000,
                    "cache_creation_input_tokens": 500,
                    "cache_creation": {
                        "ephemeral_1h_input_tokens": 500,
                        "ephemeral_5m_input_tokens": 0
                    }
                }
            }
        })
        .to_string(),
        // Torn line at EOF
        "{\"type\":\"user\",\"truncated".to_string(),
    ];
    lines.join("\n")
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn repeated_rows_count_once_and_torn_lines_and_unknown_records_are_handled() {
    let card = RateCard::shipped();
    let parsed = parse_transcript(fixture_transcript().as_bytes(), "fallback", &card);

    assert_eq!(parsed.session_id, "sess-alpha-01");
    assert_eq!(parsed.skipped_lines, 2, "two torn lines expected");
    assert_eq!(parsed.unknown_records, 2, "two unknown records expected");

    let step_usages: Vec<_> = parsed
        .events
        .iter()
        .filter_map(|(_, e)| match e {
            collide_core::agent::AgentEvent::Usage { usage }
                if usage.scope == UsageScope::Step =>
            {
                Some(usage)
            }
            _ => None,
        })
        .collect();
    let turn_usages: Vec<_> = parsed
        .events
        .iter()
        .filter_map(|(_, e)| match e {
            collide_core::agent::AgentEvent::Usage { usage }
                if usage.scope == UsageScope::Turn =>
            {
                Some(usage)
            }
            _ => None,
        })
        .collect();

    assert_eq!(step_usages.len(), 2, "msg_01 repeated 3x must count once");
    assert_eq!(turn_usages.len(), 2, "msg_01 repeated 3x must count once");

    // msg_01: input 100, output max(20,50,80)=80, cache_read 15000, cache_write 2000
    assert_eq!(turn_usages[0].input, Some(100));
    assert_eq!(turn_usages[0].output, Some(80));
    assert_eq!(turn_usages[0].cache_read, Some(15_000));
    assert_eq!(turn_usages[0].cache_write, Some(2_000));
    assert!(turn_usages[0].cost.as_ref().is_some_and(|c| c.amount > 0.0));

    // msg_02: input 50, output 20, cache_read 4000, cache_write 500
    assert_eq!(turn_usages[1].input, Some(50));
    assert_eq!(turn_usages[1].output, Some(20));
    assert_eq!(turn_usages[1].cache_read, Some(4_000));
    assert_eq!(turn_usages[1].cache_write, Some(500));
}

#[test]
fn off_until_asked_no_seeded_text_in_store_same_figures_as_run_and_removable_whole() {
    let tmp = TempDir::new("e2e");
    let store = Store::open(&tmp.0.join("store")).unwrap();
    let repo = tmp.0.join("repo");
    let home = tmp.0.join("home");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&home).unwrap();

    let folder = sessions_folder(Some(&home), &repo).unwrap();
    fs::create_dir_all(&folder).unwrap();
    let file_path = folder.join("sess-alpha-01.jsonl");
    fs::write(&file_path, fixture_transcript()).unwrap();

    // 1. Off until asked for; reports the exact folder it reads without importing anything.
    let before = status(&store, "board-1", Some(&folder)).unwrap();
    assert!(!before.enabled);
    assert!(before.folder_exists);
    assert_eq!(before.available_files, 1);
    assert_eq!(before.folder, folder.to_string_lossy());
    assert!(before.sessions.is_empty());

    let conn = Connection::open(store.db_path()).unwrap();
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM imported_sessions"), 0);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM usage_rows"), 0);

    // 2. Import on request.
    let imported = import_folder(&store, "board-1", &folder, 1_800_000_000_000).unwrap();
    assert_eq!(imported.len(), 1);
    assert_eq!(imported[0].skipped_lines, 2);
    assert_eq!(imported[0].unknown_records, 2);

    // Never writes to `runs`.
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM runs"), 0);

    let after = status(&store, "board-1", Some(&folder)).unwrap();
    assert!(after.enabled);
    assert_eq!(after.sessions.len(), 1);
    let run_id = import_run_id("board-1", "sess-alpha-01");
    assert_eq!(after.sessions[0].run, run_id);

    // 3. Same figures via run_record / tool_calls as a Collide run.
    let spans = store.spans(&run_id).unwrap();
    let usage_rows = store.usage_rows(&run_id, None).unwrap();
    let calls = recorded_calls(&spans, &usage_rows, 0);
    assert_eq!(calls.len(), 2);
    let total_input: u64 = calls.iter().filter_map(|c| c.input).sum();
    let total_output: u64 = calls.iter().filter_map(|c| c.output).sum();
    let total_cache_read: u64 = calls.iter().filter_map(|c| c.cache_read).sum();
    let total_cache_write: u64 = calls.iter().filter_map(|c| c.cache_write).sum();
    assert_eq!(total_input, 150);
    assert_eq!(total_output, 100);
    assert_eq!(total_cache_read, 19_000);
    assert_eq!(total_cache_write, 2_500);

    let mut phases = recorded_phases(&spans, &[], &HashSet::new());
    let compactions = store.compactions(&run_id).unwrap();
    let cold_returns = store.cold_returns(&run_id).unwrap();
    let findings = store.findings(&run_id).unwrap();
    let tool_signals = store.tool_signals(&run_id).unwrap();
    attach_phase_contexts(
        &mut phases,
        &usage_rows,
        &compactions,
        &cold_returns,
        &findings,
        &tool_signals,
    );
    assert_eq!(phases.len(), 1);
    assert_eq!(phases[0].phase, IMPORTED_PHASE);
    assert_eq!(phases[0].active_ms, Some(10_000));
    assert_eq!(phases[0].wait_ms, Some(0));
    let ctx = phases[0].context.as_ref().unwrap();
    assert_eq!(ctx.start_weight, Some(17_100));
    assert_eq!(ctx.peak_context, Some(17_100));
    assert_eq!(ctx.compactions.len(), 1);
    assert!(ctx.compactions[0].mid_task);
    assert_eq!(ctx.compactions[0].tokens_before, Some(17_100));
    assert_eq!(ctx.compactions[0].tokens_after, Some(4_550));
    assert_eq!(ctx.oversized_outputs.len(), 1);
    assert_eq!(ctx.oversized_outputs[0].tool.as_deref(), Some("Bash"));

    let tool_rows = store.tool_calls(&run_id).unwrap();
    let phase_spans: Vec<_> = spans
        .into_iter()
        .filter(|s| s.kind == SpanKind::Phase)
        .collect();
    let answer = collide_host::tool_calls::answer(
        &RunCallsParams {
            run: run_id.clone(),
            phase: None,
            tool: None,
            min_duration_ms: None,
            from_ms: None,
            to_ms: None,
        },
        tool_rows,
        &phase_spans,
    );
    assert_eq!(answer.calls.len(), 1);
    assert_eq!(answer.calls[0].tool.as_deref(), Some("Bash"));
    assert_eq!(answer.calls[0].command.as_deref(), Some("cargo test --filter"));
    assert_eq!(answer.calls[0].duration_ms, Some(3_000));

    // Re-importing replaces cleanly without double-counting.
    import_folder(&store, "board-1", &folder, 1_800_000_000_001).unwrap();
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM imported_sessions"), 1);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM usage_rows WHERE scope = 'turn'"), 2);

    // 4. Privacy check: raw SQLite DB bytes (after WAL checkpoint) hold NO seeded strings.
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    let raw_bytes = fs::read(store.db_path()).unwrap();
    let raw_lossy = String::from_utf8_lossy(&raw_bytes);
    for canary in [
        SEEDED_PROMPT,
        SEEDED_REPLY,
        SEEDED_THINKING,
        SEEDED_TOOL_INPUT,
        SEEDED_TOOL_OUTPUT,
        SEEDED_HOOK_STDOUT,
        SEEDED_HOOK_STDERR,
        SEEDED_UNKNOWN_BODY,
        SEEDED_UNKNOWN_TYPE,
    ] {
        assert!(
            !raw_lossy.contains(canary),
            "store database leaked seeded string {canary:?}"
        );
    }
    // Check `other_counts` sanitized the hostile unknown type name.
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM other_counts WHERE raw_type = 'future_record_kind'"),
        1
    );
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM other_counts WHERE raw_type = 'unknown'"),
        1
    );

    // 5. Remove whole deletes every row across imported_sessions and every metrics table.
    let removed = remove_board_imports(&store, "board-1").unwrap();
    assert_eq!(removed, 1);
    for table in [
        "imported_sessions",
        "spans",
        "usage_rows",
        "tool_calls",
        "hook_calls",
        "findings",
        "compactions",
        "other_counts",
        "phase_ends",
        "cold_returns",
        "fingerprints",
    ] {
        assert_eq!(
            count(&conn, &format!("SELECT COUNT(*) FROM {table}")),
            0,
            "{table} should be empty after remove_board_imports"
        );
    }
    let cleared = status(&store, "board-1", Some(&folder)).unwrap();
    assert!(!cleared.enabled);
    assert!(cleared.sessions.is_empty());
}

#[test]
fn transcript_without_system_init_treats_error_results_as_failed_not_missing_tool() {
    let tmp = TempDir::new("no-init");
    let store = Store::open(&tmp.0.join("store")).unwrap();
    let folder = tmp.0.join("sessions");
    fs::create_dir_all(&folder).unwrap();

    // Real on-disk transcripts omit system/init and tool_result_meta.
    let transcript = [
        serde_json::json!({
            "type": "assistant",
            "sessionId": "sess-no-init",
            "timestamp": "2026-11-15T11:00:00.000Z",
            "message": {
                "id": "msg_1",
                "model": "claude-sonnet-4-5",
                "content": [{
                    "type": "tool_use",
                    "id": "call_1",
                    "name": "Bash",
                    "input": { "command": "cargo test" }
                }],
                "usage": {
                    "input_tokens": 100,
                    "output_tokens": 20,
                    "cache_read_input_tokens": 1000,
                    "cache_creation_input_tokens": 0
                }
            }
        })
        .to_string(),
        // Failing PreToolUse hook on call_1: must record failed_open because call_1 ran.
        serde_json::json!({
            "type": "system",
            "subtype": "hook_response",
            "sessionId": "sess-no-init",
            "timestamp": "2026-11-15T11:00:00.500Z",
            "hook_name": "PreToolUse:Bash",
            "hook_event": "PreToolUse",
            "outcome": "error",
            "exit_code": 1
        })
        .to_string(),
        serde_json::json!({
            "type": "user",
            "sessionId": "sess-no-init",
            "timestamp": "2026-11-15T11:00:02.000Z",
            "message": {
                "role": "user",
                "content": [{
                    "type": "tool_result",
                    "tool_use_id": "call_1",
                    "is_error": true,
                    "content": "exit status 101"
                }]
            }
        })
        .to_string(),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "sess-no-init",
            "timestamp": "2026-11-15T11:00:03.000Z",
            "message": {
                "id": "msg_2",
                "model": "claude-sonnet-4-5",
                "content": [{
                    "type": "tool_use",
                    "id": "call_2",
                    "name": "Bash",
                    "input": { "command": "cargo test" }
                }],
                "usage": {
                    "input_tokens": 120,
                    "output_tokens": 25,
                    "cache_read_input_tokens": 1000,
                    "cache_creation_input_tokens": 0
                }
            }
        })
        .to_string(),
        serde_json::json!({
            "type": "user",
            "sessionId": "sess-no-init",
            "timestamp": "2026-11-15T11:00:05.000Z",
            "message": {
                "role": "user",
                "content": [{
                    "type": "tool_result",
                    "tool_use_id": "call_2",
                    "is_error": true,
                    "content": "exit status 101"
                }]
            }
        })
        .to_string(),
    ]
    .join("\n");

    fs::write(folder.join("sess-no-init.jsonl"), transcript).unwrap();
    import_folder(&store, "board-1", &folder, 1_800_000_000_000).unwrap();
    let run_id = import_run_id("board-1", "sess-no-init");

    let tool_rows = store.tool_calls(&run_id).unwrap();
    assert_eq!(tool_rows.len(), 2);
    for row in &tool_rows {
        assert!(!row.refused, "ordinary failure must not set refused");
        assert!(row.failed);
    }

    let findings = store.findings(&run_id).unwrap();
    assert!(
        findings.iter().all(|f| f.detector != "missing_tool"),
        "must not emit missing_tool without system/init: {findings:?}"
    );
    assert!(
        findings.iter().any(|f| f.detector == "failed_open"),
        "failed_open must not be suppressed without system/init: {findings:?}"
    );

    let spans = store.spans(&run_id).unwrap();
    let phase_spans: Vec<_> = spans
        .iter()
        .filter(|s| s.kind == SpanKind::Phase)
        .cloned()
        .collect();
    let answer = collide_host::tool_calls::answer(
        &RunCallsParams {
            run: run_id.clone(),
            phase: None,
            tool: None,
            min_duration_ms: None,
            from_ms: None,
            to_ms: None,
        },
        tool_rows,
        &phase_spans,
    );
    assert_eq!(answer.calls.len(), 2);
    assert_eq!(answer.calls[0].result, Some(RunCallResult::Failed));
    assert_eq!(answer.calls[1].result, Some(RunCallResult::Failed));

    let usage_rows = store.usage_rows(&run_id, None).unwrap();
    let mut phases = recorded_phases(&spans, &[], &HashSet::new());
    let compactions = store.compactions(&run_id).unwrap();
    let cold_returns = store.cold_returns(&run_id).unwrap();
    let tool_signals = store.tool_signals(&run_id).unwrap();
    attach_phase_contexts(
        &mut phases,
        &usage_rows,
        &compactions,
        &cold_returns,
        &findings,
        &tool_signals,
    );
    let ctx = phases[0].context.as_ref().unwrap();
    assert_eq!(ctx.repeated_failures.len(), 1);
    assert_eq!(ctx.repeated_failures[0].command, "cargo test");
    assert_eq!(ctx.repeated_failures[0].failures, 2);
}

#[test]
fn camel_case_compact_metadata_and_tool_use_result_are_parsed() {
    let tmp = TempDir::new("camel-case");
    let store = Store::open(&tmp.0.join("store")).unwrap();
    let folder = tmp.0.join("sessions");
    fs::create_dir_all(&folder).unwrap();

    let transcript = [
        serde_json::json!({
            "type": "assistant",
            "sessionId": "sess-camel",
            "timestamp": "2026-11-15T12:00:00.000Z",
            "message": {
                "id": "msg_1",
                "model": "claude-sonnet-4-5",
                "content": [{
                    "type": "tool_use",
                    "id": "call_1",
                    "name": "Bash",
                    "input": { "command": "cargo build" }
                }],
                "usage": {
                    "input_tokens": 100,
                    "output_tokens": 20,
                    "cache_read_input_tokens": 12000,
                    "cache_creation_input_tokens": 1000
                }
            }
        })
        .to_string(),
        serde_json::json!({
            "type": "system",
            "subtype": "compact_boundary",
            "sessionId": "sess-camel",
            "timestamp": "2026-11-15T12:00:01.000Z",
            "compactMetadata": {
                "trigger": "auto",
                "preTokens": 13100,
                "postTokens": 4200,
                "durationMs": 850
            }
        })
        .to_string(),
        serde_json::json!({
            "type": "user",
            "sessionId": "sess-camel",
            "timestamp": "2026-11-15T12:00:03.000Z",
            "toolUseResult": { "persistedOutputPath": "/tmp/bash-out.txt" },
            "message": {
                "role": "user",
                "content": [{
                    "type": "tool_result",
                    "tool_use_id": "call_1",
                    "is_error": false,
                    "content": "truncated output"
                }]
            }
        })
        .to_string(),
        serde_json::json!({
            "type": "assistant",
            "sessionId": "sess-camel",
            "timestamp": "2026-11-15T12:00:04.000Z",
            "message": {
                "id": "msg_2",
                "model": "claude-sonnet-4-5",
                "content": [{ "type": "text", "text": "done" }],
                "usage": {
                    "input_tokens": 40,
                    "output_tokens": 10,
                    "cache_read_input_tokens": 3500,
                    "cache_creation_input_tokens": 600
                }
            }
        })
        .to_string(),
    ]
    .join("\n");

    fs::write(folder.join("sess-camel.jsonl"), transcript).unwrap();
    import_folder(&store, "board-1", &folder, 1_800_000_000_000).unwrap();
    let run_id = import_run_id("board-1", "sess-camel");

    let compactions = store.compactions(&run_id).unwrap();
    assert_eq!(compactions.len(), 1);
    assert_eq!(compactions[0].trigger.as_deref(), Some("auto"));
    assert_eq!(compactions[0].tokens_before, Some(13_100));
    assert_eq!(compactions[0].duration_ms, Some(850));
    assert!(compactions[0].mid_task);

    let spans = store.spans(&run_id).unwrap();
    let usage_rows = store.usage_rows(&run_id, None).unwrap();
    let cold_returns = store.cold_returns(&run_id).unwrap();
    let findings = store.findings(&run_id).unwrap();
    let tool_signals = store.tool_signals(&run_id).unwrap();
    let mut phases = recorded_phases(&spans, &[], &HashSet::new());
    attach_phase_contexts(
        &mut phases,
        &usage_rows,
        &compactions,
        &cold_returns,
        &findings,
        &tool_signals,
    );
    let ctx = phases[0].context.as_ref().unwrap();
    assert_eq!(ctx.oversized_outputs.len(), 1);
    assert_eq!(ctx.oversized_outputs[0].tool.as_deref(), Some("Bash"));
    assert_eq!(ctx.compactions.len(), 1);
    assert_eq!(ctx.compactions[0].tokens_before, Some(13_100));
    assert_eq!(ctx.compactions[0].tokens_after, Some(4_140));
}
