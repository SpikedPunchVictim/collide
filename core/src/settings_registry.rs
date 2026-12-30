//! The registry of Collide's own settings (0.7, Settings): one entry per key, with its JSON type and range, its
//! default and the three flags that say how the layers treat it. It is data. The layers that apply it
//! (`settings_layers`), `collide config get` and `collide config set` are Stage 4a's later items.
//!
//! The flags (0.7, Layers and sources):
//! - `overridable`: the user's value wins over the repo's, because the setting is a fact about one machine;
//! - `repo_only`: the key describes the repo and is refused in the user's file and in a user profile;
//! - `per_user`: the key is the user's by nature and is refused in the repo's file.
//!
//! A key is never `repo_only` together with another flag, and a `per_user` key is never `overridable`, as a pack's
//! setting may not be (`repoOnly` with `overridable` or `secret` is refused at load). The tests hold the list.
//!
//! The keys are the ones [`crate::settings::ConfigFile`] can hold in `ask`, `disk`, `claude`, `ui_tools`, `run` and
//! `power`. The
//! settings of later stages (the concurrency cap, the metrics level, retention, default aliases) are added by the
//! stage that builds them. `agents.<id>.<field>` has rules of its own and is not here.

use crate::guard_mode::{GUARD_MODE_KEY, GuardMode};
use crate::run_hosts::RUN_HOSTS_KEY;
use crate::run_write_paths::RUN_WRITE_PATHS_KEY;
use crate::settings::{MAX_TIMEOUT_S, MIN_BATTERY_FLOOR_PCT, MIN_TIMEOUT_S, MIN_UI_TOOLS_PORT};
use serde_json::{Value, json};

/// The key of the per-board keep list of the scrub (0.2, The base environment).
pub const ENV_KEEP_KEY: &str = "run.env_keep";

/// The key that keeps the machine awake while runs are live (ts-0337-aw).
pub const STAY_AWAKE_KEY: &str = "power.stay_awake";

/// The key of the battery charge under which the machine is no longer kept awake on battery power (ts-0337-aw).
pub const BATTERY_FLOOR_KEY: &str = "power.battery_floor_pct";

/// The smallest `disk.floor_gib`, in GiB.
pub const MIN_FLOOR_GIB: u64 = 1;

/// The JSON type of a setting's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    String,
    Boolean,
    Integer,
    Number,
    /// A list of text. Its schema holds `items` (each a non-empty text); a key of this type has no default.
    StringList,
}

impl ValueType {
    /// The name JSON Schema gives the type.
    pub fn as_str(self) -> &'static str {
        match self {
            ValueType::String => "string",
            ValueType::Boolean => "boolean",
            ValueType::Integer => "integer",
            ValueType::Number => "number",
            ValueType::StringList => "array",
        }
    }
}

/// The value a key has when no layer sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingDefault {
    Boolean(bool),
    Integer(i64),
    Text(&'static str),
}

/// One setting of Collide's own. `min` and `max` are the inclusive range of a whole number, and are `None` for a
/// key that has none. `one_of` is the closed set of words a text key may hold, and is empty for a key that takes any.
/// `default` is `None` for a key with no value of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollideSetting {
    /// `section.key`, as the file nests it.
    pub key: &'static str,
    pub value_type: ValueType,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub one_of: &'static [&'static str],
    pub default: Option<SettingDefault>,
    pub overridable: bool,
    pub repo_only: bool,
    pub per_user: bool,
}

impl CollideSetting {
    /// The default as the JSON value a file would hold, or `None`.
    pub fn default_value(&self) -> Option<Value> {
        self.default.map(|default| match default {
            SettingDefault::Boolean(value) => json!(value),
            SettingDefault::Integer(value) => json!(value),
            SettingDefault::Text(value) => json!(value),
        })
    }
}

