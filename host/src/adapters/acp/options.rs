//! The data an ACP session is built from. A session holds all of it itself, so a session rebuilt from the journal has
//! the first prompt it must have written (it is not queued by a `send_turn` that a restart would lose).

use collide_core::agent::UsageQuality;
use serde_json::{Value, json};
use std::path::PathBuf;

/// One MCP server the agent is asked to connect to in `session/new`. ACP defines three kinds; `sse` is left out until
/// something uses it. The shapes are the schema's, so a caller cannot send one the agent rejects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpServer {
    /// A server reached over HTTP. `headers` are sent with every request.
    Http {
        name: String,
        url: String,
        headers: Vec<(String, String)>,
    },
    /// A server the agent starts itself. `env` is added to the agent's own environment for it.
    Stdio {
        name: String,
        command: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
}

impl McpServer {
    /// The server as `session/new` carries it. A stdio server has no `type`, as the schema has it.
    pub fn to_json(&self) -> Value {
        match self {
            McpServer::Http { name, url, headers } => json!({
                "type": "http", "name": name, "url": url, "headers": pairs(headers)
            }),
            McpServer::Stdio {
                name,
                command,
                args,
                env,
            } => json!({
                "name": name, "command": command, "args": args, "env": pairs(env)
            }),
        }
    }
}

/// ACP writes a header and an environment variable as `{ "name": ..., "value": ... }`.
fn pairs(pairs: &[(String, String)]) -> Value {
    pairs
        .iter()
        .map(|(name, value)| json!({ "name": name, "value": value }))
        .collect()
}

/// Optional in-session policy for ACP `session/request_permission` requests (used by Antigravity so never-list
/// commands are always denied immediately and `--away` runs proceed without stalling on safe worktree calls).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AutoPermission {
    #[default]
    None,
    Antigravity {
        read_only: bool,
        away: bool,
        /// Optional phase output directory where a `read_only` role is still permitted to write its reports.
        allowed_write_dir: Option<PathBuf>,
    },
}

/// What a session needs to know: where the agent works, what its first turn says, and the servers it may use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpOptions {
    /// The working folder, sent as `cwd` in `session/new`. ACP wants an absolute path as text; a path that is not
    /// valid UTF-8 is sent with its bytes replaced, as JSON has no other way to carry it.
    pub cwd: PathBuf,
    /// The first turn, written when `session/new` has answered.
    pub first_prompt: String,
    /// The servers for `session/new`; none by default.
    pub mcp_servers: Vec<McpServer>,
    /// The model the request names, as the agent knows it (`ModelRef::adapter_id`). It is data for a JSON-RPC body
    /// only: it is in no argument, variable or file name, so it needs no safe token. `None` keeps the agent's own.
    pub model: Option<String>,
    /// The quality the profile claims for the agent's usage figures. `Unreported` when the profile says nothing.
    pub usage_quality: UsageQuality,
    /// Whether the profile says the agent's `outputTokens` already include its thought tokens.
    pub output_includes_thoughts: bool,
    /// The session needs HTTP MCP servers (the ask does, ts-0208-dx): `initialize` is the probe, and an agent that does
    /// not say `mcpCapabilities.http` is `true` gets no `session/new`.
    pub require_http_mcp: bool,
    /// Optional automatic permission policy (Antigravity never-list + `--away` handling).
    pub auto_permission: AutoPermission,
}

impl AcpOptions {
    /// Options with no MCP servers and no model.
    pub fn new(cwd: impl Into<PathBuf>, first_prompt: impl Into<String>) -> Self {
        Self {
            cwd: cwd.into(),
            first_prompt: first_prompt.into(),
            mcp_servers: Vec::new(),
            model: None,
            usage_quality: UsageQuality::Unreported,
            output_includes_thoughts: false,
            require_http_mcp: false,
            auto_permission: AutoPermission::None,
        }
    }

    /// The same options with an automatic permission policy.
    pub fn with_auto_permission(mut self, policy: AutoPermission) -> Self {
        self.auto_permission = policy;
        self
    }

    /// The same options with these servers.
    pub fn with_mcp_servers(mut self, servers: Vec<McpServer>) -> Self {
        self.mcp_servers = servers;
        self
    }

    /// The same options that ask the agent for this model after `session/new`.
    pub fn with_model(mut self, id: impl Into<String>) -> Self {
        self.model = Some(id.into());
        self
    }

    /// The same options that refuse an agent whose `initialize` does not say it takes HTTP MCP servers.
    pub fn requiring_http_mcp(mut self) -> Self {
        self.require_http_mcp = true;
        self
    }

    /// The same options with the profile's claims about usage.
    pub fn with_usage(mut self, quality: UsageQuality, output_includes_thoughts: bool) -> Self {
        self.usage_quality = quality;
        self.output_includes_thoughts = output_includes_thoughts;
        self
    }
}
