//! The launch line (0.3, v0 ships one adapter, Claude, for runs; measured by S1 on 2.1.323). What is fixed about it is
//! declared here as constants; [`launch_spec`] builds the rest from a role and a phase.
//!
//! ```text
//! claude -p --input-format stream-json --output-format stream-json --verbose --include-hook-events
//!   --session-id <uuid>                       # `Assign`; a resumed phase passes --resume <uuid> instead
//!   --permission-prompts host --permission-prompt-tool stdio
//!   --permission-mode default                 # in both guard modes; never `auto` or `bypassPermissions` (0.3)
//!   --model <model.name> --max-budget-usd <budget left for this phase>
//!   --agents <snapshot>/agents.json --agent collide-<pack>-<role>
//!   --setting-sources user --settings <snapshot>/settings.json
//!   --mcp-config <snapshot>/mcp.json --strict-mcp-config
//!   --disallowed-tools <scheduling, worktree and messaging tools, but the ones the role allows>
//!   --allowed-tools Bash(collide:*)           # a `collide` command in Bash needs no answer from the host
//!   [--add-dir <the folder the phase starts in> [--plugin-dir <snapshot>/plugins/repo-skills]]   # worktree
//! ```
//!
//! The `--add-dir` part is the role's `repo_instructions` (`worktree`, the default; `none` leaves it off). It comes
//! with one variable ([`super::instructions::ADD_DIR_VAR`]), and the plugin only when the snapshot holds it and
//! [`PLUGIN_ON_THE_LINE`] is on.
//!
//! Prompt text never appears in argv or in `ps`: the definitions go in a file, the first turn on stdin.
//!
//! | tag | function | what it does |
//! |---|---|---|
//! | `claude: launch line` | [`launch_spec`] | argv, env, working directory and the variables to strip |

use super::env_strip;
use super::instructions::{
    ADD_DIR_VAR, PLUGIN_NAME, PLUGIN_ON_THE_LINE, PLUGINS_DIR, skills_plugin_dir,
};
use collide_core::adapter::{LaunchError, LaunchRequest, LaunchSpec};
use collide_core::agent::SessionStart;
use collide_core::pack::Role;
use collide_core::profile::{RepoInstructions, RoleConfig};
use collide_core::resolve::is_safe_token;
use std::collections::BTreeMap;

/// The words of the line that never change, in order: `-p`, the stream formats, `--verbose` (without it `-p` with
/// stream-json output exits 1), `--include-hook-events` (without it a failed hook leaves no event), `--replay-user-messages` (the line that
/// says a message was read, `sp-0014-mt`), the host as the
/// permission prompter (`--permission-prompt-tool stdio` is the Agent SDK's own protocol: without it every prompt is
/// denied), `--permission-mode default` and `--strict-mcp-config`. The mode is on every launch: it beat a
/// `defaultMode: auto` in settings (S15 P3, measured), and Collide never passes `auto` or `bypassPermissions` (0.3).
pub const FIXED_ARGV: [&str; 15] = [
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-hook-events",
    "--replay-user-messages",
    "--permission-prompts",
    "host",
    "--permission-prompt-tool",
    "stdio",
    "--permission-mode",
    "default",
    "--strict-mcp-config",
];

/// The tools disallowed unless a role asks for one (owner, 2026-11-13; measured S1): they start work the owner cannot
/// see, or move the session out of its workspace. They are the value of `--disallowed-tools`.
pub const DISALLOWED_TOOLS: [&str; 8] = [
    "CronCreate",
    "ScheduleWakeup",
    "RemoteTrigger",
    "PushNotification",
    "EnterWorktree",
    "ExitWorktree",
    "Workflow",
    "SendMessage",
];

/// The rule of `--allowed-tools` (ts-0140-gk): a `collide` command in an agent's Bash is allowed by Claude Code's own
/// rule matching, which splits a compound command, so a headless run can file a follow-up. Any other command is a
/// permission prompt to the host, as before.
pub const ALLOWED_TOOLS: [&str; 1] = ["Bash(collide:*)"];

/// The files of the line's snapshot that the line names.
pub const AGENTS_FILE: &str = "agents.json";
pub const SETTINGS_FILE: &str = "settings.json";
pub const MCP_FILE: &str = "mcp.json";

