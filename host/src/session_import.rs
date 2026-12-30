//! Opt-in import of a repo's past Claude transcripts as a figures-only baseline (0.13, ts-0447-mw).
//!
//! - **Off until asked for.** Nothing here runs on `board.open` or startup; `board.imports` only reports the folder
//!   and counts `*.jsonl` files without reading their contents.
//! - **Figures only.** Every parsed event passes through [`Store::record_agent_events`]'s whitelist. Prompts, replies,
//!   thinking blocks, tool inputs (beyond `reduce_command`'s safe Bash shape), tool result text, hook output and
//!   unknown record bodies are dropped on parse and never written to the store.
//! - **Repeated usage rows count once.** Transcripts repeat `message.usage` per content block with the same
//!   `message.id`; each `message.id` emits one `Step` row (for context) and one `Turn` row (for totals and cost).
//! - **Removable whole.** Imported sessions live in `imported_sessions` plus the metrics tables under synthetic
//!   `import-<board>-<session>` run ids (never in `runs`). [`remove_board_imports`] deletes every row across every
//!   metrics table in one transaction.

use crate::adapters::claude::sandbox_settings::transcript_folder;
use crate::adapters::claude::session::{
    Tokens, hook_decision, hook_failure, hook_rule, is_mcp_oversized, refusal_cause, result_bytes,
    subtype, tool_kind, tool_of_hook, type_name, usd,
};
use crate::metrics_store::{NewSpan, SpanKind, TimedEvent};
use crate::store::{Store, StoreError, sql_error};
use collide_core::agent::{
    AgentEvent, CompactionTrigger, HookFailure, HookOutcome, Money, RefusalCause, UsageScope,
};
use collide_core::owner::{
    BoardImportsResult, ImportedSessionInfo, ImportedSessionSummary,
};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The phase name assigned to an imported past Claude session.
pub const IMPORTED_PHASE: &str = "session";

const RATE_CARD_JSON: &str = include_str!("claude_rate_card.json");

const MAX_RAW_TYPE_LEN: usize = 64;
const MAX_SESSION_ID_LEN: usize = 128;

const METRICS_TABLES: [&str; 10] = [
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
];

/// A dated API price card for estimating cost on imported transcripts (0.13).
#[derive(Debug, Clone, Deserialize)]
pub struct RateCard {
    pub date: String,
    pub currency: String,
    pub models: Vec<ModelRate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelRate {
    pub match_prefix: String,
    pub input_per_mtok: f64,
    pub output_per_mtok: f64,
    pub cache_read_per_mtok: f64,
    pub cache_write_5m_per_mtok: f64,
    pub cache_write_1h_per_mtok: f64,
}

impl RateCard {
    /// Parses the dated rate card shipped with Collide.
    pub fn shipped() -> RateCard {
        serde_json::from_str(RATE_CARD_JSON).expect("shipped claude_rate_card.json is valid")
    }

