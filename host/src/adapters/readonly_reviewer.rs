//! Cross-model read-only reviewer adapter (`ts-0330-hq`).
//!
//! Unlocks cross-model adversarial review (e.g., Codex or Gemini CLI reviewing work produced by another model)
//! ahead of Stage 3g's full write-agent policy by scoping this adapter strictly to `readOnly: true` roles under
//! Stage 3f whole-process containment (macOS Seatbelt + loopback egress proxy + post-phase clean-worktree check).
//!
//! ## Safety invariants
//! 1. [`ReadOnlyReviewerAdapter::supports_mutating_roles`] returns `false`, so `Engine::preview` refuses any
//!    mutating (`readOnly: false`) builder/fixer role before anything launches.
//! 2. [`ReadOnlyReviewerAdapter::launch`] also refuses `!request.role.read_only` with [`LaunchError::Invalid`]
//!    as defense in depth, and checks [`refuse_unmet_capabilities`] against declared capabilities.
//! 3. [`seatbelt_profile_for_readonly_reviewer`] renders a Stage 3f SBPL profile routed through the loopback
//!    egress proxy and appends an explicit terminal `(deny file-write* (subpath <worktree>))` rule so the OS
//!    sandbox forbids worktree writes regardless of CLI behavior.

use collide_core::adapter::{
    AgentAdapter, AgentSession, CommandSpec, ConfigPath, ConfigRoot, EnvStrip, ExitInfo, Finished,
    LaunchError, LaunchRequest, LaunchSpec, PhaseFailure, PhaseOutcome, ReplayError, SessionRef,
    StampedEvent, Step, evidence_tail, refuse_unmet_capabilities,
};
use collide_core::agent::{
    AgentEvent, Asks, Capabilities, ContextOptions, FinalReportSource, McpServers, ModelSelect,
    PermissionHost, PermissionReply, PreToolHook, SessionResume, SessionStart, Support,
    SystemPrompt, ToolKind, TurnEndReason, UsageReport,
};
use collide_core::journal::JournalRecord;
use collide_core::replay::{Replayable, replay_records};
use collide_core::seatbelt::{SeatbeltConfig, SeatbeltError, render_profile};
use collide_core::shim::ExitEnd;
use serde_json::Value;
use std::collections::BTreeMap;

/// Supported external CLI tools for cross-model `readOnly` review roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReadOnlyReviewerKind {
    /// OpenAI Codex CLI (`codex exec --sandbox read-only --json ...`).
    Codex,
    /// Google Gemini CLI (`gemini -p "" --output-format stream-json --approval-mode plan ...`).
    Gemini,
}

impl ReadOnlyReviewerKind {
    /// Agent identifier as referenced by pack role `agent:` fields.
    pub fn agent_name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Gemini => "gemini",
        }
    }

    /// Default executable name on `PATH`.
    pub fn default_program(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Gemini => "gemini",
        }
    }

    /// Default egress hosts needed by this CLI provider when contained behind the Stage 3f egress proxy.
    pub fn default_egress_hosts(self) -> &'static [&'static str] {
        match self {
            Self::Codex => &["api.openai.com", "chatgpt.com"],
            Self::Gemini => &[
                "generativelanguage.googleapis.com",
                "oauth2.googleapis.com",
                "cloudcode-pa.googleapis.com",
            ],
        }
    }

    /// Environment scrubbing rules: strip nested tool variables and keep only this provider's own auth keys.
    pub fn env_strip(self) -> EnvStrip {
        match self {
            Self::Codex => EnvStrip {
                names: Vec::new(),
                prefixes: vec!["CODEX_".to_string()],
                keep_names: vec!["OPENAI_API_KEY".to_string()],
                keep_prefixes: vec!["OPENAI_".to_string()],
            },
            Self::Gemini => EnvStrip {
                names: Vec::new(),
                prefixes: vec!["GEMINI_CLI_".to_string()],
                keep_names: vec![
                    "GEMINI_API_KEY".to_string(),
                    "GOOGLE_API_KEY".to_string(),
                ],
                keep_prefixes: vec!["GEMINI_".to_string(), "GOOGLE_".to_string()],
            },
        }
    }
}

/// Stateless [`AgentAdapter`] for read-only cross-model reviewer CLIs (Codex or Gemini).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadOnlyReviewerAdapter {
    kind: ReadOnlyReviewerKind,
    program_override: Option<String>,
}