/// The variable a role's `compact_at` sets (until the contract test shows `--autocompact` agrees with it). The smallest
/// window is [`COMPACT_AT_FLOOR`]; an unusable value is ignored with no warning, so a value under it is refused.
pub const COMPACT_AT_VAR: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";

/// The variable a role's `bash_output_max` sets, in characters (default 30,000).
pub const BASH_OUTPUT_MAX_VAR: &str = "BASH_MAX_OUTPUT_LENGTH";

/// The variable a role's `mcp_output_max` sets, in tokens (default 25,000).
pub const MCP_OUTPUT_MAX_VAR: &str = "MAX_MCP_OUTPUT_TOKENS";

/// The variable that makes `claude` strip what it keeps for itself from the environment of the commands its Bash
/// starts (ts-0247-vb; S15 P5 measured it removing `*_TOKEN`, `*_PASSWORD`, `*_KEY`, `PGPASSWORD`, `AWS_ACCESS_KEY_ID`
/// and `SSH_AUTH_SOCK`, and `ts-0243-zv` `ANTHROPIC_API_KEY` and `ANTHROPIC_AUTH_TOKEN`). It leaves `GITHUB_TOKEN`
/// and `GH_TOKEN`, which Collide's own scrub removes before `claude` starts. A run's line and an ask's both set it.
pub const SUBPROCESS_SCRUB_VAR: &str = "CLAUDE_CODE_SUBPROCESS_ENV_SCRUB";

/// The value a run gives [`SUBPROCESS_SCRUB_VAR`]. On Linux it is `0`, said out loud in the settings too, so that the
/// person's own settings cannot set it: with `1`, Claude Code 2.1.358 drops its sandbox's write limits there, and a
/// sandboxed command wrote to the home, to `/tmp` and to the main checkout (measured on WSL 2 with
/// [`super::sandbox_settings`]'s settings; with `0` each was refused). The names it would have removed are denied to the
/// sandboxed commands one by one instead ([`super::sandbox_settings::DENIED_ENV`]).
pub const RUN_SUBPROCESS_SCRUB: &str = if cfg!(target_os = "linux") { "0" } else { "1" };

/// The smallest `compact_at` (0.3, Context options). A role below it is refused with a message that names this floor.
pub const COMPACT_AT_FLOOR: u64 = 100_000;

