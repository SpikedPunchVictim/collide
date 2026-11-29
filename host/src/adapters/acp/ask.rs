//! The ask profile of an ACP agent (ts-0208-dx; 0.3, ACP profile; The ask agent is a separate role). An ACP agent is
//! the ask agent with the engine of this folder and no new trait: this module builds what is different about an ask,
//! as `claude::ask` does for Claude. Nothing starts here and nothing is written.
//!
//! ## What an ask launch is
//!
//! - **The program** is the entry's `command`: a name is found on the `PATH` of the base environment and nowhere else,
//!   and a path must be absolute. The arguments are the entry's `args`, and `--mdns`, a `--hostname` that is not
//!   loopback and `--cors` are refused with a message that names the flag ([`refused_acp_args`], which settings load
//!   applies too: this is the check at the launch).
//! - **The environment** is `PATH` and `HOME` of the base environment, then the entry's `env` lines, and nothing else
//!   of the person's shell. The secrets are added by the shim, out of the keychain. For an agent whose command is
//!   `opencode` the environment also holds [`OPENCODE_CONFIG_VAR`] ([`OPENCODE_CONFIG`]). The daemon adds its own run
//!   markers on top, as for every ask, so a stop and a sweep find the child.
//! - **The working folder** is the first readable folder.
//! - **The first prompt** is [`ask_first_prompt`]: ACP has no system prompt, so Collide's fixed ask prompt
//!   ([`ACP_ASK_PROMPT`], Claude's with its tool-naming sentence made generic) comes first, then the request as typed.
//!   The request alone is what the ask's events and record keep; the composed prompt is only what the agent is sent.
//! - **`session/new`** carries the endpoint as an HTTP MCP server named [`SERVER_NAME`], with the ask token in an
//!   `Authorization: Bearer` header: the token is in no argument and no environment variable. `initialize` is the
//!   probe: [`AcpOptions::requiring_http_mcp`] makes the session write no `session/new` for an agent that does not say
//!   it takes HTTP servers. The model is the entry's.
//!
//! ## The permission rule
//!
//! [`AskPermissions::decide`]: a request of kind `read` or `search` whose every reported path, after `realpath`, is
//! inside a readable folder, also after `realpath`, is allowed once. Everything else is refused: any other kind, a
//! request with no path, a path that is not absolute or that cannot be resolved, a path outside. The paths are the
//! agent's own report (`toolCall.locations`, [`PermissionRequest::paths`]), so the rule confines what the agent
//! says it touches and cannot see what it does not say. A request that may be allowed but offers no `allow_once` is
//! answered `Cancel`, which is not "unanswerable". The paths are resolved when the request comes, not when the ask
//! starts, so a link changed in between is judged by where it points then.
//!
//! ## opencode
//!
//! opencode lets a write and a shell command through by default; `{"edit":"deny","bash":"deny"}` stopped those, and
//! the model then used `task` to start a sub-agent that called `webfetch` (ts-0198-tf). A block denies what it names,
//! so [`OPENCODE_CONFIG`] names `edit`, `bash`, `webfetch` and `task`. `task` is not verified as a permission key.
//! The configuration goes in the environment variable [`OPENCODE_CONFIG_VAR`], so no file is written into a readable
//! folder or a repository. It is not measured against a real opencode: the Test-this-agent probe (ts-0209-kb) is what
//! shows whether the agent is confined. An entry whose `env` or `secrets` name the variable is refused at the launch,
//! with a message that names it, and does not replace Collide's: a quiet replacement would lose the confinement, and
//! a quiet ignore would hide that the person's own setting is not used.
//!
//! opencode makes each session's title with its `small_model`. Unset, that was its own hosted model, and it sent the
//! first prompt there although the entry's model was local (ts-0228-dw). So an entry that names a model gets it as
//! `small_model` too. An entry with no model leaves both to opencode, which may pick a hosted one. opencode's own log
//! keeps the session's MCP header, the ask token among it, in plain text; the token ends with the ask (0.2).

use super::options::{AcpOptions, McpServer};
use crate::file_run::find_on_path;
use collide_core::adapter::LaunchError;
use collide_core::agent::{PermissionOptionKind, PermissionReply, PermissionRequest, ToolKind};
use collide_core::settings::refused_acp_args;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Collide's fixed ask prompt for an ACP agent: Claude's ([`crate::adapters::claude::ask::ASK_PROMPT`]) with its second
/// sentence made generic, as the agent's tools are not Claude's. Every other sentence is the same text (they share
/// [`crate::ask_prompt`]).
pub const ACP_ASK_PROMPT: &str = crate::ask_prompt::ask_prompt!(
    "Use the collide query tool to read tasks and runs, and your read and search tools to read the code folder you \
     are in (read only).\n"
);