impl ReadOnlyReviewerAdapter {
    pub fn new(kind: ReadOnlyReviewerKind) -> Self {
        Self {
            kind,
            program_override: None,
        }
    }

    pub fn codex() -> Self {
        Self::new(ReadOnlyReviewerKind::Codex)
    }

    pub fn gemini() -> Self {
        Self::new(ReadOnlyReviewerKind::Gemini)
    }

    /// Overrides the spawned executable path (useful for custom installs or fake-binary contract tests).
    pub fn with_program(mut self, program: impl Into<String>) -> Self {
        self.program_override = Some(program.into());
        self
    }

    pub fn kind(&self) -> ReadOnlyReviewerKind {
        self.kind
    }

    pub fn program(&self) -> &str {
        self.program_override
            .as_deref()
            .unwrap_or_else(|| self.kind.default_program())
    }
}

impl AgentAdapter for ReadOnlyReviewerAdapter {
    fn supports_mutating_roles(&self) -> bool {
        false
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            headless_stream: Support::Yes,
            permission_host: PermissionHost {
                support: Support::No,
                deny_message: Support::No,
                input_at_request: Support::No,
                request_reason: Support::No,
            },
            session_resume: SessionResume::None,
            background: Support::No,
            budget_native: Support::No,
            system_prompt: SystemPrompt::None,
            tool_allowlist: Support::No,
            named_agent: Support::No,
            usage_report: UsageReport {
                support: Support::No,
                granularity: Vec::new(),
                cost: Support::No,
                cache_write_tiers: Support::No,
                context: Support::No,
                quality: None,
            },
            limit_signal: Support::No,
            compaction_events: Support::No,
            hook_events: Support::No,
            refusal_source: Support::No,
            strict_config: Support::No,
            context_options: ContextOptions {
                support: Support::No,
                compact_at: Support::No,
                bash_output_max: Support::No,
                mcp_output_max: Support::No,
            },
            model_select: ModelSelect::Launch,
            take_over: Support::No,
            mcp_servers: McpServers {
                support: Support::No,
                stdio: Support::No,
                http: Support::No,
                sse: Support::No,
            },
            asks: Asks::Never,
            own_sandbox: Support::No,
            pre_tool_hook: PreToolHook::None,
        }
    }

    fn launch(&self, request: &LaunchRequest) -> Result<LaunchSpec, LaunchError> {
        if !request.role.read_only {
            return Err(LaunchError::Invalid {
                message: format!(
                    "`{}` adapter is scoped strictly to `readOnly: true` review roles; mutating role `{}` is refused until Stage 3g write-agent policy lands",
                    self.kind.agent_name(),
                    request.role_name
                ),
            });
        }

        if let Err(mut refusals) = refuse_unmet_capabilities(
            self.kind.agent_name(),
            &self.capabilities(),
            &request.role.require,
        ) {
            return Err(LaunchError::Capability(refusals.remove(0)));
        }

        let mut argv = vec![self.program().to_string()];
        match self.kind {
            ReadOnlyReviewerKind::Codex => {
                argv.extend([
                    "exec".to_string(),
                    "--sandbox".to_string(),
                    "read-only".to_string(),
                    "--json".to_string(),
                ]);
                if let Some(model) = &request.model {
                    argv.push("--model".to_string());
                    argv.push(model.adapter_id().to_string());
                }
                // Read prompt from stdin (`send_turn`).
                argv.push("-".to_string());
            }
            ReadOnlyReviewerKind::Gemini => {
                argv.extend([
                    "-p".to_string(),
                    String::new(),
                    "--output-format".to_string(),
                    "stream-json".to_string(),
                    "--approval-mode".to_string(),
                    "plan".to_string(),
                ]);
                if let Some(model) = &request.model {
                    argv.push("--model".to_string());
                    argv.push(model.adapter_id().to_string());
                }
            }
        }

        let mut env = BTreeMap::new();
        env.insert("COLLIDE_READONLY_REVIEWER".to_string(), "1".to_string());
        env.insert(
            "COLLIDE_REVIEWER_AGENT".to_string(),
            self.kind.agent_name().to_string(),
        );
        if let Some(model) = &request.model {
            env.insert("COLLIDE_REVIEWER_MODEL".to_string(), model.name.clone());
        }

        Ok(LaunchSpec {
            argv,
            env,
            env_strip: self.kind.env_strip(),
            cwd: request.cwd.clone(),
        })
    }

    fn session(&self, request: &LaunchRequest) -> Box<dyn AgentSession + Send> {
        let session_id = match &request.session {
            SessionStart::Assign { uuid } => Some(uuid.clone()),
            SessionStart::Resume { id } => Some(id.clone()),
            SessionStart::AgentAssigned {} => None,
        };
        Box::new(ReadOnlyReviewerSession::new(self.kind, session_id))
    }

    fn config_paths(&self) -> Vec<ConfigPath> {
        match self.kind {
            ReadOnlyReviewerKind::Codex => vec![
                ConfigPath {
                    root: ConfigRoot::Repo,
                    pattern: ".codex/**".to_string(),
                },
                ConfigPath {
                    root: ConfigRoot::Repo,
                    pattern: "AGENTS.md".to_string(),
                },
            ],
            ReadOnlyReviewerKind::Gemini => vec![
                ConfigPath {
                    root: ConfigRoot::Repo,
                    pattern: ".gemini/**".to_string(),
                },
                ConfigPath {
                    root: ConfigRoot::Repo,
                    pattern: "GEMINI.md".to_string(),
                },
            ],
        }
    }

    fn interactive_command(&self, _session: &SessionRef) -> Option<CommandSpec> {
        None
    }
}

