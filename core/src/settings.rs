//! Collide's settings files and the agent entries (0.7, Settings and Agent entries; 0.9; Stage 2, Contracts).
//!
//! [`ConfigFile`] is `.collide/config.yaml` (committed, in the trust hash) and, the same shape, the user's
//! `~/.config/collide/config.yaml`. It holds Collide's own settings, `agents`, `ask`, `disk`, `claude`, `ui_tools`,
//! `run` and `power`, and the pack settings (`config:`, pack name, then key, then value, as a profile writes them). The keys of `ask`,
//! `disk`, `claude`, `ui_tools`, `run` and `power` are listed, with their ranges, defaults and flags, in
//! [`crate::settings_registry`].
//!
//! The checks are pure functions over a parsed file. Reading the layers (the schema defaults, the user's file, the
//! repo's file, the run's profile), merging them, checking a pack's values against its schema, and the keychain
//! are Stage 4a's. What lives here is each rule that needs only one file:
//! - [`check_config_file`]: the range of `timeout_s` and the minimum of `disk.floor_gib` and `ui_tools.port`, which
//!   agent kinds need a `command`, a budget on a kind that cannot enforce one, a literal secret in `env`, and an ACP
//!   agent's refused flags;
//! - [`repo_file_refusals`]: which keys a repo `config.yaml` may not set (0.7, Layers and sources), as data
//!   ([`crate::settings_registry::repo_file_keys`]) and as a function over a parsed file;
//! - [`secrets_in_file`]: a `secret: true` pack key written in either file.
//!
//! A tool kind other than `read` and `search` does not parse: [`ToolKind`] has two variants, so the load error
//! names the key.

use crate::guard_mode::GUARD_MODE_KEY;
use crate::profile::RoleConfig;
use crate::questions::QuestionsKeep;
use crate::run_hosts::{HostProblem, RUN_HOSTS_KEY, check_host};
use crate::run_write_paths::{RUN_WRITE_PATHS_KEY, WritePathProblem, check_write_path};
use crate::settings_registry::{
    BATTERY_FLOOR_KEY, ENV_KEEP_KEY, MIN_FLOOR_GIB, STAY_AWAKE_KEY, repo_file_keys,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::net::IpAddr;

/// The shortest timeout an agent may have, in seconds (0.7: "every agent has one: 5 to 1800").
pub const MIN_TIMEOUT_S: u64 = 5;

/// The longest timeout an agent may have, in seconds.
pub const MAX_TIMEOUT_S: u64 = 1800;

/// The timeout of an agent that no layer gives one (0.7: the built-in entry has 180 s).
pub const DEFAULT_TIMEOUT_S: u64 = 180;

/// The id of the one built-in agent entry: Claude Code with haiku (0.7, Agent entries).
pub const BUILTIN_AGENT_ID: &str = "claude-haiku";

/// A name that, at the end of an `env` variable's name, marks it as a secret (0.7, Secrets are names).
pub const SECRET_NAME_ENDINGS: [&str; 4] = ["KEY", "TOKEN", "SECRET", "PASSWORD"];

/// Whether an `env` variable's name reads as a secret: it ends in `KEY`, `TOKEN`, `SECRET` or `PASSWORD`, in any case
/// (0.7, Secrets are names). A suffix match, so `MONKEY` reads as one and `KEYBOARD` does not: a false positive asks
/// the person to use `secrets`, and a false negative would leak.
pub fn is_secret_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    SECRET_NAME_ENDINGS.iter().any(|end| upper.ends_with(end))
}

/// What an agent runs as. The variants carry plain comments, not doc comments, so the schema stays a bare enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AgentKind {
    // Claude Code, launched by Collide. The only kind that enforces a budget.
    ClaudeCode,
    // An ACP agent such as opencode, launched by Collide from `command` and `args`.
    Acp,
    // An agent the user runs. Collide launches nothing.
    External,
}