/// The launch spec for a role and a phase: the argv above, the environment the context options set after the strip
/// (and [`SUBPROCESS_SCRUB_VAR`], which no role gives up), the variables to strip ([`env_strip`]) and the working
/// directory. A `compact_at` under [`COMPACT_AT_FLOOR`], an
/// output cap of zero, a budget that is spent, a session the tool would name itself and a value that is not a safe
/// token (0.5) where one becomes an argument are each a [`LaunchError::Invalid`] that says why.
///
/// The role's required capabilities are not checked here: the caller refuses them with
/// [`collide_core::adapter::refuse_unmet_capabilities`] over [`super::ClaudeAdapter`]'s table, before it builds the
/// request. The model is the one the alias already resolved to (`collide_core::resolve::resolve_model_alias`), and only
/// its `name` is used.
///
/// The first turn is not in the spec. It goes on stdin as a `user` message, written by the session.
pub fn launch_spec(request: &LaunchRequest) -> Result<LaunchSpec, LaunchError> {
    let role = &request.role;
    let mut env = context_env(role)?;
    env.insert(
        SUBPROCESS_SCRUB_VAR.to_string(),
        RUN_SUBPROCESS_SCRUB.to_string(),
    );

    let mut argv: Vec<String> = FIXED_ARGV.map(String::from).to_vec();
    argv.extend(session_args(&request.session)?);
    if let Some(model) = &request.model {
        argv.extend(["--model".into(), safe("the model name", &model.name)?]);
    }
    if let Some(left) = request.budget_left_usd {
        if !left.is_finite() || left <= 0.0 {
            return invalid(format!(
                "the phase has no budget left to pass as --max-budget-usd ({left}); \
                 a spent phase is paused, not launched"
            ));
        }
        argv.extend(["--max-budget-usd".into(), left.to_string()]);
    }
    let snapshot = |file: &str| -> Result<String, LaunchError> {
        match request.snapshot_dir.join(file).to_str() {
            Some(path) => Ok(path.to_string()),
            None => invalid(format!(
                "the snapshot directory {} is not valid UTF-8",
                request.snapshot_dir.display()
            )),
        }
    };
    argv.extend([
        "--agents".into(),
        snapshot(AGENTS_FILE)?,
        "--agent".into(),
        agent_name(&request.role_name)?,
        "--setting-sources".into(),
        effective_setting_sources(role).into(),
        "--settings".into(),
        snapshot(SETTINGS_FILE)?,
        "--mcp-config".into(),
        snapshot(MCP_FILE)?,
    ]);
    check_allowed_tools(&request.role_name, &role.allow_tools)?;
    let disallowed = disallowed_tools_without(&role.allow_tools);
    if !disallowed.is_empty() {
        argv.push("--disallowed-tools".into());
        argv.extend(disallowed.into_iter().map(String::from));
    }
    argv.push("--allowed-tools".into());
    argv.extend(ALLOWED_TOOLS.map(String::from));
    if role.repo_instructions.unwrap_or(RepoInstructions::Worktree) == RepoInstructions::Worktree {
        let Some(start) = request.cwd.to_str() else {
            return invalid(format!(
                "the folder the phase starts in, {}, is not valid UTF-8, so the repository's instructions cannot \
                 be added to the line (set `repo_instructions: none` to leave them off)",
                request.cwd.display()
            ));
        };
        argv.extend(["--add-dir".into(), start.to_string()]);
        let plugin = skills_plugin_dir(&request.snapshot_dir);
        if PLUGIN_ON_THE_LINE && plugin.is_dir() {
            argv.extend([
                "--plugin-dir".into(),
                snapshot(&format!(
                    "{PLUGINS_DIR}{}{PLUGIN_NAME}",
                    std::path::MAIN_SEPARATOR
                ))?,
            ]);
        }
        env.insert(ADD_DIR_VAR.to_string(), "1".to_string());
    }

    Ok(LaunchSpec {
        argv,
        env,
        env_strip: env_strip(),
        cwd: request.cwd.clone(),
    })
}

/// The interactive launch spec for a New session or Plan… session (0.11; R5): runs Claude interactively in a PTY
/// with the snapshot's empty `--mcp-config` and `--strict-mcp-config`, so it holds no endpoint token unless the person
/// adds one. Leaves the person's own settings, skills, `CLAUDE.md`, and Claude's trust prompt alone.
pub fn interactive_launch_spec(request: &LaunchRequest) -> Result<LaunchSpec, LaunchError> {
    let mut env = context_env(&request.role)?;
    env.insert(
        SUBPROCESS_SCRUB_VAR.to_string(),
        RUN_SUBPROCESS_SCRUB.to_string(),
    );
    env.insert("TERM".to_string(), "xterm-256color".to_string());

    let mut argv = session_args(&request.session)?.to_vec();
    if let Some(model) = &request.model {
        argv.extend(["--model".into(), safe("the model name", &model.name)?]);
    }
    if let Some(left) = request.budget_left_usd {
        if !left.is_finite() || left <= 0.0 {
            return invalid(format!(
                "the phase has no budget left to pass as --max-budget-usd ({left}); \
                 a spent phase is paused, not launched"
            ));
        }
        argv.extend(["--max-budget-usd".into(), left.to_string()]);
    }
    let mcp = match request.snapshot_dir.join(MCP_FILE).to_str() {
        Some(path) => path.to_string(),
        None => {
            return invalid(format!(
                "the snapshot directory {} is not valid UTF-8",
                request.snapshot_dir.display()
            ));
        }
    };
    argv.extend(["--mcp-config".into(), mcp, "--strict-mcp-config".into()]);
    argv.push("--allowed-tools".into());
    argv.extend(ALLOWED_TOOLS.map(String::from));

    Ok(LaunchSpec {
        argv,
        env,
        env_strip: env_strip(),
        cwd: request.cwd.clone(),
    })
}

/// File in a phase directory where the take-over `SessionStart` hook appends session-start payloads (JSONL).
pub const SESSION_STARTS_FILE: &str = "session_starts.jsonl";

/// Minimal `--settings` file passed on take-over to record `SessionStart` session ids across `/clear`.
pub const SESSION_HOOK_SETTINGS_FILE: &str = "session_hook.json";

