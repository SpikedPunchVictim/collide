//! The Optimize… agent's launch line (ts-0448-az; 0.11; notes 24, 27 and 28).
//!
//! Optimize runs the board's Claude entry on a strictly read-only line with no write tool and no Bash, and with no MCP
//! server or token. Web search is added when enabled. No process starts here.
//!
//! ```text
//! claude -p --output-format stream-json --verbose
//!   --model <model>
//!   --setting-sources ""                      # `config: user` passes `user` instead
//!   --settings <optimize dir>/settings.json
//!   --mcp-config <optimize dir>/mcp.json --strict-mcp-config
//!   [--add-dir <folder>]...                   # one per readable folder after the first
//!   --permission-prompts none
//!   --restricted
//!   --tools Read,Grep,Glob[,WebSearch]
//!   --allowedTools Read,Grep,Glob[,WebSearch]
//!   --no-session-persistence
//!   --append-system-prompt <OPTIMIZE_PROMPT>
//!   [--max-budget-usd <budget>]
//! ```

use super::launch::{MCP_FILE, SETTINGS_FILE, SUBPROCESS_SCRUB_VAR, invalid, safe};
use super::{PROGRAM, env_strip};
use crate::atomic_write::{AtomicError, Step as AtomicStep, write_atomically};
use crate::file_run::find_on_path;
use crate::os::fs::DirBuilderExt;
use collide_core::adapter::{LaunchError, LaunchSpec};
use collide_core::agent_layers::AgentView;
use collide_core::optimize::{DEFAULT_OPTIMIZE_BUDGET_USD, DEFAULT_OPTIMIZE_TIMEOUT_S};
use collide_core::owner::SettingLayer;
use collide_core::profile::RoleConfig;
use collide_core::settings::AgentKind;
use serde_json::json;
use std::collections::BTreeMap;
use std::fs::{self, DirBuilder};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The read-only file tools Optimize may use. Bash, Edit, Write and NotebookEdit are never included.
pub const READ_TOOLS: [&str; 3] = ["Read", "Grep", "Glob"];

/// The web search tool, added when `web_search` is enabled.
pub const WEB_SEARCH_TOOL: &str = "WebSearch";

/// Words before `--model`.
const HEAD: [&str; 4] = ["-p", "--output-format", "stream-json", "--verbose"];

/// Words after `--add-dir` up to `--tools`: never prompt, stay inside the readable folders.
const CONFINEMENT: [&str; 3] = ["--permission-prompts", "none", "--restricted"];

const DIR_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;

/// Fixed system prompt telling the Optimize agent its exact role and checked JSON output shape.
pub const OPTIMIZE_PROMPT: &str = "\
You are Collide's read-only Optimize agent. Your job is to inspect the step timings given on stdin, the workflow \
definition, and the repository's build/test configuration (and search the web if allowed), and suggest concrete ways \
to save time on that step.
You are strictly read-only: change no files and start no runs.
Reply with ONLY a single JSON object (no surrounding prose) matching this exact shape:
{
  \"summary\": \"short optional summary\",
  \"options\": [
    {
      \"id\": \"opt-1\",
      \"title\": \"short title\",
      \"how\": \"concrete change to make\",
      \"effort\": \"effort estimate\",
      \"saving\": \"time saving estimate\",
      \"risk\": \"risk and tradeoff\",
      \"sources\": [\"https://... or repo/path\"]
    }
  ],
  \"sources\": [\"https://... or repo/path\"]
}
Every option must include non-empty title, how, effort, saving, and risk, and a sources array of non-empty strings. \
Never include unknown fields.";