impl AgentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AgentKind::ClaudeCode => "claude-code",
            AgentKind::Acp => "acp",
            AgentKind::External => "external",
        }
    }
}

/// A tool kind an agent may use. v0 accepts only these two: any other kind is a load error that names the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    Read,
    Search,
}

/// One entry of `agents:`. Every key is optional, because a layer may change the built-in entry field by field
/// (0.7); a file's entry for any other id must name its `kind` ([`SettingsError::MissingKind`]).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<AgentKind>,
    /// The program an ACP agent starts. Required for `kind: acp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// An ACP agent's arguments. `--mdns`, `--cors` and a `--hostname` that is not loopback are refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    /// A model name for Claude Code (`haiku`), or an opaque id for ACP (`ollama/qwen2.5:7b`, 0.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Which Claude settings the agent tool reads: `none`, or `user` for "use my Claude config" (0.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<RoleConfig>,
    /// Folders it may read. `<board root>` stands for the board's default line root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<ToolKind>>,
    /// Collide's timeout for one ask, in seconds: 5 to 1800.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 5, max = 1800))]
    pub timeout_s: Option<u64>,
    /// An optional cap on the spend of one ask. Claude Code only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    /// Environment for the child. A literal value under a name that ends in `KEY`, `TOKEN`, `SECRET` or
    /// `PASSWORD` is refused: use `secrets`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<BTreeMap<String, String>>,
    /// Environment variable to the name of an item in the OS keychain. A reference, never a value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secrets: Option<BTreeMap<String, String>>,
    /// The day the person acknowledged that this agent is not confined (`YYYY-MM-DD`): its own settings let it write
    /// and run commands, as Test this agent found (0.7, The probe for confinement; ts-0209-kb). With it, an ask may
    /// use an agent whose last test was red. The user's files only: the repo's file may not set it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledged_unconfined: Option<String>,
}

/// A key of an [`AgentEntry`], as the file writes it.
pub const AGENT_KEYS: [&str; 12] = [
    "kind",
    "command",
    "args",
    "model",
    "config",
    "read",
    "tools",
    "timeout_s",
    "budget_usd",
    "env",
    "secrets",
    "acknowledged_unconfined",
];

impl AgentEntry {
    /// The keys this entry sets, in the order of [`AGENT_KEYS`].
    pub fn keys_set(&self) -> Vec<&'static str> {
        let set = [
            self.kind.is_some(),
            self.command.is_some(),
            self.args.is_some(),
            self.model.is_some(),
            self.config.is_some(),
            self.read.is_some(),
            self.tools.is_some(),
            self.timeout_s.is_some(),
            self.budget_usd.is_some(),
            self.env.is_some(),
            self.secrets.is_some(),
            self.acknowledged_unconfined.is_some(),
        ];
        AGENT_KEYS
            .into_iter()
            .zip(set)
            .filter_map(|(key, is_set)| is_set.then_some(key))
            .collect()
    }
}

/// `ask:`. `agent` names the entry the ask box uses. `budget_usd` and `timeout_s` are the defaults for every
/// ask, and the only keys a repo file may set here.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 5, max = 1800))]
    pub timeout_s: Option<u64>,
}

impl Ask {
    fn is_empty(&self) -> bool {
        *self == Ask::default()
    }

    /// The keys this block sets, as `ask.<key>`.
    pub fn keys_set(&self) -> Vec<&'static str> {
        let mut keys = Vec::new();
        if self.agent.is_some() {
            keys.push("ask.agent");
        }
        if self.budget_usd.is_some() {
            keys.push("ask.budget_usd");
        }
        if self.timeout_s.is_some() {
            keys.push("ask.timeout_s");
        }
        keys
    }
}

/// `disk:`. `floor_gib` is the free space under which Collide pauses runs, in GiB.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiskSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub floor_gib: Option<u64>,
}