/// The interactive launch spec for taking over a running headless phase in a PTY (0.11; ts-0410-tx):
/// resumes the same session with `--mcp-config <snapshot>/mcp.json` and `--strict-mcp-config`, omits headless
/// `-p`/stream-json flags and `--max-budget-usd` (measured S2), and optionally attaches a minimal `--settings` file
/// containing only a `SessionStart` hook so `/clear` updates the session id.
pub fn take_over_launch_spec(
    request: &LaunchRequest,
    session_hook_settings: Option<&std::path::Path>,
) -> Result<LaunchSpec, LaunchError> {
    let mut env = context_env(&request.role)?;
    env.insert(
        SUBPROCESS_SCRUB_VAR.to_string(),
        RUN_SUBPROCESS_SCRUB.to_string(),
    );
    env.insert("TERM".to_string(), "xterm-256color".to_string());

    let mut argv = session_args(&request.session)?.to_vec();
    if let Some(model) = &request.model {
        argv.extend(["--model".into(), safe("the model name", &model.name)?]);
    }
    let mcp = match request.snapshot_dir.join(MCP_FILE).to_str() {
        Some(path) => path.to_string(),
        None => {
            return invalid(format!(
                "the snapshot directory {} is not valid UTF-8",
                request.snapshot_dir.display()
            ));
        }
    };
    argv.extend(["--mcp-config".into(), mcp, "--strict-mcp-config".into()]);
    if let Some(settings) = session_hook_settings {
        let path = match settings.to_str() {
            Some(path) => path.to_string(),
            None => {
                return invalid(format!(
                    "the session hook settings path {} is not valid UTF-8",
                    settings.display()
                ));
            }
        };
        argv.extend(["--settings".into(), path]);
    }
    argv.push("--allowed-tools".into());
    argv.extend(ALLOWED_TOOLS.map(String::from));

    Ok(LaunchSpec {
        argv,
        env,
        env_strip: env_strip(),
        cwd: request.cwd.clone(),
    })
}