    /// Estimates the cost of `tokens` for `model`. Unknown models and rows with no token counts return `None`, never 0.
    pub fn estimate(&self, model: Option<&str>, tokens: &Tokens) -> Option<Money> {
        let model = model?.to_ascii_lowercase();
        let rate = self
            .models
            .iter()
            .find(|r| model.starts_with(&r.match_prefix.to_ascii_lowercase()))?;
        let any_known = tokens.input.is_some()
            || tokens.output.is_some()
            || tokens.cache_read.is_some()
            || tokens.cache_write.is_some()
            || tokens.cache_write_1h.is_some()
            || tokens.cache_write_5m.is_some();
        if !any_known {
            return None;
        }
        let per_m = |count: u64, price: f64| (count as f64 / 1_000_000.0) * price;
        let mut amount = 0.0;
        if let Some(n) = tokens.input {
            amount += per_m(n, rate.input_per_mtok);
        }
        if let Some(n) = tokens.output {
            amount += per_m(n, rate.output_per_mtok);
        }
        if let Some(n) = tokens.cache_read {
            amount += per_m(n, rate.cache_read_per_mtok);
        }
        match (tokens.cache_write_1h, tokens.cache_write_5m) {
            (Some(h1), Some(m5)) => {
                amount += per_m(h1, rate.cache_write_1h_per_mtok);
                amount += per_m(m5, rate.cache_write_5m_per_mtok);
                if let Some(total) = tokens.cache_write {
                    let rest = total.saturating_sub(h1.saturating_add(m5));
                    if rest > 0 {
                        amount += per_m(rest, rate.cache_write_5m_per_mtok);
                    }
                }
            }
            (Some(h1), None) => {
                amount += per_m(h1, rate.cache_write_1h_per_mtok);
                if let Some(total) = tokens.cache_write {
                    let rest = total.saturating_sub(h1);
                    if rest > 0 {
                        amount += per_m(rest, rate.cache_write_5m_per_mtok);
                    }
                }
            }
            (None, Some(m5)) => {
                amount += per_m(m5, rate.cache_write_5m_per_mtok);
                if let Some(total) = tokens.cache_write {
                    let rest = total.saturating_sub(m5);
                    if rest > 0 {
                        amount += per_m(rest, rate.cache_write_5m_per_mtok);
                    }
                }
            }
            (None, None) => {
                if let Some(total) = tokens.cache_write {
                    amount += per_m(total, rate.cache_write_5m_per_mtok);
                }
            }
        }
        Some(if self.currency == "USD" {
            usd(amount)
        } else {
            Money {
                amount,
                currency: self.currency.clone(),
            }
        })
    }
}

/// The folder where Claude stores past transcripts for `root`: `~/.claude/projects/<repo key>/`.
pub fn sessions_folder(home: Option<&Path>, root: &Path) -> Option<PathBuf> {
    let root = crate::os::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    home.map(|home| {
        home.join(".claude/projects")
            .join(transcript_folder(&root))
    })
}

/// Lists sorted `*.jsonl` file paths directly inside `folder` without opening them.
pub fn jsonl_files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("jsonl"))
        .collect();
    files.sort();
    files
}

/// Deterministic run id for an imported session so re-importing replaces rather than duplicating.
pub fn import_run_id(board: &str, session_id: &str) -> String {
    format!("import-{board}-{}", sanitize_session_id(session_id))
}

fn sanitize_session_id(raw: &str) -> String {
    let out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .take(MAX_SESSION_ID_LEN)
        .collect();
    let trimmed = out.trim_matches(['-', '.']);
    if trimmed.is_empty() {
        "session".to_string()
    } else {
        trimmed.to_string()
    }
}

fn sanitize_raw_type(raw: &str) -> String {
    let ok = !raw.is_empty()
        && raw.len() <= MAX_RAW_TYPE_LEN
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '/');
    if ok {
        raw.to_string()
    } else {
        "unknown".to_string()
    }
}

/// Figures parsed from a single Claude transcript JSONL file, holding no prompt, reply or tool content.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedTranscript {
    pub session_id: String,
    pub started_ms: Option<i64>,
    pub ended_ms: Option<i64>,
    pub skipped_lines: u64,
    pub unknown_records: u64,
    /// Whitelisted events with wall-clock milliseconds, ready for [`Store::record_agent_events`].
    pub events: Vec<(i64, AgentEvent)>,
}

struct DeduplicatedResponse {
    wall_ms: i64,
    model: Option<String>,
    tokens: Tokens,
    of_session: bool,
}

struct FailedHook {
    name: String,
    event: String,
    cause: HookFailure,
    call_id: Option<String>,
}

struct CallInFlight {
    id: String,
    tool: Option<String>,
}

