//! The ask profile of an ACP agent (ts-0208-dx): the child's environment and working folder, `session/new`'s server
//! entry with the ask token in a header, `initialize` as the probe for HTTP MCP servers, and the arguments that are
//! refused. No process starts for the launch tests: the profile is data, and the program is a file in a temp folder.
//! The probe tests play the fake ACP child under the real shim.

use super::common::TempRoot;
use super::fake::{play, recording};
use collide_core::adapter::{AgentSession, LaunchError, PhaseFailure, PhaseOutcome};
use collide_core::agent::AgentEvent;
use collide_core::journal::{Direction, read_journal};
use collide_host::adapters::acp::ask::{
    ACP_ASK_PROMPT, AcpAskLaunch, AcpAskProfile, OPENCODE_CONFIG, OPENCODE_CONFIG_VAR, SERVER_NAME,
    acp_ask_launch, ask_first_prompt,
};
use collide_host::adapters::acp::options::{AcpOptions, McpServer};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;

const ENDPOINT: &str = "http://127.0.0.1:41999/mcp";
/// 32 bytes, hex, as the shell makes one.
const TOKEN: &str = "5f2c9a41e07b3d68a1c4f90b72e5d3860c1f7a94b2d6e8350a4c9e1f7b3d5a62";

/// A temp folder with a `bin/` holding an executable of each name, and `read/` to read.
struct World {
    root: TempRoot,
}

impl World {
    fn new(programs: &[&str]) -> World {
        let root = TempRoot::new();
        fs::create_dir(root.join("bin")).unwrap();
        fs::create_dir(root.join("read")).unwrap();
        fs::create_dir(root.join("read-two")).unwrap();
        for name in programs {
            root.script(&format!("bin/{name}"), "#!/bin/sh\nexit 0\n");
        }
        World { root }
    }

    fn bin(&self) -> String {
        self.root.join("bin").display().to_string()
    }

