//! Writing the agent entries through `config.set`, and listing them through `config.get` (ts-0210-mz; 0.7, Agent
//! entries; Stage 6b, The Agents page): a field of an entry, a whole entry added, an entry removed, and `ask.agent`.
//! The daemon runs in the test's process over a fixture checkout with a `MemorySecretStore`; no test touches the real
//! keychain, home or launchd. `~/.config/collide` is a folder of the test's own root.

mod common;

use collide_core::owner::{
    ConfigGetParams, ConfigGetResult, ConfigSetParams, ConfigWriteLayer, SettingLayer, code,
};
use collide_host::owner_client::ClientError;
use collide_host::secret_store::MemorySecretStore;
use common::config_fixture::Fixture;
use serde_json::{Value, json};
use std::fs;
use std::sync::Arc;
use std::time::Duration;

fn fixture() -> Fixture {
    let secrets = Arc::new(MemorySecretStore::new());
    Fixture::with_options(move |options| options.secret_store = secrets)
}

fn set(fixture: &Fixture, key: &str, value: Value) -> Result<Value, (i64, String)> {
    let params = ConfigSetParams {
        board: None,
        key: key.to_string(),
        value,
        layer: ConfigWriteLayer::User,
        secret: false,
    };
    match fixture
        .client()
        .call::<_, Value>("config.set", &params, Some(Duration::from_secs(20)))
    {
        Ok(result) => Ok(result),
        Err(ClientError::Rpc(error)) => Err((error.code, error.message)),
        Err(other) => panic!("config.set: {other}"),
    }
}

fn get(fixture: &Fixture, key: &str) -> Result<ConfigGetResult, (i64, String)> {
    let params = ConfigGetParams {
        board: None,
        key: Some(key.to_string()),
        profile: None,
        with_problems: false,
    };
    match fixture
        .client()
        .call("config.get", &params, Some(Duration::from_secs(20)))
    {
        Ok(result) => Ok(result),
        Err(ClientError::Rpc(error)) => Err((error.code, error.message)),
        Err(other) => panic!("config.get: {other}"),
    }
}

fn value_of(fixture: &Fixture, key: &str) -> (Option<Value>, SettingLayer) {
    let entry = get(fixture, key).unwrap().entries.remove(0);
    (entry.value, entry.layer)
}

fn user_file(fixture: &Fixture) -> String {
    fs::read_to_string(fixture.home().join(".config/collide/config.yaml")).unwrap_or_default()
}

fn acp() -> Value {
    json!({ "kind": "acp", "command": "fake-agent", "args": ["acp"] })
}

// ---- listing ----

#[test]
fn config_get_of_agents_lists_every_entry_with_every_field_and_its_layer() {
    let fixture = fixture();
    fixture.write_user(
        "config.yaml",
        "agents:\n  mine:\n    kind: acp\n    command: fake-agent\n",
    );
    let result = get(&fixture, "agents").unwrap();
    let keys: Vec<&str> = result.entries.iter().map(|e| e.key.as_str()).collect();
    assert!(keys.contains(&"agents.claude-haiku.kind"), "{keys:?}");
    assert!(keys.contains(&"agents.mine.command"), "{keys:?}");
    let command = result
        .entries
        .iter()
        .find(|e| e.key == "agents.mine.command")
        .unwrap();
    assert_eq!(
        (command.value.clone(), command.layer),
        (Some(json!("fake-agent")), SettingLayer::User)
    );
}

// ---- a field ----

#[test]
fn a_field_of_the_built_in_entry_is_written_to_the_users_file_and_read_back_as_the_users() {
    let fixture = fixture();
    set(&fixture, "agents.claude-haiku.model", json!("sonnet")).unwrap();
    assert_eq!(
        value_of(&fixture, "agents.claude-haiku.model"),
        (Some(json!("sonnet")), SettingLayer::User)
    );
    assert_eq!(
        value_of(&fixture, "agents.claude-haiku.kind"),
        (Some(json!("claude-code")), SettingLayer::Default),
        "the fields not written keep their layer"
    );
}