impl DiskSettings {
    fn is_empty(&self) -> bool {
        *self == DiskSettings::default()
    }
}

/// `claude:`. `check_published` turns the fetch of the published `claude` version off (0.3). A per-user key.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClaudeSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_published: Option<bool>,
}

impl ClaudeSettings {
    fn is_empty(&self) -> bool {
        *self == ClaudeSettings::default()
    }
}

/// The smallest `ui_tools.port`: the ports under it are privileged.
pub const MIN_UI_TOOLS_PORT: u16 = 1024;

/// `ui_tools:`. `port` is the loopback port of the UI-tools endpoint (0.2). The app picks it on its first start and
/// keeps it here, so a client's snippet stays right. A per-user key.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiToolsSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1024, max = 65535))]
    pub port: Option<u16>,
}

impl UiToolsSettings {
    fn is_empty(&self) -> bool {
        *self == UiToolsSettings::default()
    }
}

/// The smallest `power.battery_floor_pct`: under 10% the machine is left to sleep whatever a run needs (ts-0337-aw).
pub const MIN_BATTERY_FLOOR_PCT: u8 = 10;

/// `power:` (ts-0337-aw). `stay_awake` keeps the machine from idle sleep while one or more runs are live (off by
/// default); `battery_floor_pct` is the battery charge under which that stops while on battery power, from 10 to 100,
/// 10 when unset. Per-user keys: whether one machine stays awake is its owner's call, never a repo's.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PowerSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stay_awake: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 10, max = 100))]
    pub battery_floor_pct: Option<u8>,
}

impl PowerSettings {
    fn is_empty(&self) -> bool {
        *self == PowerSettings::default()
    }
}

/// `questions:` (0.7, 0.8; ts-0392-wd). `keep` maps a source name to where run questions and their answers are kept:
/// `notes`, `items`, `local`, or `none`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuestionsSettings {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keep: BTreeMap<String, String>,
}

impl QuestionsSettings {
    fn is_empty(&self) -> bool {
        *self == QuestionsSettings::default()
    }
}

/// `run:`. `guard_mode` is the run's guard mode: `contained` or `ask_everything` (0.3, 0.7). In the user's file it is
/// the default for every board, and in the user's file for one board it is that board's. It is text here and
/// checked against the registry's closed set, so the problem names the key and the allowed values. A per-user key:
/// the repo's file may not set it. `env_keep` is the names of environment variables a run's agent keeps although the
/// scrub would remove them (0.2); it is the user's file only, like `guard_mode`, because a committed list would hand
/// the person's secrets to agents. `hosts` is the board's hosts a run may reach without asking (0.7), besides its
/// pack's; the user's files only, because a repo that listed its own could open the way out for a planted test.
/// `write_paths` is a project's fixed `/tmp` folders a run may write in (0.7); the user's files only, because a repo
/// that listed its own would widen its own sandbox.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_keep: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_paths: Option<Vec<String>>,
}

impl RunSettings {
    fn is_empty(&self) -> bool {
        *self == RunSettings::default()
    }
}

/// `.collide/config.yaml` and `~/.config/collide/config.yaml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfigFile {
    /// One entry per agent id. Only the user's file may hold these (0.7).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub agents: BTreeMap<String, AgentEntry>,
    #[serde(default, skip_serializing_if = "Ask::is_empty")]
    pub ask: Ask,
    #[serde(default, skip_serializing_if = "DiskSettings::is_empty")]
    pub disk: DiskSettings,
    #[serde(default, skip_serializing_if = "ClaudeSettings::is_empty")]
    pub claude: ClaudeSettings,
    #[serde(default, skip_serializing_if = "UiToolsSettings::is_empty")]
    pub ui_tools: UiToolsSettings,
    #[serde(default, skip_serializing_if = "RunSettings::is_empty")]
    pub run: RunSettings,
    #[serde(default, skip_serializing_if = "PowerSettings::is_empty")]
    pub power: PowerSettings,
    #[serde(default, skip_serializing_if = "QuestionsSettings::is_empty")]
    pub questions: QuestionsSettings,
    /// Pack settings: pack name, then key, then value. A pack's schema checks each value (Stage 4a), and a key
    /// the pack marks `secret: true` is refused here ([`secrets_in_file`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub config: BTreeMap<String, BTreeMap<String, Value>>,
}