/// Parses a past Claude transcript JSONL byte buffer into whitelisted metric events.
///
/// - Repeated `assistant` rows sharing a `message.id` count **once** (input/cache taken once; `output`/`thought` take
///   the maximum seen across duplicate rows so streaming updates neither under-count nor double-count).
/// - Torn/invalid JSON lines are skipped and counted in `skipped_lines`.
/// - Unknown record types increment `unknown_records` and emit `Other { raw_type, raw: None }` with no body.
pub fn parse_transcript(
    bytes: &[u8],
    fallback_session_id: &str,
    rate_card: &RateCard,
) -> ParsedTranscript {
    let mut session_id: Option<String> = None;
    let mut started_ms: Option<i64> = None;
    let mut ended_ms: Option<i64> = None;
    let mut skipped_lines: u64 = 0;
    let mut unknown_records: u64 = 0;
    let mut events: Vec<(i64, AgentEvent)> = Vec::new();

    let mut responses: Vec<DeduplicatedResponse> = Vec::new();
    let mut response_index: HashMap<String, usize> = HashMap::new();
    let mut seen_tool_calls: HashSet<String> = HashSet::new();
    let mut calls_in_flight: Vec<CallInFlight> = Vec::new();
    let mut failed_hooks: Vec<FailedHook> = Vec::new();
    let mut listed_tools: Option<Vec<String>> = None;
    let mut last_wall_ms: i64 = 0;

    let mut note_time = |value: &Value| -> i64 {
        if let Some(ms) = value
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_rfc3339_ms)
        {
            started_ms = Some(started_ms.map_or(ms, |s| s.min(ms)));
            ended_ms = Some(ended_ms.map_or(ms, |e| e.max(ms)));
            last_wall_ms = ms;
            ms
        } else {
            last_wall_ms
        }
    };

    for line in bytes.split(|b| *b == b'\n') {
        let trimmed = trim_ascii_whitespace(line);
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_slice::<Value>(trimmed) else {
            skipped_lines += 1;
            continue;
        };
        if !value.is_object() {
            skipped_lines += 1;
            continue;
        }
        let wall_ms = note_time(&value);
        if session_id.is_none()
            && let Some(sid) = value
                .get("sessionId")
                .or_else(|| value.get("session_id"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        {
            session_id = Some(sanitize_session_id(sid));
        }

        match value.get("type").and_then(Value::as_str) {
            Some("assistant") => {
                let of_session = value.get("isSidechain").and_then(Value::as_bool) != Some(true)
                    && value.get("parent_tool_use_id").is_none_or(Value::is_null);
                if let Some(message) = value.get("message") {
                    let model = message
                        .get("model")
                        .and_then(Value::as_str)
                        .filter(|m| *m != "<synthetic>")
                        .map(String::from);
                    if let (Some(id), Some(usage)) = (
                        message.get("id").and_then(Value::as_str),
                        message.get("usage").filter(|u| u.is_object()),
                    ) {
                        let parsed = Tokens::from_usage(usage);
                        if let Some(&idx) = response_index.get(id) {
                            let existing = &mut responses[idx];
                            existing.tokens.input = existing.tokens.input.or(parsed.input);
                            existing.tokens.cache_read =
                                existing.tokens.cache_read.or(parsed.cache_read);
                            existing.tokens.cache_write =
                                existing.tokens.cache_write.or(parsed.cache_write);
                            existing.tokens.cache_write_1h =
                                existing.tokens.cache_write_1h.or(parsed.cache_write_1h);
                            existing.tokens.cache_write_5m =
                                existing.tokens.cache_write_5m.or(parsed.cache_write_5m);
                            existing.tokens.output = max_opt(existing.tokens.output, parsed.output);
                            existing.tokens.thought =
                                max_opt(existing.tokens.thought, parsed.thought);
                            if existing.model.is_none() {
                                existing.model = model;
                            }
                        } else {
                            let context = parsed.context().filter(|_| of_session);
                            let mut step = Tokens {
                                output: None,
                                thought: None,
                                ..parsed.clone()
                            }
                            .into_usage(UsageScope::Step, collide_core::agent::UsageQuality::Partial);
                            step.context_used = context;
                            step.model = model.clone().filter(|_| of_session);
                            let idx = responses.len();
                            response_index.insert(id.to_string(), idx);
                            responses.push(DeduplicatedResponse {
                                wall_ms,
                                model,
                                tokens: parsed,
                                of_session,
                            });
                            events.push((wall_ms, AgentEvent::Usage { usage: step }));
                        }
                    }
                    if let Some(blocks) = message.get("content").and_then(Value::as_array) {
                        for block in blocks {
                            // `text` and `thinking` blocks are never read or stored.
                            if block.get("type").and_then(Value::as_str) != Some("tool_use") {
                                continue;
                            }
                            let Some(id) = block.get("id").and_then(Value::as_str) else {
                                continue;
                            };
                            if !seen_tool_calls.insert(id.to_string()) {
                                continue;
                            }
                            let tool = block.get("name").and_then(Value::as_str);
                            let event = AgentEvent::ToolCall {
                                id: id.to_string(),
                                tool: tool.map(String::from),
                                kind: tool.map_or(
                                    collide_core::agent::ToolKind::Other,
                                    tool_kind,
                                ),
                                input: block.get("input").filter(|i| !i.is_null()).cloned(),
                            };
                            calls_in_flight.push(CallInFlight {
                                id: id.to_string(),
                                tool: tool.map(String::from),
                            });
                            events.push((wall_ms, event));
                        }
                    }
                }
            }
            Some("user") => {
                // Plain user prompt text is never read or stored; only tool_result shapes are kept.
                let results: Vec<&Value> = value
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .map(|blocks| {
                        blocks
                            .iter()
                            .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
                            .collect()
                    })
                    .unwrap_or_default();
                if results.is_empty() {
                    continue;
                }
                let metas = value.get("tool_result_meta").and_then(Value::as_array);
                let bash_persisted = results.len() == 1
                    && value
                        .get("toolUseResult")
                        .or_else(|| value.get("tool_use_result"))
                        .and_then(|tur| tur.get("persistedOutputPath"))
                        .and_then(Value::as_str)
                        .is_some_and(|p| !p.is_empty());
                for result in results {
                    let Some(id) = result.get("tool_use_id").and_then(Value::as_str) else {
                        continue;
                    };
                    let is_error = result
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let meta = metas.and_then(|metas| {
                        metas
                            .iter()
                            .find(|m| m.get("id").and_then(Value::as_str) == Some(id))
                    });
                    let tool = calls_in_flight
                        .iter()
                        .find(|c| c.id == id)
                        .and_then(|c| c.tool.as_deref());
                    if let Some(bytes_len) = result_bytes(result) {
                        let oversized = bash_persisted || is_mcp_oversized(tool, result);
                        events.push((
                            wall_ms,
                            AgentEvent::ToolResultSize {
                                tool_call_id: id.to_string(),
                                bytes: bytes_len,
                                failed: is_error,
                                oversized,
                            },
                        ));
                    }
                    let listed = tool
                        .zip(listed_tools.as_ref())
                        .is_none_or(|(tool, tools)| tools.iter().any(|t| t == tool));
                    let refusal = refusal_cause(meta, is_error, listed);
                    if let Some(cause) = refusal {
                        let rule = (cause == RefusalCause::Hook)
                            .then(|| hook_rule(meta, result))
                            .flatten();
                        events.push((
                            wall_ms,
                            AgentEvent::ToolRefused {
                                id: id.to_string(),
                                cause,
                                rule,
                            },
                        ));
                    }
                    let ran = refusal.is_none();
                    let tool_name = calls_in_flight
                        .iter()
                        .position(|c| c.id == id)
                        .and_then(|at| calls_in_flight.remove(at).tool);
                    let (mine, rest): (Vec<FailedHook>, Vec<FailedHook>) =
                        std::mem::take(&mut failed_hooks)
                            .into_iter()
                            .partition(|failed| match &failed.call_id {
                                Some(call_id) => call_id == id,
                                None => {
                                    tool_name.is_some()
                                        && tool_name.as_deref() == tool_of_hook(&failed.name)
                                }
                            });
                    failed_hooks = rest;
                    if ran {
                        for failed in mine {
                            events.push((
                                wall_ms,
                                AgentEvent::HookFailedOpen {
                                    name: failed.name,
                                    event: failed.event,
                                    tool_call_id: id.to_string(),
                                    cause: failed.cause,
                                },
                            ));
                        }
                    }
                }
            }
            Some("system") => match subtype(&value) {
                Some("init") => {
                    listed_tools = value.get("tools").and_then(Value::as_array).map(|tools| {
                        tools
                            .iter()
                            .filter_map(|t| t.as_str().map(String::from))
                            .collect()
                    });
                }
                Some("compact_boundary") => {
                    let metadata = value
                        .get("compactMetadata")
                        .or_else(|| value.get("compact_metadata"));
                    let number = |camel, snake| {
                        metadata
                            .and_then(|m| m.get(camel).or_else(|| m.get(snake)))
                            .and_then(Value::as_u64)
                    };
                    let trigger = match metadata
                        .and_then(|m| m.get("trigger"))
                        .and_then(Value::as_str)
                    {
                        Some("manual") => Some(CompactionTrigger::Manual),
                        Some("auto") => Some(CompactionTrigger::Auto),
                        _ => None,
                    };
                    events.push((
                        wall_ms,
                        AgentEvent::Compaction {
                            trigger,
                            context_before: number("preTokens", "pre_tokens"),
                            duration_ms: number("durationMs", "duration_ms"),
                            mid_task: !calls_in_flight.is_empty(),
                        },
                    ));
                }
                Some("hook_response") => {
                    let text = |key| value.get(key).and_then(Value::as_str);
                    let outcome = match text("outcome") {
                        Some("success") => Some(HookOutcome::Success),
                        Some("error") => Some(HookOutcome::Error),
                        Some("cancelled") => Some(HookOutcome::Cancelled),
                        _ => None,
                    };
                    if let (Some(name), Some(event), Some(outcome)) =
                        (text("hook_name"), text("hook_event"), outcome)
                    {
                        let exit_code = value
                            .get("exit_code")
                            .and_then(Value::as_i64)
                            .and_then(|c| i32::try_from(c).ok());
                        if let Some(cause) = hook_failure(outcome, exit_code)
                            && matches!(event, "PreToolUse" | "PostToolUse")
                        {
                            let call_id = tool_of_hook(name).and_then(|tool| {
                                (event == "PreToolUse")
                                    .then(|| {
                                        calls_in_flight
                                            .iter()
                                            .rev()
                                            .find(|c| c.tool.as_deref() == Some(tool))
                                            .map(|c| c.id.clone())
                                    })
                                    .flatten()
                            });
                            failed_hooks.push(FailedHook {
                                name: name.to_string(),
                                event: event.to_string(),
                                cause,
                                call_id,
                            });
                        }
                        let decision = text("stdout").and_then(hook_decision);
                        events.push((
                            wall_ms,
                            AgentEvent::HookCall {
                                name: name.to_string(),
                                event: event.to_string(),
                                outcome,
                                exit_code,
                                decision,
                            },
                        ));
                    } else {
                        unknown_records += 1;
                        events.push((
                            wall_ms,
                            AgentEvent::Other {
                                raw_type: "system/hook_response".to_string(),
                                raw: None,
                            },
                        ));
                    }
                }
                Some("hook_started") => {}
                _ => {
                    unknown_records += 1;
                    let raw_type = sanitize_raw_type(&type_name("system", &value));
                    events.push((
                        wall_ms,
                        AgentEvent::Other {
                            raw_type,
                            raw: None,
                        },
                    ));
                }
            },
            Some(kind) => {
                unknown_records += 1;
                let raw_type = sanitize_raw_type(&type_name(kind, &value));
                events.push((
                    wall_ms,
                    AgentEvent::Other {
                        raw_type,
                        raw: None,
                    },
                ));
            }
            None => {
                unknown_records += 1;
                events.push((
                    wall_ms,
                    AgentEvent::Other {
                        raw_type: "unparsed_line".to_string(),
                        raw: None,
                    },
                ));
            }
        }
    }

    // Emit one `Turn` row per deduplicated `message.id` with merged output tokens and rate-card estimated cost.
    for response in responses {
        let quality = response.tokens.quality();
        let cost = rate_card.estimate(response.model.as_deref(), &response.tokens);
        let context = response.tokens.context().filter(|_| response.of_session);
        let mut usage = response.tokens.into_usage(UsageScope::Turn, quality);
        usage.model = response.model.filter(|_| response.of_session);
        usage.context_used = context;
        usage.cost = cost;
        events.push((response.wall_ms, AgentEvent::Usage { usage }));
    }

    ParsedTranscript {
        session_id: session_id.unwrap_or_else(|| sanitize_session_id(fallback_session_id)),
        started_ms,
        ended_ms,
        skipped_lines,
        unknown_records,
        events,
    }
}

/// Imports every `*.jsonl` transcript in `folder` for `board`, replacing any prior import of the same session id.
/// Stores figures only; never touches `runs`.
pub fn import_folder(
    store: &Store,
    board: &str,
    folder: &Path,
    imported_ms: u64,
) -> Result<Vec<ImportedSessionInfo>, StoreError> {
    let rate_card = RateCard::shipped();
    let folder_str = folder.to_string_lossy().into_owned();
    let mut imported = Vec::new();
    for path in jsonl_files(folder) {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("session.jsonl")
            .to_string();
        let fallback_id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("session");
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let parsed = parse_transcript(&bytes, fallback_id, &rate_card);
        let info = store_imported_session(
            store,
            board,
            &folder_str,
            &file_name,
            &rate_card.date,
            imported_ms,
            &parsed,
        )?;
        imported.push(info);
    }
    Ok(imported)
}

/// Writes one parsed transcript into the metrics tables and `imported_sessions`, replacing any prior import of it.
pub fn store_imported_session(
    store: &Store,
    board: &str,
    folder: &str,
    file_name: &str,
    rate_card_date: &str,
    imported_ms: u64,
    parsed: &ParsedTranscript,
) -> Result<ImportedSessionInfo, StoreError> {
    let run = import_run_id(board, &parsed.session_id);
    {
        let mut conn = store.connect()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| sql_error("importing a session", e))?;
        delete_run_rows(&tx, &run).map_err(|e| sql_error("replacing an imported session", e))?;
        tx.execute("DELETE FROM imported_sessions WHERE run = ?1", params![run])
            .map_err(|e| sql_error("replacing an imported session", e))?;
        tx.commit()
            .map_err(|e| sql_error("replacing an imported session", e))?;
    }

    if let Some(start_ms) = parsed.started_ms {
        let end_ms = parsed.ended_ms.filter(|&end| end >= start_ms);
        let end_ns = end_ms.map(|end| (end - start_ms) as u64 * 1_000_000);
        let run_span = store.open_span(&NewSpan {
            run: &run,
            phase: None,
            parent: None,
            kind: SpanKind::Run,
            wait: None,
            item: None,
            wall_ms: start_ms,
            ns: 0,
        })?;
        let phase_span = store.open_span(&NewSpan {
            run: &run,
            phase: Some(IMPORTED_PHASE),
            parent: Some(run_span),
            kind: SpanKind::Phase,
            wait: None,
            item: None,
            wall_ms: start_ms,
            ns: 0,
        })?;
        if let (Some(end_ms), Some(end_ns)) = (end_ms, end_ns) {
            store.close_span(phase_span, end_ms, end_ns, Some("imported"))?;
            store.close_span(run_span, end_ms, end_ns, Some("imported"))?;
        }
    }

    let timed: Vec<TimedEvent> = parsed
        .events
        .iter()
        .map(|(ms, event)| (*ms, event))
        .collect();
    if !timed.is_empty() {
        store.record_agent_events(&run, IMPORTED_PHASE, &timed)?;
    }

    let conn = store.connect()?;
    conn.execute(
        "INSERT INTO imported_sessions
         (run, board, session_id, folder, file_name, rate_card_date, imported_ms, skipped_lines, unknown_records)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            run,
            board,
            parsed.session_id,
            folder,
            file_name,
            rate_card_date,
            imported_ms as i64,
            parsed.skipped_lines as i64,
            parsed.unknown_records as i64,
        ],
    )
    .map_err(|e| sql_error("recording an imported session", e))?;

    Ok(ImportedSessionInfo {
        session_id: parsed.session_id.clone(),
        folder: folder.to_string(),
        file_name: file_name.to_string(),
        rate_card_date: rate_card_date.to_string(),
        imported_ms,
        skipped_lines: parsed.skipped_lines,
        unknown_records: parsed.unknown_records,
    })
}