/// Resolved inputs for building an Optimize launch line.
#[derive(Debug, Clone, PartialEq)]
pub struct OptimizeProfile {
    pub model: String,
    /// Absolute readable folders. The first is the working directory; later ones become `--add-dir`.
    pub read: Vec<PathBuf>,
    pub config: RoleConfig,
    /// Spend cap in US dollars. `None` omits `--max-budget-usd`.
    pub budget_usd: Option<f64>,
    /// Whether to add `WebSearch` to `--tools` and `--allowedTools`.
    pub web_search: bool,
    /// Optimize's own folder outside the repo, where `settings.json` and `mcp.json` live.
    pub dir: PathBuf,
}

/// Resolves the effective spend cap for an Optimize call.
///
/// Returns `(budget_usd, budget_from_repo)`. A repo's `ask.budget_usd` always applies, even when
/// `no_spend_cap` is true (0.7, note 27).
pub fn resolve_optimize_budget(agent: &AgentView, no_spend_cap: bool) -> (Option<f64>, bool) {
    let from_repo = agent.layer("budget_usd") == SettingLayer::Repo && agent.entry.budget_usd.is_some();
    if from_repo {
        return (agent.entry.budget_usd, true);
    }
    if no_spend_cap {
        return (None, false);
    }
    (agent.entry.budget_usd.or(Some(DEFAULT_OPTIMIZE_BUDGET_USD)), false)
}

/// Resolves the effective timeout for an Optimize call. `no_time_limit` removes the timeout.
pub fn resolve_optimize_timeout(agent: &AgentView, no_time_limit: bool) -> Option<Duration> {
    if no_time_limit {
        return None;
    }
    Some(Duration::from_secs(
        agent.entry.timeout_s.unwrap_or(DEFAULT_OPTIMIZE_TIMEOUT_S),
    ))
}

/// Checks that `agent` is a Claude Code entry (only Claude Code enforces `--tools` and `--max-budget-usd`)
/// and locates `claude` on the base environment's `PATH`.
pub fn check_optimize_agent(agent: &AgentView, path: Option<&str>) -> Result<PathBuf, LaunchError> {
    match agent.entry.kind {
        None | Some(AgentKind::ClaudeCode) => {}
        Some(kind) => {
            return invalid(format!(
                "Optimize requires a Claude Code agent entry (`{}` is `{}`)",
                agent.id,
                kind.as_str()
            ));
        }
    }
    find_on_path(PROGRAM, path)
        .map_or_else(|| invalid(format!("{PROGRAM} was not found on PATH")), Ok)
}

/// Builds the read-only Optimize launch spec.
pub fn optimize_launch_spec(profile: &OptimizeProfile) -> Result<LaunchSpec, LaunchError> {
    let Some((first, extra)) = profile.read.split_first() else {
        return invalid("Optimize has no readable folder to run in".into());
    };
    let opt_file = |name: &str| absolute("the optimize folder", &profile.dir.join(name));
    let tools = allowed_tools(profile.web_search).join(",");

    let mut argv: Vec<String> = HEAD.map(String::from).to_vec();
    argv.extend(["--model".into(), safe("the model name", &profile.model)?]);
    argv.extend([
        "--setting-sources".into(),
        setting_sources(profile.config).into(),
        "--settings".into(),
        opt_file(SETTINGS_FILE)?,
        "--mcp-config".into(),
        opt_file(MCP_FILE)?,
        "--strict-mcp-config".into(),
    ]);
    absolute("the first readable folder", first)?;
    for folder in extra {
        argv.extend(["--add-dir".into(), absolute("a readable folder", folder)?]);
    }
    argv.extend(CONFINEMENT.map(String::from));
    argv.extend([
        "--tools".into(),
        tools.clone(),
        "--allowedTools".into(),
        tools,
        "--no-session-persistence".into(),
        "--append-system-prompt".into(),
        OPTIMIZE_PROMPT.into(),
    ]);
    if let Some(budget) = profile.budget_usd {
        if !budget.is_finite() || budget <= 0.0 {
            return invalid(format!(
                "the optimize budget ({budget}) is not a positive amount of dollars to pass as --max-budget-usd"
            ));
        }
        argv.extend(["--max-budget-usd".into(), budget.to_string()]);
    }
    Ok(LaunchSpec {
        argv,
        env: BTreeMap::from([(SUBPROCESS_SCRUB_VAR.to_string(), "1".to_string())]),
        env_strip: env_strip(),
        cwd: first.clone(),
    })
}

