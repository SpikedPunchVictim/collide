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
//!    egress proxy and appends explicit terminal `(deny file-write* (subpath <git dir>))` and
//!    `(deny file-write* (subpath <worktree>))` rules so the OS sandbox forbids worktree and git writes regardless of
//!    CLI behavior.
//!
//! ## Git, config and `cwd` isolation (`ts-0336-rv`)
//! The worktree under review is untrusted, and so is the git config it reads (`.git/config`, `config.worktree`, any
//! `include.path`): a builder phase can write them. [`ReadOnlyReviewerAdapter::launch`] therefore:
//! - strips every inherited `GIT_*` variable and injects [`git_hygiene_env`]: no system or global config, the
//!   [`GIT_HYGIENE_OVERRIDES`] (`core.hooksPath`, `diff.external`, `core.fsmonitor`, `core.pager`,
//!   `core.attributesFile`, `credential.helper`), `GIT_PAGER=cat`, and `GIT_ATTR_SOURCE` set to the empty tree of the
//!   repository's object format so the worktree's `.gitattributes` assign no driver;
//! - reads the repository's config once at launch ([`read_repo_git_config`]) and neutralizes every attribute driver
//!   and transport command it defines ([`neutralized_value`]): `filter.*.clean|smudge|process`,
//!   `diff.*.textconv|command`, `merge.*.driver`, `remote.*.uploadpack|receivepack` and `gpg[.*].program`. This also
//!   covers drivers assigned from `$GIT_DIR/info/attributes`, which `GIT_ATTR_SOURCE` does not reach. The reviewer's
//!   Seatbelt profile forbids writes to the git dir, so it cannot add a driver after the read;
//! - gives each phase its own empty `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` and working directory under the run's temp
//!   folder ([`ReviewerPhaseDirs`]). `HOME` is unchanged, so provider sign-in (`~/.codex`, `~/.gemini`) still resolves;
//! - runs the CLI from that empty working directory, never the worktree, so project-local CLI config (`.codex/`,
//!   `.gemini/settings.json` with its MCP servers and hooks, `AGENTS.md`, `GEMINI.md`) is not auto-loaded. The
//!   worktree reaches the CLI explicitly: `--include-directories <worktree>` for Gemini, a read-anywhere `read-only`
//!   sandbox with `--skip-git-repo-check` for Codex, and a first line in the prompt naming the path for both.
//!
//! `diff.external` cannot be emptied: git 2.50 tries to run the empty command and `git diff` dies (measured). It is
//! set instead to [`EXTERNAL_DIFF_SHIM`], a shell function that prints a plain unified diff, so `git diff` keeps
//! working and the planted command never runs.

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
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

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

    /// Whether this CLI can run from a neutral empty working directory and still reach the worktree explicitly
    /// (`ts-0336-rv`).
    ///
    /// - Codex: `codex exec` refuses to start outside a git repository unless `--skip-git-repo-check` is given, and its
    ///   `read-only` sandbox lets the agent read any path, so the worktree is reached by absolute path (named in the
    ///   prompt). Project config and `AGENTS.md` are looked up from the working root, which is then empty.
    /// - Gemini: `--include-directories` adds the worktree to the workspace its file tools may read; workspace
    ///   settings (`.gemini/settings.json`) are read from the working directory only, and `GEMINI.md` from included
    ///   directories only when `context.loadMemoryFromIncludeDirectories` is set (off by default).
    ///
    /// Both from the CLIs' documentation (inferred); the real-CLI check is
    /// `opt_in_real_cli_neutral_cwd_reads_the_worktree` in `host/tests/readonly_reviewer.rs`.
    pub fn supports_neutral_cwd(self) -> bool {
        match self {
            Self::Codex | Self::Gemini => true,
        }
    }

    /// Environment scrubbing rules: strip nested tool variables and every inherited git variable (`GIT_DIR`,
    /// `GIT_EXTERNAL_DIFF`, `GIT_CONFIG_PARAMETERS`, ...; the launch adds its own, [`git_hygiene_env`]), and keep only
    /// this provider's own auth keys.
    pub fn env_strip(self) -> EnvStrip {
        match self {
            Self::Codex => EnvStrip {
                names: Vec::new(),
                prefixes: vec!["CODEX_".to_string(), "GIT_".to_string()],
                keep_names: vec!["OPENAI_API_KEY".to_string()],
                keep_prefixes: vec!["OPENAI_".to_string()],
            },
            Self::Gemini => EnvStrip {
                names: Vec::new(),
                prefixes: vec!["GEMINI_CLI_".to_string(), "GIT_".to_string()],
                keep_names: vec!["GEMINI_API_KEY".to_string(), "GOOGLE_API_KEY".to_string()],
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
    neutral_cwd: bool,
}

impl ReadOnlyReviewerAdapter {
    pub fn new(kind: ReadOnlyReviewerKind) -> Self {
        Self {
            kind,
            program_override: None,
            neutral_cwd: kind.supports_neutral_cwd(),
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

    /// Runs the CLI from the worktree instead of a neutral empty folder (`false`), for a CLI version that cannot
    /// reach the worktree otherwise. The git hygiene and the XDG roots apply either way.
    pub fn with_neutral_cwd(mut self, neutral: bool) -> Self {
        self.neutral_cwd = neutral && self.kind.supports_neutral_cwd();
        self
    }

    pub fn kind(&self) -> ReadOnlyReviewerKind {
        self.kind
    }

    /// Whether launches run from a neutral empty working directory.
    pub fn neutral_cwd(&self) -> bool {
        self.neutral_cwd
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

        // Fail closed: no launch without the per-phase folders and the repository's drivers neutralized.
        let dirs = ReviewerPhaseDirs::for_request(request);
        dirs.prepare().map_err(|message| LaunchError::Invalid {
            message: format!(
                "`{}` reviewer: could not prepare its isolated folders: {message}",
                self.kind.agent_name()
            ),
        })?;
        let git_config = read_repo_git_config(&request.cwd).map_err(|message| LaunchError::Invalid {
            message: format!(
                "`{}` reviewer: could not read the worktree's git config to neutralize its drivers: {message}",
                self.kind.agent_name()
            ),
        })?;
        let worktree = request.cwd.to_string_lossy().into_owned();

        let mut argv = vec![self.program().to_string()];
        match self.kind {
            ReadOnlyReviewerKind::Codex => {
                argv.extend([
                    "exec".to_string(),
                    "--sandbox".to_string(),
                    "read-only".to_string(),
                    "--json".to_string(),
                ]);
                if self.neutral_cwd {
                    // The neutral folder is not a git repository.
                    argv.push("--skip-git-repo-check".to_string());
                }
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
                if self.neutral_cwd {
                    argv.push("--include-directories".to_string());
                    argv.push(worktree.clone());
                }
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
        env.insert("COLLIDE_REVIEW_WORKTREE".to_string(), worktree);
        env.extend(git_hygiene_env(&git_config));
        env.insert(
            "XDG_CONFIG_HOME".to_string(),
            dirs.config.to_string_lossy().into_owned(),
        );
        env.insert(
            "XDG_CACHE_HOME".to_string(),
            dirs.cache.to_string_lossy().into_owned(),
        );

        Ok(LaunchSpec {
            argv,
            env,
            env_strip: self.kind.env_strip(),
            cwd: if self.neutral_cwd {
                dirs.cwd
            } else {
                request.cwd.clone()
            },
        })
    }

    fn session(&self, request: &LaunchRequest) -> Box<dyn AgentSession + Send> {
        let session_id = match &request.session {
            SessionStart::Assign { uuid } => Some(uuid.clone()),
            SessionStart::Resume { id } => Some(id.clone()),
            SessionStart::AgentAssigned {} => None,
        };
        let mut session = ReadOnlyReviewerSession::new(self.kind, session_id);
        if self.neutral_cwd {
            session = session.with_workspace(request.cwd.clone());
        }
        Box::new(session)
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
    let git_dir = config
        .plan
        .git_dir
        .to_str()
        .ok_or_else(|| SeatbeltError::UnsafePath {
            context: "readonly-git-dir",
            path: config.plan.git_dir.display().to_string(),
        })?;
    let escape = |path: &str| path.replace('\\', "\\\\").replace('"', "\\\"");
    // The git dir holds the config whose drivers the launch neutralized (ts-0336-rv): the reviewer may not add one.
    sbpl.push_str("\n; Read-only reviewer enforcement: forbid all writes inside the git dir\n");
    sbpl.push_str(&format!(
        "(deny file-write* (subpath \"{}\"))\n",
        escape(git_dir)
    ));
    sbpl.push_str("; Read-only reviewer enforcement: forbid all writes inside worktree\n");
    sbpl.push_str(&format!(
        "(deny file-write* (subpath \"{}\"))\n",
        escape(worktree)
    ));
    Ok(sbpl)
}

/// The shell function git runs as `diff.external` for a reviewer (`ts-0336-rv`): a plain unified diff of the two
/// sides, with `a/` and `b/` labels. Git appends `path old-file old-hex old-mode new-file new-hex new-mode` (one
/// argument for an unmerged path) and dies when the command exits non-zero, so `diff`'s "files differ" status 1 is
/// mapped to success and only a real failure (2) is passed on.
pub const EXTERNAL_DIFF_SHIM: &str = r#"f() { [ "$#" -ge 7 ] || { printf '* Unmerged path %s\n' "$1"; return 0; }; diff -u --label "a/$1" --label "b/$1" -- "$2" "$5"; [ "$?" -le 1 ]; }; f"#;

/// The git config every reviewer launch overrides, in this order, through `GIT_CONFIG_COUNT` (`ts-0336-rv`).
/// Environment entries come after every config file, so they win over the worktree's `.git/config`.
pub const GIT_HYGIENE_OVERRIDES: [(&str, &str); 6] = [
    ("core.hooksPath", "/dev/null"),
    ("diff.external", EXTERNAL_DIFF_SHIM),
    ("core.fsmonitor", "false"),
    ("core.pager", "cat"),
    ("core.attributesFile", "/dev/null"),
    ("credential.helper", ""),
];

/// The empty tree of a SHA-1 repository. Git knows it without the object being stored.
pub const EMPTY_TREE_SHA1: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
/// The empty tree of a SHA-256 repository (`extensions.objectFormat = sha256`).
pub const EMPTY_TREE_SHA256: &str =
    "6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321";

/// What a reviewer launch needs from the worktree's git config: the keys it defines (with every include followed)
/// and the repository's object format.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoGitConfig {
    pub keys: BTreeSet<String>,
    pub sha256: bool,
}

impl RepoGitConfig {
    /// Parses `git config --list -z` output: entries end in NUL, and a key is separated from its value by a newline
    /// (a key with no value has no newline).
    pub fn parse(listing: &[u8]) -> Self {
        let mut config = Self::default();
        for entry in listing.split(|b| *b == 0).filter(|e| !e.is_empty()) {
            let text = String::from_utf8_lossy(entry);
            let (key, value) = match text.split_once('\n') {
                Some((key, value)) => (key, Some(value)),
                None => (text.as_ref(), None),
            };
            if key.eq_ignore_ascii_case("extensions.objectformat")
                && value.is_some_and(|v| v.eq_ignore_ascii_case("sha256"))
            {
                config.sha256 = true;
            }
            config.keys.insert(key.to_string());
        }
        config
    }

    fn empty_tree(&self) -> &'static str {
        if self.sha256 {
            EMPTY_TREE_SHA256
        } else {
            EMPTY_TREE_SHA1
        }
    }
}

/// Reads the git config `git` would apply in `worktree`, with no system or global file and no inherited `GIT_*`
/// variable. `git config --list` runs no hook, driver or pager.
pub fn read_repo_git_config(worktree: &Path) -> Result<RepoGitConfig, String> {
    let mut command = Command::new("git");
    command
        .args(["config", "--list", "-z"])
        .current_dir(worktree);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null");
    let output = command
        .output()
        .map_err(|error| format!("git config in {}: {error}", worktree.display()))?;
    if !output.status.success() {
        return Err(format!(
            "git config in {} exited with {}: {}",
            worktree.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(RepoGitConfig::parse(&output.stdout))
}

/// The value a reviewer launch gives a config key that names a command git may run for a read-only command, or
/// `None` for any other key. Sections and variable names compare without case; subsections (driver and remote names)
/// are kept as written.
///
/// - `filter.<d>.clean` and `.smudge` become `cat`, and `.process` empty: the driver passes content through;
/// - `diff.<d>.textconv` becomes `cat`, and `diff.<d>.command` the [`EXTERNAL_DIFF_SHIM`];
/// - `merge.<d>.driver`, `remote.<r>.uploadpack` and `.receivepack` become `false`;
/// - `gpg.program` and `gpg.<format>.program` become `false`: signatures cannot be checked, and nothing planted runs.
pub fn neutralized_value(key: &str) -> Option<&'static str> {
    let (section, rest) = key.split_once('.')?;
    let (subsection, variable) = match rest.rsplit_once('.') {
        Some((sub, var)) => (Some(sub), var),
        None => (None, rest),
    };
    let section = section.to_ascii_lowercase();
    let variable = variable.to_ascii_lowercase();
    match (section.as_str(), subsection.is_some(), variable.as_str()) {
        ("filter", true, "clean" | "smudge") => Some("cat"),
        ("filter", true, "process") => Some(""),
        ("diff", true, "textconv") => Some("cat"),
        ("diff", true, "command") => Some(EXTERNAL_DIFF_SHIM),
        ("merge", true, "driver") => Some("false"),
        ("remote", true, "uploadpack" | "receivepack") => Some("false"),
        ("gpg", _, "program") => Some("false"),
        _ => None,
    }
}

/// The git environment of a reviewer launch (`ts-0336-rv`): no system or global config, [`GIT_HYGIENE_OVERRIDES`]
/// then every driver of `config` neutralized ([`neutralized_value`]) as `GIT_CONFIG_COUNT` entries, `GIT_PAGER=cat`,
/// no terminal prompt, and `GIT_ATTR_SOURCE` at the empty tree so the worktree's `.gitattributes` assign nothing.
pub fn git_hygiene_env(config: &RepoGitConfig) -> BTreeMap<String, String> {
    let mut entries: Vec<(String, String)> = GIT_HYGIENE_OVERRIDES
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    entries.extend(
        config
            .keys
            .iter()
            .filter_map(|key| neutralized_value(key).map(|value| (key.clone(), value.to_string()))),
    );

    let mut env = BTreeMap::new();
    for (name, value) in [
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_CONFIG_SYSTEM", "/dev/null"),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_PAGER", "cat"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_ATTR_SOURCE", config.empty_tree()),
    ] {
        env.insert(name.to_string(), value.to_string());
    }
    env.insert("GIT_CONFIG_COUNT".to_string(), entries.len().to_string());
    for (i, (key, value)) in entries.into_iter().enumerate() {
        env.insert(format!("GIT_CONFIG_KEY_{i}"), key);
        env.insert(format!("GIT_CONFIG_VALUE_{i}"), value);
    }
    env
}

/// One reviewer phase's own folders under the run's temp folder (`ts-0336-rv`): `config` and `cache` for
/// `XDG_CONFIG_HOME` and `XDG_CACHE_HOME`, and `cwd`, the empty working directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewerPhaseDirs {
    pub root: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
    pub cwd: PathBuf,
}

impl ReviewerPhaseDirs {
    /// `<run temp>/reviewers/<phase>-<session>`, each part reduced to `[A-Za-z0-9._-]`.
    pub fn for_request(request: &LaunchRequest) -> Self {
        let session = match &request.session {
            SessionStart::Assign { uuid } => uuid.as_str(),
            SessionStart::Resume { id } => id.as_str(),
            SessionStart::AgentAssigned {} => "agent",
        };
        let name = format!("{}-{}", path_safe(&request.phase_name), path_safe(session));
        let root = request.sandbox.run_temp.join("reviewers").join(name);
        Self {
            config: root.join("config"),
            cache: root.join("cache"),
            cwd: root.join("cwd"),
            root,
        }
    }

    /// Makes the folders, and empties the working directory if an earlier launch left anything in it.
    pub fn prepare(&self) -> Result<(), String> {
        if self.cwd.exists() {
            std::fs::remove_dir_all(&self.cwd)
                .map_err(|error| format!("{}: {error}", self.cwd.display()))?;
        }
        for dir in [&self.config, &self.cache, &self.cwd] {
            std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        }
        Ok(())
    }
}

fn path_safe(text: &str) -> String {
    let safe: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    match safe.trim_matches('.') {
        "" => "_".to_string(),
        trimmed => trimmed.to_string(),
    }
}

/// Sans-IO [`AgentSession`] for [`ReadOnlyReviewerAdapter`].
#[derive(Debug, Clone)]
pub struct ReadOnlyReviewerSession {
    kind: ReadOnlyReviewerKind,
    session_id: Option<String>,
    workspace: Option<PathBuf>,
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
            workspace: None,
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

    /// Names the worktree under review in the first turn, for a CLI started from a neutral working directory
    /// (`ts-0336-rv`).
    pub fn with_workspace(mut self, worktree: PathBuf) -> Self {
        self.workspace = Some(worktree);
        self
    }

    pub fn kind(&self) -> ReadOnlyReviewerKind {
        self.kind
    }

    fn parse_json_line(&mut self, value: &Value, wall_ns: u64) -> Vec<StampedEvent> {
        let mut events = Vec::new();
        let event_type = value.get("type").and_then(Value::as_str).unwrap_or("");

        // Capture agent-assigned session/thread id when present.
        if !self.bound
            && let Some(id) = value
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

        match event_type {
            // Codex JSONL: {"type":"item.completed","item":{"type":"agent_message","text":"..."}}
            "item.completed" | "item.updated" => {
                if let Some(item) = value.get("item") {
                    let item_type = item.get("type").and_then(Value::as_str).unwrap_or("");
                    match item_type {
                        "agent_message" | "message" => {
                            if let Some(text) = item.get("text").and_then(Value::as_str)
                                && !text.is_empty()
                            {
                                self.chunks.push(text.to_string());
                                events.push(StampedEvent {
                                    wall_ns: Some(wall_ns),
                                    event: AgentEvent::Message {
                                        text: text.to_string(),
                                    },
                                });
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
                if (role == "assistant" || role == "model")
                    && let Some(text) = value
                        .get("content")
                        .or_else(|| value.get("text"))
                        .and_then(Value::as_str)
                    && !text.is_empty()
                {
                    self.chunks.push(text.to_string());
                    events.push(StampedEvent {
                        wall_ns: Some(wall_ns),
                        event: AgentEvent::Message {
                            text: text.to_string(),
                        },
                    });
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
        if !self.bound
            && let Some(id) = self.session_id.clone()
        {
            self.bound = true;
            events.push(StampedEvent {
                wall_ns: None,
                event: AgentEvent::SessionBound { id },
            });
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
        let first = !self.turn_sent;
        self.turn_sent = true;
        let mut payload = Vec::new();
        if let (true, Some(worktree)) = (first, &self.workspace) {
            let path = worktree.display();
            payload.extend_from_slice(
                format!(
                    "The read-only workspace to review is {path}. Your working directory is an empty scratch \
                     folder: read the workspace by absolute path (for git, `git -C {path} ...`).\n\n"
                )
                .as_bytes(),
            );
        }
        payload.extend_from_slice(text.as_bytes());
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