/// Removes all imported sessions and every metrics row belonging to them for `board` in one transaction.
pub fn remove_board_imports(store: &Store, board: &str) -> Result<usize, StoreError> {
    let mut conn = store.connect()?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| sql_error("removing imported sessions", e))?;
    let runs: Vec<String> = {
        let mut stmt = tx
            .prepare("SELECT run FROM imported_sessions WHERE board = ?1")
            .map_err(|e| sql_error("reading imported sessions", e))?;
        let rows = stmt
            .query_map(params![board], |row| row.get(0))
            .map_err(|e| sql_error("reading imported sessions", e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| sql_error("reading imported sessions", e))?
    };
    for run in &runs {
        delete_run_rows(&tx, run).map_err(|e| sql_error("removing imported session metrics", e))?;
    }
    tx.execute(
        "DELETE FROM imported_sessions WHERE board = ?1",
        params![board],
    )
    .map_err(|e| sql_error("removing imported sessions", e))?;
    tx.commit()
        .map_err(|e| sql_error("removing imported sessions", e))?;
    Ok(runs.len())
}

fn delete_run_rows(tx: &Transaction, run: &str) -> rusqlite::Result<()> {
    for table in METRICS_TABLES {
        tx.execute(&format!("DELETE FROM {table} WHERE run = ?1"), params![run])?;
    }
    Ok(())
}