#[test]
fn a_timeout_and_a_budget_of_a_claude_entry_are_written_as_numbers() {
    let fixture = fixture();
    set(&fixture, "agents.claude-haiku.timeout_s", json!(90)).unwrap();
    set(&fixture, "agents.claude-haiku.budget_usd", json!(0.5)).unwrap();
    assert_eq!(
        value_of(&fixture, "agents.claude-haiku.timeout_s").0,
        Some(json!(90))
    );
    assert_eq!(
        value_of(&fixture, "agents.claude-haiku.budget_usd").0,
        Some(json!(0.5))
    );
}

#[test]
fn a_field_set_to_null_is_cleared_and_falls_back_to_the_layer_below() {
    let fixture = fixture();
    set(&fixture, "agents.claude-haiku.model", json!("sonnet")).unwrap();
    set(&fixture, "agents.claude-haiku.model", Value::Null).unwrap();
    assert_eq!(
        value_of(&fixture, "agents.claude-haiku.model"),
        (Some(json!("haiku")), SettingLayer::Default)
    );
}

#[test]
fn a_budget_on_an_acp_entry_is_refused_in_the_settings_words_and_nothing_is_written() {
    let fixture = fixture();
    set(&fixture, "agents.mine", acp()).unwrap();
    let before = user_file(&fixture);
    let (code, message) = set(&fixture, "agents.mine.budget_usd", json!(1)).unwrap_err();
    assert_eq!(code, code::INVALID_PARAMS);
    assert!(message.contains("cannot enforce a budget"), "{message}");
    assert_eq!(user_file(&fixture), before);
}

#[test]
fn a_timeout_out_of_range_is_refused() {
    let fixture = fixture();
    let (code, message) = set(&fixture, "agents.claude-haiku.timeout_s", json!(0)).unwrap_err();
    assert_eq!(code, code::INVALID_PARAMS);
    assert!(message.contains("timeout_s"), "{message}");
}

#[test]
fn a_literal_secret_in_env_is_refused_and_never_written() {
    let fixture = fixture();
    let (code, message) = set(
        &fixture,
        "agents.claude-haiku.env",
        json!({ "API_TOKEN": "canary-literal-8c1d" }),
    )
    .unwrap_err();
    assert_eq!(code, code::INVALID_PARAMS);
    assert!(message.contains("secrets"), "{message}");
    assert!(!user_file(&fixture).contains("canary-literal-8c1d"));
}

#[test]
fn a_value_of_the_wrong_type_is_refused_naming_the_key() {
    let fixture = fixture();
    let (code, message) =
        set(&fixture, "agents.claude-haiku.timeout_s", json!("soon")).unwrap_err();
    assert_eq!(code, code::INVALID_PARAMS);
    assert!(
        message.contains("agents.claude-haiku.timeout_s"),
        "{message}"
    );
}

#[test]
fn kind_secrets_and_an_unknown_field_are_not_written_here() {
    let fixture = fixture();
    for key in [
        "agents.claude-haiku.kind",
        "agents.claude-haiku.secrets",
        "agents.claude-haiku.nope",
    ] {
        let (code, _) = set(&fixture, key, json!("x")).unwrap_err();
        assert_eq!(code, code::INVALID_PARAMS, "{key}");
    }
    assert_eq!(user_file(&fixture), "");
}

// ---- adding and removing an entry ----

#[test]
fn an_entry_is_added_whole_so_an_acp_entry_with_its_command_is_valid() {
    let fixture = fixture();
    set(&fixture, "agents.mine", acp()).unwrap();
    assert_eq!(
        value_of(&fixture, "agents.mine.kind"),
        (Some(json!("acp")), SettingLayer::User)
    );
    assert_eq!(
        value_of(&fixture, "agents.mine.args").0,
        Some(json!(["acp"]))
    );
}

#[test]
fn an_external_entry_is_added_with_only_its_kind() {
    let fixture = fixture();
    set(&fixture, "agents.client", json!({ "kind": "external" })).unwrap();
    assert_eq!(
        value_of(&fixture, "agents.client.kind").0,
        Some(json!("external"))
    );
}