    /// A profile for `command` that has `bin/` as its `PATH`, a `HOME` and `read/` to read.
    fn profile(&self, command: &str) -> AcpAskProfile {
        AcpAskProfile {
            agent: "mine".into(),
            command: command.into(),
            args: vec!["acp".into()],
            model: None,
            read: vec![self.root.join("read")],
            env: BTreeMap::new(),
            secrets: Vec::new(),
            endpoint: ENDPOINT.into(),
            token: TOKEN.into(),
            path: Some(self.bin()),
            home: Some("/home/stand-in".into()),
        }
    }
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

fn refusal(result: Result<AcpAskLaunch, LaunchError>) -> String {
    match result {
        Err(LaunchError::Invalid { message }) => message,
        other => panic!("expected the launch to be refused, got {other:?}"),
    }
}

fn launched(profile: &AcpAskProfile) -> AcpAskLaunch {
    acp_ask_launch(profile, "group the ready tasks").expect("the launch is made")
}

// ---- the environment ---------------------------------------------------------------------------------------------

#[test]
fn an_acp_agent_starts_with_path_home_and_what_the_settings_add_and_nothing_else() {
    // The port of the S6 test of the same name: argv `acp --x`, env `A=1` and `B=two=2`.
    let world = World::new(&["acp-agent"]);
    let mut profile = world.profile("acp-agent");
    profile.args = vec!["acp".into(), "--x".into()];
    profile.env = map(&[("A", "1"), ("B", "two=2")]);
    let launch = launched(&profile);
    assert_eq!(launch.args, ["acp", "--x"]);
    assert_eq!(
        launch.env,
        map(&[
            ("PATH", &world.bin()),
            ("HOME", "/home/stand-in"),
            ("A", "1"),
            ("B", "two=2")
        ])
    );
}

#[test]
fn for_opencode_the_environment_is_path_home_the_env_lines_and_the_permission_configuration() {
    let world = World::new(&["opencode"]);
    let mut profile = world.profile("opencode");
    profile.env = map(&[("A", "1")]);
    let launch = launched(&profile);
    assert_eq!(
        launch.env,
        map(&[
            ("PATH", &world.bin()),
            ("HOME", "/home/stand-in"),
            ("A", "1"),
            (OPENCODE_CONFIG_VAR, OPENCODE_CONFIG),
        ])
    );
}

#[test]
fn the_opencode_configuration_denies_edit_bash_webfetch_and_task() {
    let config: Value = serde_json::from_str(OPENCODE_CONFIG).expect("the configuration is JSON");
    assert_eq!(
        config,
        json!({ "permission": { "edit": "deny", "bash": "deny", "webfetch": "deny", "task": "deny" } })
    );
}

/// The configuration opencode is given for an ask, read back as JSON.
fn opencode_config_of(launch: &AcpAskLaunch) -> Value {
    let text = launch
        .env
        .get(OPENCODE_CONFIG_VAR)
        .expect("opencode gets a configuration");
    serde_json::from_str(text).expect("the configuration is JSON")
}

#[test]
fn for_opencode_with_a_model_the_title_is_made_with_that_model_too() {
    // Without `small_model` opencode titled the session with its hosted model, and sent it the first prompt (ts-0228).
    let world = World::new(&["opencode"]);
    let mut profile = world.profile("opencode");
    profile.model = Some("ollama/llama3.1:8b".into());
    assert_eq!(
        opencode_config_of(&launched(&profile)),
        json!({
            "permission": { "edit": "deny", "bash": "deny", "webfetch": "deny", "task": "deny" },
            "small_model": "ollama/llama3.1:8b",
        })
    );
}

#[test]
fn for_opencode_with_no_model_the_configuration_is_the_permission_block_alone() {
    let world = World::new(&["opencode"]);
    let launch = launched(&world.profile("opencode"));
    assert_eq!(
        launch.env.get(OPENCODE_CONFIG_VAR).map(String::as_str),
        Some(OPENCODE_CONFIG)
    );
}

#[test]
fn a_model_that_holds_a_quote_is_one_json_string_in_the_configuration() {
    let world = World::new(&["opencode"]);
    let mut profile = world.profile("opencode");
    profile.model = Some(r#"local/a"b\c"#.into());
    let config = opencode_config_of(&launched(&profile));
    assert_eq!(config["small_model"], json!(r#"local/a"b\c"#));
    assert_eq!(config["permission"]["bash"], json!("deny"));
}

#[test]
fn the_permission_configuration_is_for_a_command_named_opencode_by_its_basename_only() {
    let world = World::new(&["opencode", "opencode-x", "myopencode", "other"]);
    let bin = world.bin();
    for (command, set) in [
        ("opencode", true),
        (&format!("{bin}/opencode"), true),
        ("opencode-x", false),
        ("myopencode", false),
        ("other", false),
    ] {
        let launch = launched(&world.profile(command));
        assert_eq!(
            launch.env.contains_key(OPENCODE_CONFIG_VAR),
            set,
            "{command}"
        );
    }
}

#[test]
fn an_env_line_that_names_the_configuration_variable_of_opencode_is_refused_naming_it() {
    let world = World::new(&["opencode"]);
    let mut profile = world.profile("opencode");
    profile.env = map(&[(OPENCODE_CONFIG_VAR, r#"{"permission":{"bash":"allow"}}"#)]);
    let message = refusal(acp_ask_launch(&profile, "go"));
    assert!(message.contains(OPENCODE_CONFIG_VAR), "{message}");
}

#[test]
fn a_secret_that_names_the_configuration_variable_of_opencode_is_refused_naming_it() {
    let world = World::new(&["opencode"]);
    let mut profile = world.profile("opencode");
    profile.secrets = vec![OPENCODE_CONFIG_VAR.to_string()];
    let message = refusal(acp_ask_launch(&profile, "go"));
    assert!(message.contains(OPENCODE_CONFIG_VAR), "{message}");
}

#[test]
fn for_another_agent_an_env_line_with_that_name_is_the_persons_own_and_passes_through() {
    let world = World::new(&["other"]);
    let mut profile = world.profile("other");
    profile.env = map(&[(OPENCODE_CONFIG_VAR, "{}")]);
    let launch = launched(&profile);
    assert_eq!(
        launch.env.get(OPENCODE_CONFIG_VAR).map(String::as_str),
        Some("{}")
    );
}

#[test]
fn no_home_in_the_base_environment_means_no_home_for_the_child() {
    let world = World::new(&["other"]);
    let mut profile = world.profile("other");
    profile.home = None;
    assert_eq!(launched(&profile).env, map(&[("PATH", &world.bin())]));
}

#[test]
fn neither_the_token_nor_the_request_is_in_the_arguments_or_the_environment() {
    let world = World::new(&["opencode"]);
    let launch = launched(&world.profile("opencode"));
    let text = format!("{:?} {:?}", launch.args, launch.env);
    assert!(!text.contains(TOKEN), "{text}");
    assert!(!text.contains("group the ready tasks"), "{text}");
}

#[test]
fn an_empty_endpoint_or_token_is_refused_because_the_agent_would_only_fail_later() {
    let world = World::new(&["other"]);
    for (endpoint, token) in [("", TOKEN), (ENDPOINT, "")] {
        let mut profile = world.profile("other");
        profile.endpoint = endpoint.into();
        profile.token = token.into();
        let message = refusal(acp_ask_launch(&profile, "go"));
        assert!(message.contains("endpoint"), "{message}");
    }
}

#[test]
fn the_working_folder_is_the_first_readable_folder() {
    let world = World::new(&["other"]);
    let mut profile = world.profile("other");
    profile.read = vec![world.root.join("read-two"), world.root.join("read")];
    assert_eq!(launched(&profile).cwd, world.root.join("read-two"));
}

#[test]
fn an_entry_with_no_readable_folder_is_refused_in_plain_text() {
    let world = World::new(&["other"]);
    let mut profile = world.profile("other");
    profile.read = Vec::new();
    let message = refusal(acp_ask_launch(&profile, "go"));
    assert!(message.contains("readable folder"), "{message}");
}

// ---- the program -------------------------------------------------------------------------------------------------

#[test]
fn a_command_is_looked_up_on_the_base_path_and_nowhere_else() {
    let world = World::new(&["other"]);
    let launch = launched(&world.profile("other"));
    assert_eq!(launch.program, world.root.join("bin/other"));
    let mut profile = world.profile("other");
    profile.path = Some(super::common::SYSTEM_PATH.into());
    let message = refusal(acp_ask_launch(&profile, "go"));
    assert_eq!(message, "`other` was not found on PATH");
    profile.path = None;
    assert_eq!(
        refusal(acp_ask_launch(&profile, "go")),
        "`other` was not found on PATH"
    );
}

#[test]
fn an_absolute_command_is_used_as_it_is_and_a_relative_path_is_refused() {
    let world = World::new(&["other"]);
    let absolute = world.root.join("bin/other");
    let launch = launched(&world.profile(absolute.to_str().unwrap()));
    assert_eq!(launch.program, absolute);
    for command in ["bin/other", "./other", "../other"] {
        let message = refusal(acp_ask_launch(&world.profile(command), "go"));
        assert!(message.contains("absolute"), "{command}: {message}");
    }
    let missing = world.root.join("bin/missing");
    let message = refusal(acp_ask_launch(
        &world.profile(missing.to_str().unwrap()),
        "go",
    ));
    assert!(message.contains("not an executable"), "{message}");
}

// ---- the arguments that are refused ------------------------------------------------------------------------------

#[test]
fn mdns_hostname_that_is_not_loopback_and_cors_are_each_refused_naming_the_flag() {
    let world = World::new(&["other"]);
    for (args, flag) in [
        (vec!["acp", "--mdns"], "--mdns"),
        (vec!["acp", "--hostname", "0.0.0.0"], "--hostname"),
        (vec!["acp", "--hostname=0.0.0.0"], "--hostname"),
        (vec!["acp", "--cors"], "--cors"),
        (vec!["acp", "--cors", "https://example.invalid"], "--cors"),
    ] {
        let mut profile = world.profile("other");
        profile.args = args.iter().map(|word| word.to_string()).collect();
        let message = refusal(acp_ask_launch(&profile, "go"));
        assert!(message.contains(flag), "{args:?}: {message}");
        assert!(
            message.contains("`mine`"),
            "the message names the agent's entry too: {message}"
        );
    }
}

#[test]
fn a_loopback_hostname_is_not_refused() {
    let world = World::new(&["other"]);
    for host in ["127.0.0.1", "localhost", "::1"] {
        let mut profile = world.profile("other");
        profile.args = vec!["acp".into(), "--hostname".into(), host.into()];
        assert!(acp_ask_launch(&profile, "go").is_ok(), "{host}");
    }
}

// ---- session/new -------------------------------------------------------------------------------------------------

#[test]
fn session_new_carries_the_endpoint_as_an_http_server_with_the_token_in_an_authorization_header() {
    let world = World::new(&["other"]);
    let mut profile = world.profile("other");
    profile.model = Some("ollama/qwen2.5:7b".into());
    let launch = launched(&profile);
    assert_eq!(
        launch.options.mcp_servers,
        vec![McpServer::Http {
            name: SERVER_NAME.into(),
            url: ENDPOINT.into(),
            headers: vec![("Authorization".into(), format!("Bearer {TOKEN}"))],
        }]
    );
    assert_eq!(launch.options.cwd, world.root.join("read"));
    assert_eq!(
        launch.options.first_prompt,
        typed_prompt("group the ready tasks")
    );
    assert_eq!(launch.options.model.as_deref(), Some("ollama/qwen2.5:7b"));
    assert!(launch.options.require_http_mcp);
}

/// The messages the session wrote, from the journal the shim kept.
fn written_in(journal: &[u8]) -> Vec<Value> {
    read_journal(journal)
        .records
        .iter()
        .filter(|record| record.direction == Direction::In)
        .map(|record| serde_json::from_slice(&record.bytes).unwrap())
        .collect()
}

#[test]
fn the_session_writes_session_new_with_the_server_and_the_working_folder_when_the_agent_takes_http()
{
    let world = World::new(&["other"]);
    let launch = launched(&world.profile("other"));
    let played = play(&recording("prompt-turn"), launch.options, &[], |_, _| {
        Default::default()
    });
    let new = written_in(&played.journal)
        .into_iter()
        .find(|message| message["method"] == "session/new")
        .expect("session/new was written");
    assert_eq!(
        new["params"],
        json!({
            "cwd": world.root.join("read").display().to_string(),
            "mcpServers": [{
                "type": "http", "name": "collide", "url": ENDPOINT,
                "headers": [{ "name": "Authorization", "value": format!("Bearer {TOKEN}") }]
            }]
        })
    );
    let prompt = written_in(&played.journal)
        .into_iter()
        .find(|message| message["method"] == "session/prompt")
        .expect("the first prompt was written");
    assert_eq!(
        prompt["params"]["prompt"][0]["text"],
        typed_prompt("group the ready tasks")
    );
}

/// What the first prompt is for a request: the fixed ask prompt, a blank line, "The request:" and the request as typed.
fn typed_prompt(request: &str) -> String {
    format!("{ACP_ASK_PROMPT}\n\nThe request:\n{request}")
}

#[test]
fn the_first_prompt_is_the_fixed_ask_prompt_then_the_request_as_typed_in_one_text_block() {
    let request = "group the ready tasks\n  by area, \"quoted\"";
    assert!(!ACP_ASK_PROMPT.is_empty());
    assert_eq!(ask_first_prompt(request), typed_prompt(request));
    let text = ask_first_prompt(request);
    assert!(text.starts_with(ACP_ASK_PROMPT));
    assert!(text.ends_with(&format!("The request:\n{request}")));
}

#[test]
fn the_acp_ask_prompt_is_claudes_but_for_the_sentence_that_names_claudes_tools() {
    let claude: Vec<&str> = collide_host::adapters::claude::ask::ASK_PROMPT
        .split('\n')
        .collect();
    let acp: Vec<&str> = ACP_ASK_PROMPT.split('\n').collect();
    assert_eq!(claude.len(), acp.len(), "the same number of sentences");
    for (index, (theirs, ours)) in claude.iter().zip(&acp).enumerate() {
        if index == 1 {
            assert!(theirs.contains("Read, Grep and Glob"));
            assert!(!ours.contains("Read, Grep and Glob"));
            assert!(ours.contains("your read and search tools"), "{ours}");
        } else {
            assert_eq!(theirs, ours, "sentence {index} is word for word");
        }
    }
}

// ---- initialize as the probe -------------------------------------------------------------------------------------

fn probe_options() -> AcpOptions {
    AcpOptions::new("/work/repo", "go").requiring_http_mcp()
}

fn raw_types(events: &[AgentEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::Other { raw_type, .. } => Some(raw_type.clone()),
            _ => None,
        })
        .collect()
}

fn session_new_was_written(journal: &[u8]) -> bool {
    written_in(journal)
        .iter()
        .any(|message| message["method"] == "session/new")
}

#[test]
fn an_agent_that_says_it_takes_no_http_server_gets_no_session_new_and_the_session_says_why() {
    let played = play(
        &recording("ask-acp-no-http"),
        probe_options(),
        &[],
        |_, _| Default::default(),
    );
    assert!(!session_new_was_written(&played.journal));
    assert_eq!(raw_types(&played.agent_events()), ["mcp_http_no"]);
    assert_eq!(
        played.session.clone().finish(&played.exit).outcome,
        PhaseOutcome::Failed {
            cause: PhaseFailure::Api { status: None }
        }
    );
}

#[test]
fn an_agent_that_does_not_say_gets_no_session_new_either_and_the_session_says_unknown() {
    let played = play(
        &recording("handshake-bare"),
        probe_options(),
        &[],
        |_, _| Default::default(),
    );
    assert!(!session_new_was_written(&played.journal));
    assert_eq!(raw_types(&played.agent_events()), ["mcp_http_unknown"]);
}

#[test]
fn an_agent_that_says_it_takes_http_is_taken_through_the_handshake_to_its_turn() {
    let played = play(&recording("prompt-turn"), probe_options(), &[], |_, _| {
        Default::default()
    });
    assert!(session_new_was_written(&played.journal));
    assert!(raw_types(&played.agent_events()).is_empty());
    assert_eq!(
        played.session.clone().finish(&played.exit).outcome,
        PhaseOutcome::Ended
    );
}

#[test]
fn options_that_do_not_ask_for_the_probe_are_not_refused_an_agent_with_no_word_on_http() {
    let played = play(
        &recording("empty-turn"),
        AcpOptions::new("/work/repo", "go"),
        &[],
        |_, _| Default::default(),
    );
    assert!(session_new_was_written(&played.journal));
}