/// The text of an ask's first `session/prompt`. ACP has no system prompt, so the fixed prompt comes first, then a blank
/// line, "The request:" and the request as the person typed it. One text block with a plain separator: the session
/// writes one text block for a first prompt, and two would need a change to it that this does not.
pub fn ask_first_prompt(request: &str) -> String {
    format!("{ACP_ASK_PROMPT}\n\nThe request:\n{request}")
}

/// The name of the ask's MCP server in `session/new`.
pub const SERVER_NAME: &str = "collide";

/// The command, by its file name, that gets [`OPENCODE_CONFIG`].
pub const OPENCODE: &str = "opencode";

/// The variable opencode reads its configuration from, as JSON.
pub const OPENCODE_CONFIG_VAR: &str = "OPENCODE_CONFIG_CONTENT";

/// opencode's permission block for an ask: no edit, no shell command, no fetch and no sub-agent task. Not measured
/// against a real opencode, and `task` is not verified as a key (see the module docs).
pub const OPENCODE_CONFIG: &str =
    r#"{"permission":{"edit":"deny","bash":"deny","webfetch":"deny","task":"deny"}}"#;

/// What an ask needs from an ACP entry and from the daemon. The caller has resolved the entry: `<board root>` in the
/// folders is a path.
#[derive(Debug, Clone, PartialEq)]
pub struct AcpAskProfile {
    /// The entry's id, as a message names it.
    pub agent: String,
    pub command: String,
    pub args: Vec<String>,
    /// The model as the agent knows it; `None` keeps the agent's own.
    pub model: Option<String>,
    /// The folders the ask may read, as absolute paths. The first is the working folder. At least one.
    pub read: Vec<PathBuf>,
    /// The entry's `env` lines.
    pub env: BTreeMap<String, String>,
    /// The names of the entry's `secrets`: the values never come here.
    pub secrets: Vec<String>,
    pub endpoint: String,
    pub token: String,
    /// `PATH` and `HOME` of the base environment: the only variables of the person's shell that reach the child.
    pub path: Option<String>,
    pub home: Option<String>,
}

/// What a launch is, short of starting it.
#[derive(Debug, Clone, PartialEq)]
pub struct AcpAskLaunch {
    /// The program, as a path.
    pub program: PathBuf,
    pub args: Vec<String>,
    /// The whole environment of the child, but for the secrets (the shim adds them) and the run markers (the daemon
    /// adds them).
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
    /// What the session is built from: the first prompt is [`ask_first_prompt`] of the request: the fixed ask prompt,
    /// then the request as it was typed.
    pub options: AcpOptions,
}

fn invalid<T>(message: String) -> Result<T, LaunchError> {
    Err(LaunchError::Invalid { message })
}

/// The launch of an ask for `profile`, with [`ask_first_prompt`] of `request` as its first prompt. A profile that
/// cannot make one is a [`LaunchError::Invalid`] that says why, in plain text.
pub fn acp_ask_launch(profile: &AcpAskProfile, request: &str) -> Result<AcpAskLaunch, LaunchError> {
    let Some(first) = profile.read.first() else {
        return invalid(
            "the ask has no readable folder, so it has no working directory (give the entry at least one in `read`)"
                .into(),
        );
    };
    if profile.endpoint.is_empty() || profile.token.is_empty() {
        return invalid("the ask has no endpoint or no token to give the agent".into());
    }
    let refused = refused_acp_args(&profile.args);
    if !refused.is_empty() {
        let said: Vec<String> = refused
            .iter()
            .map(|(flag, why)| format!("`{flag}` ({why})"))
            .collect();
        return invalid(format!(
            "`{}` is started with {}, which Collide refuses",
            profile.agent,
            said.join(", ")
        ));
    }
    let program = find_program(&profile.command, profile.path.as_deref())?;
    let mut env = BTreeMap::new();
    if let Some(path) = &profile.path {
        env.insert("PATH".to_string(), path.clone());
    }
    if let Some(home) = &profile.home {
        env.insert("HOME".to_string(), home.clone());
    }
    env.extend(profile.env.clone());
    if is_opencode(&profile.command) {
        let names = profile.env.keys().chain(profile.secrets.iter());
        if names.into_iter().any(|name| name == OPENCODE_CONFIG_VAR) {
            return invalid(format!(
                "`{}` sets {OPENCODE_CONFIG_VAR}, which Collide sets for opencode to deny edit, bash, webfetch and \
                 task: take it out of `env` and `secrets`",
                profile.agent
            ));
        }
        env.insert(
            OPENCODE_CONFIG_VAR.to_string(),
            opencode_config(profile.model.as_deref()),
        );
    }
    let mut options = AcpOptions::new(first.clone(), ask_first_prompt(request))
        .with_mcp_servers(vec![McpServer::Http {
            name: SERVER_NAME.to_string(),
            url: profile.endpoint.clone(),
            headers: vec![(
                "Authorization".to_string(),
                format!("Bearer {}", profile.token),
            )],
        }])
        .requiring_http_mcp();
    if let Some(model) = &profile.model {
        options = options.with_model(model.clone());
    }
    Ok(AcpAskLaunch {
        program,
        args: profile.args.clone(),
        env,
        cwd: first.clone(),
        options,
    })
}