/// Writes the minimal `--settings` file for take-over that records every `SessionStart` hook payload (including
/// `/clear`) into `<log_phase_dir>/session_starts.jsonl`. The settings file is written into `settings_dir` (the run
/// directory) so archiving a phase attempt does not move it. Leaves the person's own settings untouched (no
/// `--setting-sources ""`).
#[cfg(unix)]
pub fn write_session_hook_settings(
    settings_dir: &std::path::Path,
    log_phase_dir: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, LaunchError> {
    let log_path = log_phase_dir.join(SESSION_STARTS_FILE);
    let log_text = log_path.to_str().ok_or_else(|| LaunchError::Invalid {
        message: format!(
            "the session starts path {} is not valid UTF-8",
            log_path.display()
        ),
    })?;
    let quoted = format!("'{}'", log_text.replace('\'', r"'\''"));
    let command = format!("cat >> {quoted} && printf '\\n' >> {quoted}");
    let body = serde_json::json!({
        "hooks": {
            "SessionStart": [
                {
                    "hooks": [
                        {
                            "type": "command",
                            "command": command,
                        }
                    ]
                }
            ]
        }
    });
    let settings_path = settings_dir.join(SESSION_HOOK_SETTINGS_FILE);
    let bytes = serde_json::to_vec(&body).map_err(|error| LaunchError::Invalid {
        message: format!("serializing session hook settings: {error}"),
    })?;
    crate::atomic_write::write_atomically(
        settings_dir,
        SESSION_HOOK_SETTINGS_FILE,
        &bytes,
        0o600,
        |f| f,
    )
    .map_err(|error| LaunchError::Invalid {
        message: format!("writing {}: {error}", settings_path.display()),
    })?;
    Ok(Some(settings_path))
}

#[cfg(not(unix))]
pub fn write_session_hook_settings(
    _settings_dir: &std::path::Path,
    _log_phase_dir: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, LaunchError> {
    Ok(None)
}

/// Returns the newest valid `session_id` appended to `<phase_dir>/session_starts.jsonl` by the take-over
/// `SessionStart` hook (for example after `/clear`), if any.
pub fn latest_recorded_session_id(phase_dir: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(phase_dir.join(SESSION_STARTS_FILE)).ok()?;
    for line in text.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        if let Some(id) = value.get("session_id").and_then(serde_json::Value::as_str)
            && is_safe_token(id)
        {
            return Some(id.to_string());
        }
    }
    None
}

pub(super) fn invalid<T>(message: String) -> Result<T, LaunchError> {
    Err(LaunchError::Invalid { message })
}

/// `value` when it is a safe token (0.5), so it cannot become a flag or climb out of a directory.
pub(super) fn safe(what: &str, value: &str) -> Result<String, LaunchError> {
    if is_safe_token(value) {
        Ok(value.to_string())
    } else {
        invalid(format!(
            "{what} `{value}` is not a safe token (1 to 64 of A-Z a-z 0-9 . _ -, not starting with - or .)"
        ))
    }
}

/// `--session-id <uuid>` for `Assign` and `--resume <id>` for `Resume`. A tool that names its own session is ACP's
/// shape, so `AgentAssigned` is not a Claude start.
fn session_args(start: &SessionStart) -> Result<[String; 2], LaunchError> {
    match start {
        SessionStart::Assign { uuid } => Ok(["--session-id".into(), safe("the session id", uuid)?]),
        SessionStart::Resume { id } => Ok(["--resume".into(), safe("the session id", id)?]),
        SessionStart::AgentAssigned {} => invalid(
            "Claude cannot name its own session: a phase starts with Assign (--session-id) or Resume (--resume)"
                .into(),
        ),
    }
}

/// `collide-<pack>-<role>` from a role as a workflow names it, `pack/role`. Both parts are safe tokens, because the
/// name reaches argv and a definition's key.
pub fn agent_name(role_name: &str) -> Result<String, LaunchError> {
    match role_name.split_once('/') {
        Some((pack, role)) if !role.contains('/') => Ok(format!(
            "collide-{}-{}",
            safe("the pack name", pack)?,
            safe("the role name", role)?
        )),
        _ => invalid(format!(
            "the role `{role_name}` is not written as `pack/role`"
        )),
    }
}

/// Effective `--setting-sources` value for `role` (0.3, Context options; ts-0322-gm): `"user"` for `RoleConfig::User`,
/// and `""` for `RoleConfig::None` or `RoleConfig::Lean` (including read-only roles when `config` is omitted).
/// Both keep `--settings <snapshot>/settings.json` and `--strict-mcp-config`, so Collide's guard hooks, sandbox
/// settings, and canary stay active.
pub fn effective_setting_sources(role: &Role) -> &'static str {
    match role.effective_config() {
        RoleConfig::None | RoleConfig::Lean => "",
        RoleConfig::User => "user",
    }
}

/// [`DISALLOWED_TOOLS`] but the ones a role asks for with `allow_tools`.
pub fn disallowed_tools_without(asked_for: &[String]) -> Vec<&'static str> {
    DISALLOWED_TOOLS
        .into_iter()
        .filter(|tool| !asked_for.iter().any(|asked| asked == tool))
        .collect()
}

/// A name in `allow_tools` that is not one of [`DISALLOWED_TOOLS`] is refused, naming the tool and the role: allowing
/// a tool that was never disallowed does nothing, and a typo must not look as if it worked.
fn check_allowed_tools(role_name: &str, allow_tools: &[String]) -> Result<(), LaunchError> {
    match allow_tools
        .iter()
        .find(|tool| !DISALLOWED_TOOLS.contains(&tool.as_str()))
    {
        None => Ok(()),
        Some(tool) => invalid(format!(
            "the role `{role_name}` allows the tool `{tool}`, which is not one of the tools the line disallows ({}), \
             so there is nothing to allow",
            DISALLOWED_TOOLS.join(", ")
        )),
    }
}