/// Writes `settings.json` (`{"autoMemoryEnabled":false}`) and empty `mcp.json` (`{"mcpServers":{}}`)
/// into `dir` (mode 0700 / 0600).
pub fn write_optimize_settings(dir: &Path) -> Result<(), AtomicError> {
    DirBuilder::new()
        .recursive(true)
        .mode(DIR_MODE)
        .create(dir)
        .and_then(|()| crate::os::fs::set_mode(dir, DIR_MODE))
        .map_err(|source| AtomicError {
            step: AtomicStep::CreateTemp,
            path: dir.to_path_buf(),
            source,
        })?;
    let settings = serde_json::to_vec(&json!({ "autoMemoryEnabled": false }))
        .expect("a JSON value always serializes");
    write_atomically(dir, SETTINGS_FILE, &settings, FILE_MODE, |file| file)?;
    let mcp = serde_json::to_vec(&json!({ "mcpServers": {} }))
        .expect("a JSON value always serializes");
    write_atomically(dir, MCP_FILE, &mcp, FILE_MODE, |file| file)
}

/// Removes the temporary Optimize folder at `dir` if it exists.
pub fn remove_optimize_folder(dir: &Path) -> io::Result<()> {
    if !dir.is_absolute() || dir.file_name().is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("not removing {}: it is not an absolute path to a folder", dir.display()),
        ));
    }
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_dir() => fs::remove_dir_all(dir),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("not removing {}: it is not a folder", dir.display()),
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn setting_sources(config: RoleConfig) -> &'static str {
    match config {
        RoleConfig::None | RoleConfig::Lean => "",
        RoleConfig::User => "user",
    }
}

fn allowed_tools(web_search: bool) -> Vec<&'static str> {
    let mut tools = READ_TOOLS.to_vec();
    if web_search {
        tools.push(WEB_SEARCH_TOOL);
    }
    tools
}