#[test]
fn an_acp_entry_with_no_command_is_refused_and_nothing_is_written() {
    let fixture = fixture();
    let (code, message) = set(&fixture, "agents.mine", json!({ "kind": "acp" })).unwrap_err();
    assert_eq!(code, code::INVALID_PARAMS);
    assert!(message.contains("command"), "{message}");
    assert_eq!(user_file(&fixture), "");
}

#[test]
fn an_id_already_in_use_and_the_built_in_id_cannot_be_added_again() {
    let fixture = fixture();
    set(&fixture, "agents.mine", acp()).unwrap();
    for id in ["mine", "claude-haiku"] {
        let (code, message) = set(&fixture, &format!("agents.{id}"), acp()).unwrap_err();
        assert_eq!(code, code::INVALID_PARAMS, "{id}");
        assert!(message.contains("already"), "{message}");
    }
}

#[test]
fn an_id_that_cannot_be_a_name_is_refused() {
    let fixture = fixture();
    for key in ["agents.", "agents.a b", "agents.a/b"] {
        let (code, _) = set(&fixture, key, acp()).unwrap_err();
        assert_eq!(code, code::INVALID_PARAMS, "{key}");
    }
}

#[test]
fn an_entry_is_removed_with_null_and_is_gone_from_the_listing() {
    let fixture = fixture();
    set(&fixture, "agents.mine", acp()).unwrap();
    set(&fixture, "agents.mine", Value::Null).unwrap();
    let listing = get(&fixture, "agents").unwrap();
    assert!(
        listing
            .entries
            .iter()
            .all(|e| !e.key.starts_with("agents.mine."))
    );
}

#[test]
fn the_built_in_entry_cannot_be_removed() {
    let fixture = fixture();
    let (code, message) = set(&fixture, "agents.claude-haiku", Value::Null).unwrap_err();
    assert_eq!(code, code::INVALID_PARAMS);
    assert!(message.contains("built in"), "{message}");
}

#[test]
fn an_entry_that_is_not_there_cannot_be_removed() {
    let fixture = fixture();
    let (code, _) = set(&fixture, "agents.ghost", Value::Null).unwrap_err();
    assert_eq!(code, code::INVALID_PARAMS);
}

#[test]
fn the_entry_the_ask_agent_names_cannot_be_removed() {
    let fixture = fixture();
    set(&fixture, "agents.mine", json!({ "kind": "claude-code" })).unwrap();
    set(&fixture, "ask.agent", json!("mine")).unwrap();
    let (_, message) = set(&fixture, "agents.mine", Value::Null).unwrap_err();
    assert!(
        message.contains("ask.agent") || message.contains("mine"),
        "{message}"
    );
    assert_eq!(
        value_of(&fixture, "agents.mine.kind").0,
        Some(json!("claude-code"))
    );
}

#[test]
fn a_repo_layer_write_of_an_entry_is_still_refused() {
    let fixture = fixture();
    let params = ConfigSetParams {
        board: None,
        key: "agents.mine".to_string(),
        value: acp(),
        layer: ConfigWriteLayer::Repo,
        secret: false,
    };
    let error = fixture
        .client()
        .call::<_, Value>("config.set", &params, Some(Duration::from_secs(20)))
        .unwrap_err();
    assert!(error.to_string().contains("repo"), "{error}");
}

// ---- ask.agent ----

#[test]
fn an_external_entry_cannot_be_the_ask_agent_and_the_words_say_to_pick_a_claude_code_agent() {
    let fixture = fixture();
    set(&fixture, "agents.client", json!({ "kind": "external" })).unwrap();
    let (code, message) = set(&fixture, "ask.agent", json!("client")).unwrap_err();
    assert_eq!(code, code::INVALID_PARAMS);
    assert!(message.contains("is an external agent"), "{message}");
    assert!(message.contains("Pick a Claude Code agent"), "{message}");
    assert_eq!(
        value_of(&fixture, "ask.agent").0,
        Some(json!("claude-haiku"))
    );
}

#[test]
fn an_acp_entry_can_be_the_ask_agent() {
    let fixture = fixture();
    set(&fixture, "agents.mine", acp()).unwrap();
    set(&fixture, "ask.agent", json!("mine")).unwrap();
    assert_eq!(
        value_of(&fixture, "ask.agent"),
        (Some(json!("mine")), SettingLayer::User)
    );
}