impl ConfigFile {
    /// This file with `value` at `path` (`["ask", "timeout_s"]`, `["config", "ferry", "lanePool"]`), read back as a
    /// settings file, so a path or a value the file cannot hold is an error and the file is not changed.
    pub fn with_value(&self, path: &[&str], value: Value) -> Result<ConfigFile, String> {
        let Some((last, parents)) = path.split_last() else {
            return Err("there is no key to set".into());
        };
        let mut root = serde_json::to_value(self).map_err(|error| error.to_string())?;
        let mut at = &mut root;
        for part in parents {
            at = at
                .as_object_mut()
                .ok_or_else(|| format!("`{}` is not a section", path.join(".")))?
                .entry(*part)
                .or_insert_with(|| json!({}));
        }
        at.as_object_mut()
            .ok_or_else(|| format!("`{}` is not a section", path.join(".")))?
            .insert((*last).to_string(), value);
        serde_json::from_value(root).map_err(|error| format!("`{}`: {error}", path.join(".")))
    }

    /// The keys of Collide's own settings this file sets (`ask`, `disk`, `claude`, `ui_tools` and `run`; not `agents`
    /// or `config`), as `section.key`.
    pub fn collide_keys_set(&self) -> Vec<&'static str> {
        let mut keys = self.ask.keys_set();
        if self.disk.floor_gib.is_some() {
            keys.push("disk.floor_gib");
        }
        if self.claude.check_published.is_some() {
            keys.push("claude.check_published");
        }
        if self.ui_tools.port.is_some() {
            keys.push("ui_tools.port");
        }
        if self.run.guard_mode.is_some() {
            keys.push(GUARD_MODE_KEY);
        }
        if self.run.env_keep.is_some() {
            keys.push(ENV_KEEP_KEY);
        }
        if self.run.hosts.is_some() {
            keys.push(RUN_HOSTS_KEY);
        }
        if self.run.write_paths.is_some() {
            keys.push(RUN_WRITE_PATHS_KEY);
        }
        if self.power.stay_awake.is_some() {
            keys.push(STAY_AWAKE_KEY);
        }
        if self.power.battery_floor_pct.is_some() {
            keys.push(BATTERY_FLOOR_KEY);
        }
        keys
    }
}

impl ConfigFile {
    /// The value this file sets for the Collide key `key` (`disk.floor_gib`), as JSON. `None` when it is not set, or
    /// is not one of Collide's own keys.
    pub fn collide_value(&self, key: &str) -> Option<Value> {
        match key {
            "ask.agent" => self.ask.agent.as_ref().map(|value| json!(value)),
            "ask.timeout_s" => self.ask.timeout_s.map(|value| json!(value)),
            "ask.budget_usd" => self.ask.budget_usd.map(|value| json!(value)),
            "disk.floor_gib" => self.disk.floor_gib.map(|value| json!(value)),
            "claude.check_published" => self.claude.check_published.map(|value| json!(value)),
            "ui_tools.port" => self.ui_tools.port.map(|value| json!(value)),
            GUARD_MODE_KEY => self.run.guard_mode.as_ref().map(|value| json!(value)),
            ENV_KEEP_KEY => self.run.env_keep.as_ref().map(|value| json!(value)),
            RUN_HOSTS_KEY => self.run.hosts.as_ref().map(|value| json!(value)),
            RUN_WRITE_PATHS_KEY => self.run.write_paths.as_ref().map(|value| json!(value)),
            STAY_AWAKE_KEY => self.power.stay_awake.map(|value| json!(value)),
            BATTERY_FLOOR_KEY => self.power.battery_floor_pct.map(|value| json!(value)),
            _ => None,
        }
    }
}