/// Renders a Stage 3f Seatbelt profile hardened for a read-only reviewer:
/// 1. Starts from [`render_profile`] (default-deny writes/network, read-deny secrets, loopback egress proxy).
/// 2. Appends a terminal `(deny file-write* (subpath "<worktree>"))` rule (Seatbelt last-rule-wins) so the
///    reviewer process can never mutate files inside the worktree even if the external CLI has a sandbox bug.
pub fn seatbelt_profile_for_readonly_reviewer(
    config: &SeatbeltConfig,
) -> Result<String, SeatbeltError> {
    let mut sbpl = render_profile(config)?;
    let worktree = config
        .plan
        .worktree
        .to_str()
        .ok_or_else(|| SeatbeltError::UnsafePath {
            context: "readonly-worktree",
            path: config.plan.worktree.display().to_string(),
        })?;
    let escaped = worktree.replace('\\', "\\\\").replace('"', "\\\"");
    sbpl.push_str("\n; Read-only reviewer enforcement: forbid all writes inside worktree\n");
    sbpl.push_str(&format!("(deny file-write* (subpath \"{escaped}\"))\n"));
    Ok(sbpl)
}

/// Sans-IO [`AgentSession`] for [`ReadOnlyReviewerAdapter`].
#[derive(Debug, Clone)]
pub struct ReadOnlyReviewerSession {
    kind: ReadOnlyReviewerKind,
    session_id: Option<String>,
    bound: bool,
    turn_sent: bool,
    cancelled: bool,
    turn_ended: bool,
    final_report_emitted: bool,
    explicit_result: Option<String>,
    chunks: Vec<String>,
    mutating_tool_attempted: bool,
}

impl ReadOnlyReviewerSession {
    pub fn new(kind: ReadOnlyReviewerKind, session_id: Option<String>) -> Self {
        Self {
            kind,
            session_id,
            bound: false,
            turn_sent: false,
            cancelled: false,
            turn_ended: false,
            final_report_emitted: false,
            explicit_result: None,
            chunks: Vec::new(),
            mutating_tool_attempted: false,
        }
    }

    pub fn kind(&self) -> ReadOnlyReviewerKind {
        self.kind
    }

