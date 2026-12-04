//! The flags of the person's own Claude settings that change how a run asks (ts-0256-jw; 0.3, The run preview's
//! flags), each with a plain sentence for the mode the run is in. They are what `run.guard` returns, so a launch shows
//! them before anything starts.
//!
//! A flag holds a name and a sentence: the rule, the mode, the hook's name or the `env` name, and never a value or a
//! hook's command ([`UserConfig`] holds none). What each sentence says is what the snapshot's settings do for that
//! tool in that mode ([`super::sandbox_settings`]):
//!
//! - `contained` allows `Bash` (inside the sandbox) and `Edit` and `Write` in the worktree; any other tool asks;
//! - `ask_everything` drops all three, so a command and an edit ask, and any other tool asks too;
//! - a rule of the person's own settings is in force whichever the snapshot says, since `--setting-sources user`
//!   loads the file (a `deny` of Collide's own, and its hook's, still win: S15 R3);
//! - `--permission-mode default` is on every launch line ([`super::launch::FIXED_ARGV`]), so the person's
//!   `defaultMode` never applies (`ts-0243-zv`, measured).

use super::user_config::{EnvFlagKind, HookFlag, UserConfig};
use collide_core::guard_mode::GuardMode;
use collide_core::owner::{UserFlag, UserFlagKind};

/// The flags for `config` in a run of `mode`: allow rules, then the default mode, then the hooks, then the secret
/// `env` names, each group sorted by name.
pub fn user_flags(config: &UserConfig, mode: GuardMode) -> Vec<UserFlag> {
    let mut flags = Vec::new();
    for rule in &config.allow_rules {
        flags.push(flag(UserFlagKind::AllowRule, rule, allow_rule(rule, mode)));
    }
    if let Some(chosen) = config.default_mode.as_deref().filter(|m| *m != "default") {
        flags.push(flag(
            UserFlagKind::DefaultMode,
            chosen,
            format!(
                "Your default mode `{chosen}` does not apply: Collide starts each run in its own mode."
            ),
        ));
    }
    let mut hooks: Vec<&str> = config
        .hooks
        .iter()
        .filter(|hook| hook.flag == Some(HookFlag::PreToolUse))
        .map(|hook| hook.name.as_str())
        .collect();
    hooks.sort_unstable();
    hooks.dedup();
    for name in hooks {
        flags.push(flag(UserFlagKind::Hook, name, hook(name, mode)));
    }
    for env in config
        .env_flags
        .iter()
        .filter(|env| env.kind == EnvFlagKind::Secret)
    {
        flags.push(flag(
            UserFlagKind::SecretEnv,
            &env.name,
            format!(
                "Your settings set `{}`. Collide blanks it for this run.",
                env.name
            ),
        ));
    }
    flags
}

fn flag(kind: UserFlagKind, name: &str, sentence: String) -> UserFlag {
    UserFlag {
        kind,
        name: name.to_string(),
        sentence,
    }
}

/// The tool a rule names: the text before its `(`.
fn tool_of(rule: &str) -> &str {
    rule.split('(').next().unwrap_or(rule).trim()
}

fn allow_rule(rule: &str, mode: GuardMode) -> String {
    match (tool_of(rule), mode) {
        ("Bash", GuardMode::AskEverything) => format!(
            "Your allow rule `{rule}` lets those commands run without asking you. They still run fenced in."
        ),
        ("Bash", GuardMode::Contained) => format!(
            "Your allow rule `{rule}`: in Contained, commands run without asking anyway. \
             It matters when a run asks everything."
        ),
        ("Edit" | "Write" | "MultiEdit" | "NotebookEdit", GuardMode::AskEverything) => format!(
            "Your allow rule `{rule}` lets those edits run without asking you, \
             even in Ask everything."
        ),
        ("Edit" | "Write" | "MultiEdit" | "NotebookEdit", GuardMode::Contained) => format!(
            "Your allow rule `{rule}`: in Contained, edits in the worktree run without asking anyway. \
             The rule also covers what it names outside the worktree."
        ),
        _ => format!("Your allow rule `{rule}` lets that tool run without asking you."),
    }
}

fn hook(name: &str, mode: GuardMode) -> String {
    match mode {
        GuardMode::AskEverything => format!(
            "Your hook `{name}` runs before tool calls. \
             In Ask everything it can let a command through before Collide asks you."
        ),
        GuardMode::Contained => format!(
            "Your hook `{name}` runs before tool calls. In Contained, Collide's fence still holds over it."
        ),
    }
}