/// The built-in entry, written as 0.7 shows it with every field it has. The first settings layer holds it, and the
/// user's file may change it field by field.
pub fn builtin_agents() -> BTreeMap<String, AgentEntry> {
    BTreeMap::from([(
        BUILTIN_AGENT_ID.to_string(),
        AgentEntry {
            kind: Some(AgentKind::ClaudeCode),
            model: Some("haiku".into()),
            config: Some(RoleConfig::None),
            read: Some(vec!["<board root>".into()]),
            tools: Some(vec![ToolKind::Read, ToolKind::Search]),
            timeout_s: Some(DEFAULT_TIMEOUT_S),
            ..AgentEntry::default()
        },
    )])
}

/// Why a settings file is refused. The load names the key.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsError {
    /// An `agents` key that is empty.
    EmptyAgentId,
    /// An entry other than the built-in one with no `kind`: nothing below it supplies one.
    MissingKind { id: String },
    /// `kind: acp` with no `command`.
    AcpWithoutCommand { id: String },
    /// A `timeout_s` outside [`MIN_TIMEOUT_S`] to [`MAX_TIMEOUT_S`]. `key` is `agents.<id>.timeout_s` or
    /// `ask.timeout_s`.
    TimeoutOutOfRange { key: String, value: u64 },
    /// A `budget_usd` on an entry whose kind cannot enforce one: only Claude Code can.
    BudgetNotEnforceable { id: String, kind: AgentKind },
    /// An `env` line with a secret-looking name and a literal value.
    LiteralSecretInEnv { id: String, name: String },
    /// An ACP argument that is refused. `reason` says why.
    RefusedAcpArg {
        id: String,
        arg: String,
        reason: &'static str,
    },
    /// `ask.agent` that is empty.
    EmptyAskAgent,
    /// A pack name in `config:` that is empty.
    EmptyConfigPack,
    /// An `acknowledged_unconfined` that is not a date as `YYYY-MM-DD`.
    NotADate { id: String, value: String },
    /// A whole-number setting under its minimum, as `disk.floor_gib: 0`.
    BelowMinimum {
        key: &'static str,
        value: u64,
        min: u64,
    },
    /// An entry of `run.hosts` that is not a host name (the entry is read in lower case, as a run reads it).
    BadHost { host: String, problem: HostProblem },
    /// An entry of `run.write_paths` that is not an absolute path ending in `**`.
    BadWritePath {
        entry: String,
        problem: WritePathProblem,
    },
    /// An entry of `questions.keep` with an empty source name or an unknown value.
    BadQuestionsKeep { source: String, value: String },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingsError::EmptyAgentId => write!(f, "`agents` has an entry with no id"),
            SettingsError::MissingKind { id } => write!(
                f,
                "`agents.{id}.kind` is missing; only `{BUILTIN_AGENT_ID}` has a built-in kind"
            ),
            SettingsError::AcpWithoutCommand { id } => {
                write!(f, "`agents.{id}.command` is missing; `kind: acp` needs one")
            }
            SettingsError::TimeoutOutOfRange { key, value } => write!(
                f,
                "`{key}: {value}` is outside {MIN_TIMEOUT_S} to {MAX_TIMEOUT_S} seconds"
            ),
            SettingsError::BudgetNotEnforceable { id, kind } => write!(
                f,
                "`agents.{id}.budget_usd`: a `{}` agent cannot enforce a budget; only Claude Code can, \
                 and the others get a timeout only",
                kind.as_str()
            ),
            SettingsError::LiteralSecretInEnv { id, name } => write!(
                f,
                "`agents.{id}.env.{name}` holds a literal value under a secret-looking name; \
                 use `secrets` and a keychain item"
            ),
            SettingsError::RefusedAcpArg { id, arg, reason } => {
                write!(f, "`agents.{id}.args`: `{arg}` is refused: {reason}")
            }
            SettingsError::EmptyAskAgent => write!(f, "`ask.agent` is empty"),
            SettingsError::EmptyConfigPack => write!(f, "`config:` has an entry with no pack name"),
            SettingsError::NotADate { id, value } => write!(
                f,
                "`agents.{id}.acknowledged_unconfined: {value}` is not a date written as YYYY-MM-DD"
            ),
            SettingsError::BelowMinimum { key, value, min } => {
                write!(f, "`{key}: {value}` is under the minimum of {min}")
            }
            SettingsError::BadHost { host, problem } => {
                write!(f, "`{RUN_HOSTS_KEY}`: {host:?} {problem}")
            }
            SettingsError::BadWritePath { entry, problem } => {
                write!(f, "`{RUN_WRITE_PATHS_KEY}`: {entry:?} {problem}")
            }
            SettingsError::BadQuestionsKeep { source, value } => {
                if source.trim().is_empty() {
                    write!(f, "`questions.keep` has an entry with no source name")
                } else {
                    write!(
                        f,
                        "`questions.keep.{source}`: `{value}` must be one of notes, items, local, none"
                    )
                }
            }
        }
    }
}