/// Collide's own settings, in the order the layers and `collide config get` list them.
pub const COLLIDE_SETTINGS: &[CollideSetting] = &[
    // The agent entry the ask box uses. A person's choice, so never in a repo file.
    CollideSetting {
        key: "ask.agent",
        value_type: ValueType::String,
        min: None,
        max: None,
        one_of: &[],
        default: None,
        overridable: false,
        repo_only: false,
        per_user: true,
    },
    // No default of its own: each agent entry has one (0.7, Agent entries).
    CollideSetting {
        key: "ask.timeout_s",
        value_type: ValueType::Integer,
        min: Some(MIN_TIMEOUT_S as i64),
        max: Some(MAX_TIMEOUT_S as i64),
        one_of: &[],
        default: None,
        overridable: true,
        repo_only: false,
        per_user: false,
    },
    // No cap unless a layer sets one.
    CollideSetting {
        key: "ask.budget_usd",
        value_type: ValueType::Number,
        min: None,
        max: None,
        one_of: &[],
        default: None,
        overridable: false,
        repo_only: false,
        per_user: false,
    },
    // How much free disk a machine keeps, a fact about the machine.
    CollideSetting {
        key: "disk.floor_gib",
        value_type: ValueType::Integer,
        min: Some(MIN_FLOOR_GIB as i64),
        max: None,
        one_of: &[],
        default: Some(SettingDefault::Integer(5)),
        overridable: true,
        repo_only: false,
        per_user: false,
    },
    // Whether to fetch the published `claude` version for the version chip.
    CollideSetting {
        key: "claude.check_published",
        value_type: ValueType::Boolean,
        min: None,
        max: None,
        one_of: &[],
        default: Some(SettingDefault::Boolean(true)),
        overridable: false,
        repo_only: false,
        per_user: true,
    },
    // The loopback port of the UI-tools endpoint: the app picks it at its first start and keeps it, so a client's
    // snippet stays right. A fact about one machine, never in a repo file.
    CollideSetting {
        key: "ui_tools.port",
        value_type: ValueType::Integer,
        min: Some(MIN_UI_TOOLS_PORT as i64),
        max: Some(u16::MAX as i64),
        one_of: &[],
        default: None,
        overridable: false,
        repo_only: false,
        per_user: true,
    },
    // How much a run's agent asks (0.3): the user default in the user's file, one board's in the user's file for it. A
    // repo's value would decide for every developer how much their runs ask, so it is never in a repo file.
    CollideSetting {
        key: GUARD_MODE_KEY,
        value_type: ValueType::String,
        min: None,
        max: None,
        one_of: &GUARD_MODE_WORDS,
        default: Some(SettingDefault::Text("contained")),
        overridable: false,
        repo_only: false,
        per_user: true,
    },
    // Names a run's agent keeps although the scrub would remove them (0.2). The user's default and one board's, both in
    // the user's files: a committed list would hand the person's secrets to every agent that clones the repo.
    CollideSetting {
        key: ENV_KEEP_KEY,
        value_type: ValueType::StringList,
        min: None,
        max: None,
        one_of: &[],
        default: None,
        overridable: false,
        repo_only: false,
        per_user: true,
    },
    // Hosts a run of the board's may reach without asking, besides the pack's own (0.7, Run guardrail keys). In the
    // user's files only: a repo that listed its own hosts could open the way out for a planted test.
    CollideSetting {
        key: RUN_HOSTS_KEY,
        value_type: ValueType::StringList,
        min: None,
        max: None,
        one_of: &[],
        default: None,
        overridable: false,
        repo_only: false,
        per_user: true,
    },
    // Folders a run of the board's may write in besides its worktree and temp folder: a project's fixed `/tmp` folders
    // (0.7, Run guardrail keys). In the user's files only: a repo that listed its own would widen its own sandbox.
    CollideSetting {
        key: RUN_WRITE_PATHS_KEY,
        value_type: ValueType::StringList,
        min: None,
        max: None,
        one_of: &[],
        default: None,
        overridable: false,
        repo_only: false,
        per_user: true,
    },
    // Keep the machine from idle sleep while runs are live (ts-0337-aw). Off by default, and the user's only: whether
    // one machine stays awake is its owner's call.
    CollideSetting {
        key: STAY_AWAKE_KEY,
        value_type: ValueType::Boolean,
        min: None,
        max: None,
        one_of: &[],
        default: Some(SettingDefault::Boolean(false)),
        overridable: false,
        repo_only: false,
        per_user: true,
    },
    // The battery charge under which staying awake stops while on battery power, with 3% of hysteresis (ts-0337-aw).
    CollideSetting {
        key: BATTERY_FLOOR_KEY,
        value_type: ValueType::Integer,
        min: Some(MIN_BATTERY_FLOOR_PCT as i64),
        max: Some(100),
        one_of: &[],
        default: Some(SettingDefault::Integer(MIN_BATTERY_FLOOR_PCT as i64)),
        overridable: false,
        repo_only: false,
        per_user: true,
    },
];

/// The words `run.guard_mode` may hold: [`GuardMode::as_str`] of each mode.
const GUARD_MODE_WORDS: [&str; 2] = [GuardMode::ALL[0].as_str(), GuardMode::ALL[1].as_str()];

impl CollideSetting {
    /// The registry's type and range as a JSON Schema, so a value from a profile is checked as a pack's is.
    pub fn schema(&self) -> Value {
        let mut schema = json!({ "type": self.value_type.as_str() });
        if let Some(min) = self.min {
            schema["minimum"] = json!(min);
        }
        if let Some(max) = self.max {
            schema["maximum"] = json!(max);
        }
        if !self.one_of.is_empty() {
            schema["enum"] = json!(self.one_of);
        }
        if self.value_type == ValueType::StringList {
            schema["items"] = json!({ "type": "string", "minLength": 1 });
        }
        schema
    }
}

/// The first part of every key Collide owns: `agents`, `questions`, `ask`, `disk`, `claude`, `ui_tools`, `run` and
/// `power`. A pack may not take one as its name, because `<pack>.<key>` would then name two things.
pub fn collide_roots() -> Vec<&'static str> {
    let mut roots = vec![AGENTS_ROOT, QUESTIONS_ROOT];
    for setting in COLLIDE_SETTINGS {
        let root = setting.key.split('.').next().unwrap_or(setting.key);
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// The root of the agent entries (`agents.<id>.<field>`), which have rules of their own and are not in the registry.
pub const AGENTS_ROOT: &str = "agents";

/// The root of `questions.keep.<source>`, which is keyed per source and has rules of its own.
pub const QUESTIONS_ROOT: &str = "questions";

/// The entry for `key` (`disk.floor_gib`), or `None` for a key that is not one of Collide's own.
pub fn collide_setting(key: &str) -> Option<&'static CollideSetting> {
    COLLIDE_SETTINGS.iter().find(|setting| setting.key == key)
}

/// The keys the user's value wins for (0.7: a slow local model is a fact about one machine). The others a repo file
/// sets win over the user's.
pub fn overridable_keys() -> Vec<&'static str> {
    COLLIDE_SETTINGS
        .iter()
        .filter(|setting| setting.overridable)
        .map(|setting| setting.key)
        .collect()
}

/// The keys a repo `config.yaml` may set: every one that is not per user.
pub fn repo_file_keys() -> Vec<&'static str> {
    COLLIDE_SETTINGS
        .iter()
        .filter(|setting| !setting.per_user)
        .map(|setting| setting.key)
        .collect()
}