/// The variables the role's context options set, after the strip, so they beat an inherited value. An unusable value
/// is refused here because `claude` ignores one without a warning.
fn context_env(role: &Role) -> Result<BTreeMap<String, String>, LaunchError> {
    let mut env = BTreeMap::new();
    if let Some(window) = role.compact_at {
        if window < COMPACT_AT_FLOOR {
            return invalid(format!(
                "`compact_at` {} is under the floor of {} tokens: claude ignores a smaller window without a warning",
                with_commas(window),
                with_commas(COMPACT_AT_FLOOR)
            ));
        }
        env.insert(COMPACT_AT_VAR.to_string(), window.to_string());
    }
    for (option, value, variable) in [
        ("bash_output_max", role.bash_output_max, BASH_OUTPUT_MAX_VAR),
        ("mcp_output_max", role.mcp_output_max, MCP_OUTPUT_MAX_VAR),
    ] {
        match value {
            Some(0) => {
                return invalid(format!(
                    "`{option}` is 0: claude would ignore it without a warning, so give it at least 1"
                ));
            }
            Some(value) => {
                env.insert(variable.to_string(), value.to_string());
            }
            None => {}
        }
    }
    Ok(env)
}

/// 100000 as `100,000`.
fn with_commas(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixed_line_asks_for_verbose_hook_events_and_host_permissions() {
        for word in ["--verbose", "--include-hook-events", "--strict-mcp-config"] {
            assert!(FIXED_ARGV.contains(&word), "{word}");
        }
        let at = FIXED_ARGV
            .iter()
            .position(|word| *word == "--permission-prompt-tool")
            .unwrap();
        assert_eq!(FIXED_ARGV[at + 1], "stdio");
    }

    #[test]
    fn the_scheduling_worktree_and_messaging_tools_are_disallowed() {
        for tool in ["CronCreate", "EnterWorktree", "SendMessage", "Workflow"] {
            assert!(DISALLOWED_TOOLS.contains(&tool), "{tool}");
        }
    }

    #[test]
    fn numbers_in_messages_have_thousands_separators() {
        let shown: Vec<String> = [0, 999, 1_000, 99_999, 100_000, 1_234_567]
            .into_iter()
            .map(with_commas)
            .collect();
        assert_eq!(
            shown,
            ["0", "999", "1,000", "99,999", "100,000", "1,234,567"]
        );
    }

    #[test]
    fn the_compact_window_floor_is_one_hundred_thousand_tokens() {
        assert_eq!(COMPACT_AT_FLOOR, 100_000);
    }

    #[test]
    fn lean_and_read_only_roles_clear_setting_sources_while_keeping_snapshot_guardrails() {
        let make_req = |role: Role| LaunchRequest {
            role_name: "collide/reviewer".to_string(),
            role,
            phase_name: "review".to_string(),
            phase: collide_core::workflow::AgentPhase {
                role: "reviewer".to_string(),
                prompt: collide_core::workflow::Prompt::Name("review".to_string()),
                label: None,
                gates: Vec::new(),
                outputs: Vec::new(),
                required_sections: Vec::new(),
                record: false,
                sandbox: None,
                on_cold: collide_core::workflow::OnCold::default(),
                fanout: None,
                env: Default::default(),
                then: None,
            },
            model: None,
            budget_left_usd: None,
            session: SessionStart::Assign {
                uuid: "11111111-1111-4111-8111-111111111111".to_string(),
            },
            cwd: std::path::PathBuf::from("/tmp/worktree"),
            snapshot_dir: std::path::PathBuf::from("/tmp/snapshot"),
            prompt: "review the diff".to_string(),
            sandbox: collide_core::sandbox_plan::SandboxPlan {
                mode: collide_core::guard_mode::GuardMode::Contained,
                worktree: std::path::PathBuf::from("/tmp/worktree"),
                git_dir: std::path::PathBuf::from("/tmp/.git"),
                worktree_name: "wt".to_string(),
                run_temp: std::path::PathBuf::from("/tmp/run-temp"),
                toolchain: None,
                write_paths: Vec::new(),
                hosts: Vec::new(),
                guard_hook: std::path::PathBuf::from("/tmp/collide-guard"),
                daemon_socket: std::path::PathBuf::from("/tmp/d.sock"),
                home: std::path::PathBuf::from("/tmp/home"),
                uid: 501,
                data_dir: std::path::PathBuf::from("/tmp/data"),
                workspaces_dir: std::path::PathBuf::from("/tmp/workspaces"),
                run_dir: std::path::PathBuf::from("/tmp/data/runs/r1"),
                token_file: std::path::PathBuf::from("/tmp/token"),
                blank_env: Vec::new(),
            },
        };

        let read_only_role: Role = serde_json::from_value(serde_json::json!({
            "agent": "claude",
            "readOnly": true
        }))
        .unwrap();
        let spec = launch_spec(&make_req(read_only_role)).unwrap();
        let idx = spec
            .argv
            .iter()
            .position(|a| a == "--setting-sources")
            .unwrap();
        assert_eq!(spec.argv[idx + 1], "");
        // Snapshot settings (guard hooks, sandbox, canary) and strict MCP config remain active.
        assert!(spec.argv.contains(&"--settings".to_string()));
        assert!(spec.argv.iter().any(|word| std::path::Path::new(word)
            == std::path::Path::new("/tmp/snapshot/settings.json")));
        assert!(spec.argv.contains(&"--strict-mcp-config".to_string()));
        assert_eq!(
            spec.env.get(SUBPROCESS_SCRUB_VAR).map(String::as_str),
            Some(RUN_SUBPROCESS_SCRUB)
        );

        let explicit_user: Role = serde_json::from_value(serde_json::json!({
            "agent": "claude",
            "readOnly": true,
            "config": "user"
        }))
        .unwrap();
        let user_spec = launch_spec(&make_req(explicit_user)).unwrap();
        let user_idx = user_spec
            .argv
            .iter()
            .position(|a| a == "--setting-sources")
            .unwrap();
        assert_eq!(user_spec.argv[user_idx + 1], "user");
    }

    #[test]
    fn interactive_launch_keeps_strict_mcp_config_and_omits_headless_flags() {
        let role: Role = serde_json::from_value(serde_json::json!({
            "agent": "claude"
        }))
        .unwrap();
        let req = LaunchRequest {
            role_name: "collide/builder".to_string(),
            role,
            phase_name: "build".to_string(),
            phase: collide_core::workflow::AgentPhase {
                role: "builder".to_string(),
                prompt: collide_core::workflow::Prompt::Name("task".to_string()),
                label: None,
                gates: Vec::new(),
                outputs: Vec::new(),
                required_sections: Vec::new(),
                record: false,
                sandbox: None,
                on_cold: collide_core::workflow::OnCold::default(),
                fanout: None,
                env: Default::default(),
                then: None,
            },
            model: None,
            budget_left_usd: Some(5.0),
            session: SessionStart::Assign {
                uuid: "22222222-2222-4222-8222-222222222222".to_string(),
            },
            cwd: std::path::PathBuf::from("/tmp/worktree"),
            snapshot_dir: std::path::PathBuf::from("/tmp/snapshot"),
            prompt: String::new(),
            sandbox: collide_core::sandbox_plan::SandboxPlan {
                mode: collide_core::guard_mode::GuardMode::Contained,
                worktree: std::path::PathBuf::from("/tmp/worktree"),
                git_dir: std::path::PathBuf::from("/tmp/.git"),
                worktree_name: "wt".to_string(),
                run_temp: std::path::PathBuf::from("/tmp/run-temp"),
                toolchain: None,
                write_paths: Vec::new(),
                hosts: Vec::new(),
                guard_hook: std::path::PathBuf::from("/tmp/collide-guard"),
                daemon_socket: std::path::PathBuf::from("/tmp/d.sock"),
                home: std::path::PathBuf::from("/tmp/home"),
                uid: 501,
                data_dir: std::path::PathBuf::from("/tmp/data"),
                workspaces_dir: std::path::PathBuf::from("/tmp/workspaces"),
                run_dir: std::path::PathBuf::from("/tmp/data/runs/r1"),
                token_file: std::path::PathBuf::from("/tmp/token"),
                blank_env: Vec::new(),
            },
        };
        let spec = interactive_launch_spec(&req).unwrap();
        assert!(spec.argv.contains(&"--strict-mcp-config".to_string()));
        assert!(spec.argv.contains(&"--mcp-config".to_string()));
        assert!(spec.argv.iter().any(|word| {
            std::path::Path::new(word) == std::path::Path::new("/tmp/snapshot/mcp.json")
        }));
        assert!(spec.argv.contains(&"--max-budget-usd".to_string()));
        assert!(spec.argv.contains(&"--allowed-tools".to_string()));
        for forbidden in [
            "-p",
            "--print",
            "--input-format",
            "--output-format",
            "--permission-prompt-tool",
            "--permission-prompts",
        ] {
            assert!(!spec.argv.iter().any(|word| word == forbidden), "{forbidden}");
        }
        assert_eq!(
            spec.env.get(SUBPROCESS_SCRUB_VAR).map(String::as_str),
            Some(RUN_SUBPROCESS_SCRUB)
        );
        assert_eq!(spec.env.get("TERM").map(String::as_str), Some("xterm-256color"));
    }

    #[test]
    fn take_over_launch_resumes_omits_max_budget_and_attaches_session_hook_settings() {
        let role: Role = serde_json::from_value(serde_json::json!({
            "agent": "claude"
        }))
        .unwrap();
        let req = LaunchRequest {
            role_name: "collide/builder".to_string(),
            role,
            phase_name: "build".to_string(),
            phase: collide_core::workflow::AgentPhase {
                role: "builder".to_string(),
                prompt: collide_core::workflow::Prompt::Name("task".to_string()),
                label: None,
                gates: Vec::new(),
                outputs: Vec::new(),
                required_sections: Vec::new(),
                record: false,
                sandbox: None,
                on_cold: collide_core::workflow::OnCold::default(),
                fanout: None,
                env: Default::default(),
                then: None,
            },
            model: None,
            budget_left_usd: Some(5.0),
            session: SessionStart::Resume {
                id: "11111111-1111-4111-8111-111111111111".to_string(),
            },
            cwd: std::path::PathBuf::from("/tmp/worktree"),
            snapshot_dir: std::path::PathBuf::from("/tmp/snapshot"),
            prompt: String::new(),
            sandbox: collide_core::sandbox_plan::SandboxPlan {
                mode: collide_core::guard_mode::GuardMode::Contained,
                worktree: std::path::PathBuf::from("/tmp/worktree"),
                git_dir: std::path::PathBuf::from("/tmp/.git"),
                worktree_name: "wt".to_string(),
                run_temp: std::path::PathBuf::from("/tmp/run-temp"),
                toolchain: None,
                write_paths: Vec::new(),
                hosts: Vec::new(),
                guard_hook: std::path::PathBuf::from("/tmp/collide-guard"),
                daemon_socket: std::path::PathBuf::from("/tmp/d.sock"),
                home: std::path::PathBuf::from("/tmp/home"),
                uid: 501,
                data_dir: std::path::PathBuf::from("/tmp/data"),
                workspaces_dir: std::path::PathBuf::from("/tmp/workspaces"),
                run_dir: std::path::PathBuf::from("/tmp/data/runs/r1"),
                token_file: std::path::PathBuf::from("/tmp/token"),
                blank_env: Vec::new(),
            },
        };
        let hook_settings = std::path::Path::new("/tmp/phase/session_hook.json");
        let spec = take_over_launch_spec(&req, Some(hook_settings)).unwrap();
        assert!(spec.argv.contains(&"--resume".to_string()));
        assert!(spec.argv.contains(&"--strict-mcp-config".to_string()));
        assert!(spec.argv.contains(&"--mcp-config".to_string()));
        assert!(spec.argv.contains(&"--settings".to_string()));
        assert!(spec.argv.contains(&"/tmp/phase/session_hook.json".to_string()));
        assert!(!spec.argv.contains(&"--max-budget-usd".to_string()));
        assert!(!spec.argv.contains(&"--setting-sources".to_string()));
        for forbidden in [
            "-p",
            "--print",
            "--input-format",
            "--output-format",
            "--permission-prompt-tool",
            "--permission-prompts",
        ] {
            assert!(!spec.argv.iter().any(|word| word == forbidden), "{forbidden}");
        }
    }

    #[test]
    fn latest_recorded_session_id_tracks_clear_and_ignores_bad_lines() {
        let dir = std::env::temp_dir().join(format!(
            "collide-session-id-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(latest_recorded_session_id(&dir), None);
        std::fs::write(
            dir.join(SESSION_STARTS_FILE),
            concat!(
                "{\"session_id\":\"sess-1\",\"source\":\"resume\"}\n",
                "not json\n",
                "{\"session_id\":\"sess-2\",\"source\":\"clear\"}\n",
                "{\"session_id\":\"--bad-flag\",\"source\":\"clear\"}\n",
            ),
        )
        .unwrap();
        assert_eq!(latest_recorded_session_id(&dir).as_deref(), Some("sess-2"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