fn absolute(what: &str, path: &Path) -> Result<String, LaunchError> {
    match path.to_str() {
        Some(text) if path.is_absolute() => Ok(text.to_string()),
        _ => invalid(format!(
            "{what}, `{}`, is not an absolute UTF-8 path",
            path.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use collide_core::agent_layers::{AgentInputs, agent_layers};
    use collide_core::settings::ConfigFile;

    fn value_of<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
        argv.iter()
            .position(|a| a == flag)
            .and_then(|i| argv.get(i + 1))
            .map(String::as_str)
    }

    fn profile(dir: &Path, web_search: bool, budget_usd: Option<f64>) -> OptimizeProfile {
        OptimizeProfile {
            model: "sonnet".into(),
            read: vec![dir.join("repo")],
            config: RoleConfig::None,
            budget_usd,
            web_search,
            dir: dir.join("opt"),
        }
    }

    #[test]
    fn launch_line_has_only_read_tools_and_no_write_or_bash() {
        let dir = PathBuf::from("/tmp/collide-opt-test");
        let expected_mcp = dir.join("opt").join(MCP_FILE);
        for config in [RoleConfig::None, RoleConfig::User] {
            for web_search in [false, true] {
                let mut p = profile(&dir, web_search, Some(0.5));
                p.config = config;
                let spec = optimize_launch_spec(&p).unwrap();
                let expected = if web_search {
                    "Read,Grep,Glob,WebSearch"
                } else {
                    "Read,Grep,Glob"
                };
                assert_eq!(value_of(&spec.argv, "--tools"), Some(expected));
                assert_eq!(value_of(&spec.argv, "--allowedTools"), Some(expected));
                assert_eq!(value_of(&spec.argv, "--permission-prompts"), Some("none"));
                assert!(spec.argv.iter().any(|a| a == "--restricted"));
                assert!(spec.argv.iter().any(|a| a == "--no-session-persistence"));
                assert_eq!(value_of(&spec.argv, "--max-budget-usd"), Some("0.5"));
                assert_eq!(
                    value_of(&spec.argv, "--mcp-config"),
                    expected_mcp.to_str()
                );
                assert!(spec.argv.iter().any(|a| a == "--strict-mcp-config"));
                assert_eq!(
                    value_of(&spec.argv, "--setting-sources"),
                    Some(match config {
                        RoleConfig::User => "user",
                        RoleConfig::None | RoleConfig::Lean => "",
                    })
                );

                let tools = value_of(&spec.argv, "--tools").unwrap();
                for forbidden in ["Bash", "Edit", "Write", "NotebookEdit", "MultiEdit", "PowerShell"] {
                    assert!(!tools.contains(forbidden), "{forbidden} found in {tools}");
                }
            }
        }
    }

    #[test]
    fn write_optimize_settings_writes_empty_mcp_config_mode_0600() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::{SystemTime, UNIX_EPOCH};

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "collide-opt-settings-{}-{stamp}",
            std::process::id()
        ));
        write_optimize_settings(&dir).unwrap();

        let mcp_path = dir.join(MCP_FILE);
        assert_eq!(
            fs::read_to_string(&mcp_path).unwrap(),
            r#"{"mcpServers":{}}"#
        );
        assert_eq!(
            fs::metadata(&mcp_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let settings_path = dir.join(SETTINGS_FILE);
        assert_eq!(
            fs::read_to_string(&settings_path).unwrap(),
            r#"{"autoMemoryEnabled":false}"#
        );
        assert_eq!(
            fs::metadata(&settings_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn omits_budget_flag_when_none_and_refuses_non_positive() {
        let dir = PathBuf::from("/tmp/collide-opt-test");
        let spec = optimize_launch_spec(&profile(&dir, true, None)).unwrap();
        assert!(value_of(&spec.argv, "--max-budget-usd").is_none());
        assert!(optimize_launch_spec(&profile(&dir, true, Some(0.0))).is_err());
        assert!(optimize_launch_spec(&profile(&dir, true, Some(-1.0))).is_err());
    }

    #[test]
    fn repo_budget_applies_even_when_no_spend_cap_is_on() {
        let user = ConfigFile::default();
        let mut repo = ConfigFile::default();
        repo.ask.budget_usd = Some(0.25);
        let layers = agent_layers(&AgentInputs {
            user: &user,
            user_board: &user,
            repo: &repo,
        });
        let agent = layers.agents.first().unwrap();
        assert_eq!(resolve_optimize_budget(agent, false), (Some(0.25), true));
        assert_eq!(resolve_optimize_budget(agent, true), (Some(0.25), true));

        let no_repo = ConfigFile::default();
        let layers_no_repo = agent_layers(&AgentInputs {
            user: &user,
            user_board: &user,
            repo: &no_repo,
        });
        let agent_no_repo = layers_no_repo.agents.first().unwrap();
        assert_eq!(
            resolve_optimize_budget(agent_no_repo, false),
            (Some(DEFAULT_OPTIMIZE_BUDGET_USD), false)
        );
        assert_eq!(resolve_optimize_budget(agent_no_repo, true), (None, false));
    }

    #[test]
    fn no_time_limit_clears_timeout() {
        let user = ConfigFile::default();
        let layers = agent_layers(&AgentInputs {
            user: &user,
            user_board: &user,
            repo: &user,
        });
        let agent = layers.agents.first().unwrap();
        assert!(resolve_optimize_timeout(agent, false).is_some());
        assert!(resolve_optimize_timeout(agent, true).is_none());
    }
}