    fn parse_json_line(&mut self, value: &Value, wall_ns: u64) -> Vec<StampedEvent> {
        let mut events = Vec::new();
        let event_type = value.get("type").and_then(Value::as_str).unwrap_or("");

        // Capture agent-assigned session/thread id when present.
        if !self.bound {
            if let Some(id) = value
                .get("thread_id")
                .or_else(|| value.get("session_id"))
                .and_then(Value::as_str)
            {
                self.session_id = Some(id.to_string());
                self.bound = true;
                events.push(StampedEvent {
                    wall_ns: Some(wall_ns),
                    event: AgentEvent::SessionBound { id: id.to_string() },
                });
            }
        }

        match event_type {
            // Codex JSONL: {"type":"item.completed","item":{"type":"agent_message","text":"..."}}
            "item.completed" | "item.updated" => {
                if let Some(item) = value.get("item") {
                    let item_type = item.get("type").and_then(Value::as_str).unwrap_or("");
                    match item_type {
                        "agent_message" | "message" => {
                            if let Some(text) = item.get("text").and_then(Value::as_str) {
                                if !text.is_empty() {
                                    self.chunks.push(text.to_string());
                                    events.push(StampedEvent {
                                        wall_ns: Some(wall_ns),
                                        event: AgentEvent::Message {
                                            text: text.to_string(),
                                        },
                                    });
                                }
                            }
                        }
                        "file_change" | "patch" | "write_file" => {
                            self.mutating_tool_attempted = true;
                            let id = item
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or("mutating-tool")
                                .to_string();
                            events.push(StampedEvent {
                                wall_ns: Some(wall_ns),
                                event: AgentEvent::ToolCall {
                                    id,
                                    tool: Some(item_type.to_string()),
                                    kind: ToolKind::Edit,
                                    input: Some(item.clone()),
                                },
                            });
                        }
                        "command_execution" | "tool_call" => {
                            let id = item
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or("tool-call")
                                .to_string();
                            events.push(StampedEvent {
                                wall_ns: Some(wall_ns),
                                event: AgentEvent::ToolCall {
                                    id,
                                    tool: Some(item_type.to_string()),
                                    kind: ToolKind::Execute,
                                    input: Some(item.clone()),
                                },
                            });
                        }
                        _ => {}
                    }
                }
            }
            // Codex completion marker.
            "turn.completed" => {
                self.turn_ended = true;
                let empty = self.chunks.is_empty() && self.explicit_result.is_none();
                events.push(StampedEvent {
                    wall_ns: Some(wall_ns),
                    event: AgentEvent::TurnEnd {
                        reason: TurnEndReason::EndTurn {},
                        cancel_requested: self.cancelled,
                        empty,
                    },
                });
            }
            // Gemini stream-json assistant message chunk: {"type":"message","role":"assistant","content":"..."}
            "message" => {
                let role = value
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or("assistant");
                if role == "assistant" || role == "model" {
                    if let Some(text) = value
                        .get("content")
                        .or_else(|| value.get("text"))
                        .and_then(Value::as_str)
                    {
                        if !text.is_empty() {
                            self.chunks.push(text.to_string());
                            events.push(StampedEvent {
                                wall_ns: Some(wall_ns),
                                event: AgentEvent::Message {
                                    text: text.to_string(),
                                },
                            });
                        }
                    }
                }
            }
            // Gemini / generic explicit final result: {"type":"result","response":"..."} or {"type":"result","result":"..."}
            "result" => {
                if let Some(text) = value
                    .get("response")
                    .or_else(|| value.get("result"))
                    .and_then(Value::as_str)
                {
                    self.explicit_result = Some(text.to_string());
                    self.final_report_emitted = true;
                    events.push(StampedEvent {
                        wall_ns: Some(wall_ns),
                        event: AgentEvent::FinalReport {
                            text: text.to_string(),
                            source: FinalReportSource::ResultField,
                        },
                    });
                }
                self.turn_ended = true;
                let empty = self.chunks.is_empty() && self.explicit_result.is_none();
                events.push(StampedEvent {
                    wall_ns: Some(wall_ns),
                    event: AgentEvent::TurnEnd {
                        reason: TurnEndReason::EndTurn {},
                        cancel_requested: self.cancelled,
                        empty,
                    },
                });
            }
            // Gemini tool use record: detect forbidden write tools.
            "tool_use" => {
                let tool_name = value
                    .get("tool_name")
                    .or_else(|| value.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                let lower = tool_name.to_ascii_lowercase();
                let kind = if lower.contains("write")
                    || lower.contains("edit")
                    || lower.contains("replace")
                    || lower.contains("delete")
                {
                    self.mutating_tool_attempted = true;
                    ToolKind::Edit
                } else if lower.contains("read") || lower.contains("glob") || lower.contains("grep")
                {
                    ToolKind::Read
                } else {
                    ToolKind::Other
                };
                let id = value
                    .get("tool_id")
                    .or_else(|| value.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("tool-use")
                    .to_string();
                events.push(StampedEvent {
                    wall_ns: Some(wall_ns),
                    event: AgentEvent::ToolCall {
                        id,
                        tool: Some(tool_name.to_string()),
                        kind,
                        input: value.get("parameters").cloned(),
                    },
                });
            }
            _ => {
                if !event_type.is_empty() {
                    events.push(StampedEvent {
                        wall_ns: Some(wall_ns),
                        event: AgentEvent::Other {
                            raw_type: event_type.to_string(),
                            raw: Some(value.clone()),
                        },
                    });
                }
            }
        }

        events
    }
}

impl Replayable for ReadOnlyReviewerSession {
    fn note_written(&mut self, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() {
            return Err("empty write record in read-only reviewer journal".to_string());
        }
        self.turn_sent = true;
        Ok(())
    }

    fn read_line(&mut self, line: &[u8], wall_ns: u64) -> Step {
        self.feed(line, wall_ns)
    }
}

impl AgentSession for ReadOnlyReviewerSession {
    fn start(&mut self) -> Step {
        let mut events = Vec::new();
        if !self.bound {
            if let Some(id) = self.session_id.clone() {
                self.bound = true;
                events.push(StampedEvent {
                    wall_ns: None,
                    event: AgentEvent::SessionBound { id },
                });
            }
        }
        Step {
            events,
            writes: Vec::new(),
        }
    }

    fn feed(&mut self, line: &[u8], wall_ns: u64) -> Step {
        let Ok(raw) = std::str::from_utf8(line) else {
            return Step::default();
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Step::default();
        }
        let events = match serde_json::from_str::<Value>(trimmed) {
            Ok(value) if value.is_object() => self.parse_json_line(&value, wall_ns),
            _ => {
                self.chunks.push(trimmed.to_string());
                vec![StampedEvent {
                    wall_ns: Some(wall_ns),
                    event: AgentEvent::Message {
                        text: trimmed.to_string(),
                    },
                }]
            }
        };
        Step {
            events,
            writes: Vec::new(),
        }
    }

    fn send_turn(&mut self, text: &str) -> Step {
        self.turn_sent = true;
        let mut payload = text.as_bytes().to_vec();
        if !payload.ends_with(b"\n") {
            payload.push(b'\n');
        }
        Step {
            events: Vec::new(),
            writes: vec![payload],
        }
    }

    fn answer(&mut self, _request_id: &str, _reply: PermissionReply) -> Step {
        // Read-only reviewer sessions never host interactive permission prompts.
        Step::default()
    }

    fn cancel(&mut self) -> Step {
        self.cancelled = true;
        Step::default()
    }

    fn finish(&mut self, exit: &ExitInfo) -> Finished {
        let Some(record) = &exit.record else {
            return Finished {
                step: Step::default(),
                outcome: PhaseOutcome::Lost,
                evidence: evidence_tail(&exit.stderr_tail),
            };
        };

        if self.cancelled {
            return Finished {
                step: Step::default(),
                outcome: PhaseOutcome::Stopped,
                evidence: None,
            };
        }

        if self.mutating_tool_attempted {
            return Finished {
                step: Step::default(),
                outcome: PhaseOutcome::Failed {
                    cause: PhaseFailure::Blocked {
                        reason: Some(
                            "read-only reviewer attempted a mutating file tool".to_string(),
                        ),
                    },
                },
                evidence: evidence_tail(&exit.stderr_tail),
            };
        }

        let exited_ok = matches!(record.end, ExitEnd::Exited { code: 0 });
        if !exited_ok {
            return Finished {
                step: Step::default(),
                outcome: PhaseOutcome::Failed {
                    cause: PhaseFailure::Api { status: None },
                },
                evidence: evidence_tail(&exit.stderr_tail),
            };
        }

        let report_text = self.explicit_result.clone().or_else(|| {
            if self.chunks.is_empty() {
                None
            } else {
                Some(self.chunks.join("\n"))
            }
        });

        let Some(text) = report_text else {
            return Finished {
                step: Step::default(),
                outcome: PhaseOutcome::Failed {
                    cause: PhaseFailure::NoResult,
                },
                evidence: evidence_tail(&exit.stderr_tail),
            };
        };

        let mut events = Vec::new();
        if !self.final_report_emitted {
            self.final_report_emitted = true;
            events.push(StampedEvent {
                wall_ns: None,
                event: AgentEvent::FinalReport {
                    text,
                    source: FinalReportSource::Reconstructed,
                },
            });
        }
        if !self.turn_ended {
            self.turn_ended = true;
            events.push(StampedEvent {
                wall_ns: None,
                event: AgentEvent::TurnEnd {
                    reason: TurnEndReason::EndTurn {},
                    cancel_requested: false,
                    empty: false,
                },
            });
        }

        Finished {
            step: Step {
                events,
                writes: Vec::new(),
            },
            outcome: PhaseOutcome::Ended,
            evidence: None,
        }
    }

    fn replay(&mut self, records: &[JournalRecord]) -> Result<Step, ReplayError> {
        replay_records(self, records)
    }
}