impl Store {
    /// Returns provenance for an imported session by synthetic `run` id, or `None` if it is not an imported session.
    pub fn imported_session(&self, run: &str) -> Result<Option<ImportedSessionInfo>, StoreError> {
        self.connect()?
            .query_row(
                "SELECT session_id, folder, file_name, rate_card_date, imported_ms, skipped_lines, unknown_records
                 FROM imported_sessions WHERE run = ?1",
                params![run],
                |row| {
                    Ok(ImportedSessionInfo {
                        session_id: row.get(0)?,
                        folder: row.get(1)?,
                        file_name: row.get(2)?,
                        rate_card_date: row.get(3)?,
                        imported_ms: row.get::<_, i64>(4)?.max(0) as u64,
                        skipped_lines: row.get::<_, i64>(5)?.max(0) as u64,
                        unknown_records: row.get::<_, i64>(6)?.max(0) as u64,
                    })
                },
            )
            .optional()
            .map_err(|e| sql_error("reading an imported session", e))
    }

    /// Lists imported sessions for `board`, newest first by start time.
    pub fn imported_sessions(&self, board: &str) -> Result<Vec<ImportedSessionSummary>, StoreError> {
        let conn = self.connect()?;
        let mut stmt = conn
            .prepare(
                "SELECT i.run, i.session_id, i.file_name, i.rate_card_date, i.imported_ms,
                        i.skipped_lines, i.unknown_records,
                        (SELECT s.started_wall_ms FROM spans s WHERE s.run = i.run AND s.kind = 'run' LIMIT 1),
                        (SELECT s.ended_wall_ms FROM spans s WHERE s.run = i.run AND s.kind = 'run' LIMIT 1),
                        (SELECT u.model FROM usage_rows u WHERE u.run = i.run AND u.model IS NOT NULL ORDER BY u.id DESC LIMIT 1),
                        (SELECT SUM(u.cost_amount) FROM usage_rows u WHERE u.run = i.run AND u.scope = 'turn' AND u.cost_currency = 'USD')
                 FROM imported_sessions i
                 WHERE i.board = ?1
                 ORDER BY COALESCE(
                     (SELECT s.started_wall_ms FROM spans s WHERE s.run = i.run AND s.kind = 'run' LIMIT 1),
                     i.imported_ms
                 ) DESC, i.session_id ASC",
            )
            .map_err(|e| sql_error("listing imported sessions", e))?;
        let rows = stmt
            .query_map(params![board], |row| {
                Ok(ImportedSessionSummary {
                    run: row.get(0)?,
                    session_id: row.get(1)?,
                    file_name: row.get(2)?,
                    rate_card_date: row.get(3)?,
                    imported_ms: row.get::<_, i64>(4)?.max(0) as u64,
                    skipped_lines: row.get::<_, i64>(5)?.max(0) as u64,
                    unknown_records: row.get::<_, i64>(6)?.max(0) as u64,
                    started_ms: row.get::<_, Option<i64>>(7)?.map(|ms| ms.max(0) as u64),
                    ended_ms: row.get::<_, Option<i64>>(8)?.map(|ms| ms.max(0) as u64),
                    model: row.get(9)?,
                    cost_usd: row.get(10)?,
                })
            })
            .map_err(|e| sql_error("listing imported sessions", e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| sql_error("listing imported sessions", e))
    }
}

/// Builds the `BoardImportsResult` for `board` without reading transcript contents.
pub fn status(store: &Store, board: &str, folder: Option<&Path>) -> Result<BoardImportsResult, StoreError> {
    let rate_card = RateCard::shipped();
    let sessions = store.imported_sessions(board)?;
    let (folder_str, folder_exists, available_files) = match folder {
        Some(path) => (
            path.to_string_lossy().into_owned(),
            path.is_dir(),
            jsonl_files(path).len() as u64,
        ),
        None => (String::new(), false, 0),
    };
    Ok(BoardImportsResult {
        folder: folder_str,
        folder_exists,
        available_files,
        rate_card_date: rate_card.date,
        enabled: !sessions.is_empty(),
        sessions,
    })
}

fn max_opt(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

fn trim_ascii_whitespace(mut bytes: &[u8]) -> &[u8] {
    while let Some((first, rest)) = bytes.split_first() {
        if first.is_ascii_whitespace() {
            bytes = rest;
        } else {
            break;
        }
    }
    while let Some((last, rest)) = bytes.split_last() {
        if last.is_ascii_whitespace() {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

/// Parses an RFC 3339 / ISO-8601 timestamp (`YYYY-MM-DDTHH:MM:SS(.frac)?(Z|±HH:MM)`) into Unix milliseconds.
fn parse_rfc3339_ms(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || (bytes[10] != b'T' && bytes[10] != b' ') {
        return None;
    }
    let digits = |start: usize, end: usize| -> Option<i64> {
        text.get(start..end)?.parse::<i64>().ok()
    };
    let year = digits(0, 4)?;
    let month = digits(5, 7)?;
    let day = digits(8, 10)?;
    let hour = digits(11, 13)?;
    let min = digits(14, 16)?;
    let sec = digits(17, 19)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    let mut rest = &text[19..];
    let mut millis: i64 = 0;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let frac_len = after_dot
            .bytes()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let frac = &after_dot[..frac_len];
        let ms_str: String = frac.chars().take(3).collect();
        if !ms_str.is_empty() {
            let scale = 10_i64.pow((3 - ms_str.len()) as u32);
            millis = ms_str.parse::<i64>().ok()? * scale;
        }
        rest = &after_dot[frac_len..];
    }
    let offset_secs: i64 = if rest == "Z" || rest == "z" {
        0
    } else if let Some(off) = rest.strip_prefix('+').or_else(|| rest.strip_prefix('-')) {
        let sign = if rest.starts_with('-') { -1 } else { 1 };
        let (hh, mm) = if off.len() == 5 && off.as_bytes()[2] == b':' {
            (off[..2].parse::<i64>().ok()?, off[3..5].parse::<i64>().ok()?)
        } else if off.len() == 4 {
            (off[..2].parse::<i64>().ok()?, off[2..4].parse::<i64>().ok()?)
        } else {
            return None;
        };
        sign * (hh * 3600 + mm * 60)
    } else {
        return None;
    };
    let days = days_from_civil(year, month, day);
    let secs = days * 86_400 + hour * 3600 + min * 60 + sec - offset_secs;
    Some(secs * 1000 + millis)
}

/// Howard Hinnant's Gregorian calendar conversion to days since 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