impl std::error::Error for SettingsError {}

fn is_loopback_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// The arguments of an ACP agent that Collide refuses (0.3, An ACP agent's listener): `--mdns`, any `--cors`, and
/// a `--hostname` whose value is not a loopback address. Both `--flag value` and `--flag=value` are read. Returns
/// each refused argument with the reason, in order.
pub fn refused_acp_args(args: &[String]) -> Vec<(String, &'static str)> {
    const MDNS: &str = "it announces the agent on the local network";
    const CORS: &str = "it opens the agent's listener to web pages";
    const HOST: &str = "the hostname must be a loopback address";
    let mut refused = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--mdns" || arg.starts_with("--mdns=") {
            refused.push((arg.to_string(), MDNS));
        } else if arg == "--cors" || arg.starts_with("--cors=") {
            refused.push((arg.to_string(), CORS));
        } else if arg == "--hostname" {
            let value = args.get(index + 1).map(String::as_str);
            if !value.is_some_and(is_loopback_host) {
                refused.push((
                    format!("{arg} {}", value.unwrap_or("")).trim().to_string(),
                    HOST,
                ));
            }
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--hostname=")
            && !is_loopback_host(value)
        {
            refused.push((arg.to_string(), HOST));
        }
        index += 1;
    }
    refused
}

/// Whether `text` is a calendar date written `YYYY-MM-DD`.
fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let [year, month, day] = parts[..] else {
        return false;
    };
    let digits =
        |part: &str, width: usize| part.len() == width && part.bytes().all(|b| b.is_ascii_digit());
    if !(digits(year, 4) && digits(month, 2) && digits(day, 2)) {
        return false;
    }
    let (year, month, day): (u32, u32, u32) = (
        year.parse().unwrap_or(0),
        month.parse().unwrap_or(0),
        day.parse().unwrap_or(0),
    );
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
}

fn check_timeout(key: String, value: Option<u64>, errors: &mut Vec<SettingsError>) {
    if let Some(value) = value
        && !(MIN_TIMEOUT_S..=MAX_TIMEOUT_S).contains(&value)
    {
        errors.push(SettingsError::TimeoutOutOfRange { key, value });
    }
}