/// [`OPENCODE_CONFIG`], with `small_model` set to the entry's model when it names one, so that opencode makes the
/// session's title with that model too (see the module docs).
fn opencode_config(model: Option<&str>) -> String {
    let Some(model) = model else {
        return OPENCODE_CONFIG.to_string();
    };
    let mut config: serde_json::Value =
        serde_json::from_str(OPENCODE_CONFIG).expect("OPENCODE_CONFIG is JSON");
    config["small_model"] = serde_json::Value::String(model.to_string());
    config.to_string()
}

/// Whether the command is opencode: the file name of the command, not a part of it.
fn is_opencode(command: &str) -> bool {
    Path::new(command)
        .file_name()
        .is_some_and(|name| name == OPENCODE)
}

/// The program of `command`: a name on `path`, or an absolute path to an executable file.
fn find_program(command: &str, path: Option<&str>) -> Result<PathBuf, LaunchError> {
    if command.is_empty() {
        return invalid("the entry has no `command`".into());
    }
    if !command.contains('/') {
        return find_on_path(command, path)
            .map_or_else(|| invalid(format!("`{command}` was not found on PATH")), Ok);
    }
    let program = Path::new(command);
    if !program.is_absolute() {
        return invalid(format!(
            "`{command}` must be an absolute path, or a name that is found on PATH"
        ));
    }
    let executable = fs::metadata(program)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0);
    if !executable {
        return invalid(format!("`{command}` is not an executable file"));
    }
    Ok(program.to_path_buf())
}

/// What the rule says to one request: the reply to give it and, when the request was not allowed, why.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub reply: PermissionReply,
    /// `None` for an allow. Otherwise the reason, for the daemon's log: never the agent's input.
    pub refused: Option<String>,
}

/// The ask's permission rule over the readable folders.
#[derive(Debug, Clone)]
pub struct AskPermissions {
    read: Vec<PathBuf>,
}

impl AskPermissions {
    /// The rule for these readable folders, as the profile has them. They are resolved at each decision.
    pub fn new(read: Vec<PathBuf>) -> Self {
        Self { read }
    }

    /// The reply to `request` (see the module docs).
    pub fn decide(&self, request: &PermissionRequest) -> Decision {
        let refuse = |why: String| Decision {
            reply: PermissionReply::Deny { message: None },
            refused: Some(why),
        };
        if !matches!(request.kind, ToolKind::Read | ToolKind::Search) {
            return refuse(format!(
                "a {} request is refused: an ask may only read and search",
                format!("{:?}", request.kind).to_lowercase()
            ));
        }
        if request.paths.is_empty() {
            let why = "the request reports no path, so it cannot be shown to be inside the readable folders";
            return refuse(why.into());
        }
        let roots: Vec<PathBuf> = self
            .read
            .iter()
            .filter_map(|root| fs::canonicalize(root).ok())
            .collect();
        for path in &request.paths {
            let given = Path::new(path);
            if !given.is_absolute() {
                return refuse(format!("`{path}` is not an absolute path"));
            }
            match fs::canonicalize(given) {
                Err(error) => return refuse(format!("`{path}` cannot be resolved: {error}")),
                Ok(real) if roots.iter().any(|root| real.starts_with(root)) => {}
                Ok(real) => {
                    return refuse(format!(
                        "`{path}` is outside the readable folders (it resolves to `{}`)",
                        real.display()
                    ));
                }
            }
        }
        if request
            .options
            .iter()
            .any(|option| option.kind == PermissionOptionKind::AllowOnce)
        {
            Decision {
                reply: PermissionReply::Allow {},
                refused: None,
            }
        } else {
            Decision {
                reply: PermissionReply::Cancel {},
                refused: Some(
                    "the agent offered no allow_once option, so the request is cancelled".into(),
                ),
            }
        }
    }
}