fn check_agent(id: &str, entry: &AgentEntry, errors: &mut Vec<SettingsError>) {
    if id.trim().is_empty() {
        errors.push(SettingsError::EmptyAgentId);
    }
    if entry.kind.is_none() && id != BUILTIN_AGENT_ID {
        errors.push(SettingsError::MissingKind { id: id.into() });
    }
    if entry.kind == Some(AgentKind::Acp)
        && entry
            .command
            .as_deref()
            .is_none_or(|command| command.trim().is_empty())
    {
        errors.push(SettingsError::AcpWithoutCommand { id: id.into() });
    }
    check_timeout(format!("agents.{id}.timeout_s"), entry.timeout_s, errors);
    if let Some(kind) = entry.kind
        && kind != AgentKind::ClaudeCode
        && entry.budget_usd.is_some()
    {
        errors.push(SettingsError::BudgetNotEnforceable {
            id: id.into(),
            kind,
        });
    }
    for (name, value) in entry.env.iter().flatten() {
        if !value.is_empty() && is_secret_name(name) {
            errors.push(SettingsError::LiteralSecretInEnv {
                id: id.into(),
                name: name.clone(),
            });
        }
    }
    if let Some(value) = &entry.acknowledged_unconfined
        && !is_date(value)
    {
        errors.push(SettingsError::NotADate {
            id: id.into(),
            value: value.clone(),
        });
    }
    if entry.kind == Some(AgentKind::Acp) {
        for (arg, reason) in refused_acp_args(entry.args.as_deref().unwrap_or_default()) {
            errors.push(SettingsError::RefusedAcpArg {
                id: id.into(),
                arg,
                reason,
            });
        }
    }
}

/// The refusals of the `agents` entries of one file, in the order of their ids ([`check_config_file`] adds the rest).
pub fn check_agents(file: &ConfigFile) -> Vec<SettingsError> {
    let mut errors = Vec::new();
    for (id, entry) in &file.agents {
        check_agent(id, entry, &mut errors);
    }
    errors
}

/// Checks one settings file on its own, whichever file it is. Returns every refusal: the entries in the order of
/// their ids, then `ask`, then `disk`, then `config:`. Which keys the file's place allows is
/// [`repo_file_refusals`]; whether `ask.agent` names an entry, and every merged value, is Stage 4a's.
pub fn check_config_file(file: &ConfigFile) -> Result<(), Vec<SettingsError>> {
    let mut errors = check_agents(file);
    if file
        .ask
        .agent
        .as_deref()
        .is_some_and(|agent| agent.trim().is_empty())
    {
        errors.push(SettingsError::EmptyAskAgent);
    }
    check_timeout("ask.timeout_s".into(), file.ask.timeout_s, &mut errors);
    if let Some(value) = file.disk.floor_gib
        && value < MIN_FLOOR_GIB
    {
        errors.push(SettingsError::BelowMinimum {
            key: "disk.floor_gib",
            value,
            min: MIN_FLOOR_GIB,
        });
    }
    if let Some(pct) = file.power.battery_floor_pct
        && pct < MIN_BATTERY_FLOOR_PCT
    {
        errors.push(SettingsError::BelowMinimum {
            key: BATTERY_FLOOR_KEY,
            value: u64::from(pct),
            min: u64::from(MIN_BATTERY_FLOOR_PCT),
        });
    }
    if let Some(port) = file.ui_tools.port
        && port < MIN_UI_TOOLS_PORT
    {
        errors.push(SettingsError::BelowMinimum {
            key: "ui_tools.port",
            value: u64::from(port),
            min: u64::from(MIN_UI_TOOLS_PORT),
        });
    }
    for host in file.run.hosts.iter().flatten() {
        if let Err(problem) = check_host(&host.to_lowercase()) {
            errors.push(SettingsError::BadHost {
                host: host.clone(),
                problem,
            });
        }
    }
    for entry in file.run.write_paths.iter().flatten() {
        if let Err(problem) = check_write_path(entry) {
            errors.push(SettingsError::BadWritePath {
                entry: entry.clone(),
                problem,
            });
        }
    }
    for (source, value) in &file.questions.keep {
        if source.trim().is_empty() || QuestionsKeep::parse(value).is_none() {
            errors.push(SettingsError::BadQuestionsKeep {
                source: source.clone(),
                value: value.clone(),
            });
        }
    }
    if file.config.keys().any(|pack| pack.trim().is_empty()) {
        errors.push(SettingsError::EmptyConfigPack);
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// A key a repo `config.yaml` set and may not: the load refuses the file and names the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoFileRefusal {
    /// `agents.<id>.<field>` (`agents.<id>` for an entry that sets nothing) or `ask.agent`.
    pub key: String,
}

impl fmt::Display for RepoFileRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the repo's config may not set `{}`: only {} are a team's to set, because a committed \
             agent would be code that Collide runs on the strength of a trust prompt, and a per-user \
             key is one person's",
            self.key,
            repo_file_keys()
                .iter()
                .map(|key| format!("`{key}`"))
                .collect::<Vec<_>>()
                .join(", ")
        )?;
        if self.key == GUARD_MODE_KEY {
            write!(
                f,
                "; a repo's run mode would decide for every developer how much their runs ask"
            )?;
        }
        if self.key == ENV_KEEP_KEY {
            write!(
                f,
                "; a committed list of variables to keep would hand the person's secrets to agents"
            )?;
        }
        if self.key == RUN_HOSTS_KEY {
            write!(
                f,
                "; a repo that listed its own hosts could open the way out for a test it planted"
            )?;
        }
        if self.key == RUN_WRITE_PATHS_KEY {
            write!(
                f,
                "; a repo that listed its own write paths would widen its own sandbox"
            )?;
        }
        Ok(())
    }
}

impl std::error::Error for RepoFileRefusal {}

/// The keys of a repo `config.yaml` that it may not set, one refusal each: every field of every `agents` entry, and
/// every key of Collide's own that the registry marks per user (`ask.agent`, `claude.check_published`,
/// `run.guard_mode`, `run.env_keep`, `run.hosts`, `run.write_paths`). A budget that
/// later reaches an agent which cannot enforce one is no load error (0.7), and is not looked at here.
pub fn repo_file_refusals(file: &ConfigFile) -> Vec<RepoFileRefusal> {
    let mut refusals = Vec::new();
    for (id, entry) in &file.agents {
        let fields = entry.keys_set();
        if fields.is_empty() {
            refusals.push(RepoFileRefusal {
                key: format!("agents.{id}"),
            });
        }
        for field in fields {
            refusals.push(RepoFileRefusal {
                key: format!("agents.{id}.{field}"),
            });
        }
    }
    let allowed = repo_file_keys();
    refusals.extend(
        file.collide_keys_set()
            .into_iter()
            .filter(|key| !allowed.contains(key))
            .map(|key| RepoFileRefusal { key: key.into() }),
    );
    refusals
}

/// A `secret: true` pack key found in a settings file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretInFile {
    pub pack: String,
    pub key: String,
}

impl fmt::Display for SecretInFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`config.{}.{}` is a secret and may not be in a settings file; \
             set it with `collide config set --secret`",
            self.pack, self.key
        )
    }
}

impl std::error::Error for SecretInFile {}

/// The keys of `file.config` that a pack marked `secret: true` (0.7, Secrets). `secret_keys` holds each secret
/// key as `(pack, key)`: reading them from the packs' `config:` schemas is Stage 4a's. Both files are checked the
/// same way, and a secret in either is a load error.
pub fn secrets_in_file(
    file: &ConfigFile,
    secret_keys: &BTreeSet<(String, String)>,
) -> Vec<SecretInFile> {
    file.config
        .iter()
        .flat_map(|(pack, keys)| keys.keys().map(move |key| (pack, key)))
        .filter(|(pack, key)| secret_keys.contains(&((*pack).clone(), (*key).clone())))
        .map(|(pack, key)| SecretInFile {
            pack: pack.clone(),
            key: key.clone(),
        })
        .collect()
}
