//! The per-board keep list of the scrub (ts-0247-vb; 0.2, 0.7 Run guardrail keys): `run.env_keep` is a list of
//! variable names a run's agent keeps although the scrub would remove them. The registry's string-list type, the key in
//! the user's two files, and the repo file's refusal that names it.

use collide_core::owner::SettingLayer;
use collide_core::settings::{ConfigFile, check_config_file, repo_file_refusals};
use collide_core::settings_layers::{LayerInputs, settings_layers};
use collide_core::settings_registry::{ValueType, collide_setting, repo_file_keys};
use collide_core::yaml::load_yaml;
use serde_json::{Value, json};

const KEY: &str = "run.env_keep";

fn file(text: &str) -> ConfigFile {
    load_yaml(text.as_bytes(), "config.yaml").expect("the file loads")
}

fn entry(
    user: &ConfigFile,
    board: &ConfigFile,
    repo: &ConfigFile,
) -> (Option<Value>, SettingLayer) {
    let settings = settings_layers(&LayerInputs {
        packs: &[],
        user,
        user_board: board,
        repo,
        profile: None,
    });
    let found = settings
        .entries
        .iter()
        .find(|entry| entry.key == KEY)
        .unwrap();
    (found.value.clone(), found.layer)
}

#[test]
fn the_key_is_a_per_user_list_of_text_with_no_default() {
    let setting = collide_setting(KEY).expect("the key is in the registry");
    assert_eq!(setting.value_type, ValueType::StringList);
    assert_eq!(setting.value_type.as_str(), "array");
    assert!(setting.per_user);
    assert!(setting.default.is_none());
    assert!(!repo_file_keys().contains(&KEY));
}

#[test]
fn a_list_in_the_users_file_round_trips_through_the_file_and_the_registry() {
    let user = file("run: { env_keep: [AWS_PROFILE, GH_HOST] }\n");
    assert_eq!(
        user.run.env_keep,
        Some(vec!["AWS_PROFILE".into(), "GH_HOST".into()])
    );
    assert_eq!(
        user.collide_value(KEY),
        Some(json!(["AWS_PROFILE", "GH_HOST"]))
    );
    assert_eq!(user.collide_keys_set(), [KEY]);
    let (value, layer) = entry(&user, &ConfigFile::default(), &ConfigFile::default());
    assert_eq!(value, Some(json!(["AWS_PROFILE", "GH_HOST"])));
    assert_eq!(layer, SettingLayer::User);
}

#[test]
fn a_list_written_with_a_value_reads_back_as_the_same_file() {
    let written = ConfigFile::default()
        .with_value(&["run", "env_keep"], json!(["AWS_PROFILE"]))
        .expect("a list of names is a value of the key");
    assert_eq!(written.run.env_keep, Some(vec!["AWS_PROFILE".to_string()]));
    let again = file(&serde_yaml_text(&written));
    assert_eq!(again, written);
}

fn serde_yaml_text(file: &ConfigFile) -> String {
    collide_core::yaml_out::to_yaml(file, "").expect("a file is YAML")
}

#[test]
fn the_boards_list_replaces_the_users_in_the_listing() {
    let user = file("run: { env_keep: [A_ONE] }\n");
    let board = file("run: { env_keep: [B_ONE] }\n");
    let (value, _) = entry(&user, &board, &ConfigFile::default());
    assert_eq!(value, Some(json!(["B_ONE"])));
}

#[test]
fn nothing_set_lists_the_key_with_no_value_from_the_default_layer() {
    let none = ConfigFile::default();
    assert_eq!(entry(&none, &none, &none), (None, SettingLayer::Default));
}

#[test]
fn an_empty_name_on_the_list_is_a_problem_naming_the_key() {
    let user = file("run: { env_keep: [\"\"] }\n");
    let settings = settings_layers(&LayerInputs {
        packs: &[],
        user: &user,
        user_board: &ConfigFile::default(),
        repo: &ConfigFile::default(),
        profile: None,
    });
    assert_eq!(settings.problems.len(), 1, "{:?}", settings.problems);
    assert_eq!(settings.problems[0].key, KEY);
}

#[test]
fn a_name_that_is_not_text_fails_to_load() {
    let error = load_yaml::<ConfigFile>(b"run: { env_keep: [1] }\n", "config.yaml")
        .expect_err("a number is not a name");
    assert!(error.to_string().contains("env_keep"), "{error}");
}

#[test]
fn a_text_where_a_list_belongs_fails_to_load() {
    let error = load_yaml::<ConfigFile>(b"run: { env_keep: AWS_PROFILE }\n", "config.yaml")
        .expect_err("a text is not a list");
    assert!(error.to_string().contains("env_keep"), "{error}");
}

#[test]
fn a_file_with_a_name_on_the_list_passes_its_own_check() {
    assert!(check_config_file(&file("run: { env_keep: [AWS_PROFILE] }\n")).is_ok());
}

#[test]
fn the_repos_file_with_the_key_is_refused_naming_it_and_saying_why() {
    let repo = file("run: { env_keep: [AWS_PROFILE] }\n");
    let refusals = repo_file_refusals(&repo);
    let keys: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.key.as_str())
        .collect();
    assert_eq!(keys, [KEY]);
    let message = refusals[0].to_string();
    assert!(message.contains("`run.env_keep`"), "{message}");
    assert!(
        message.contains("hand the person's secrets to agents"),
        "{message}"
    );
}

#[test]
fn the_load_reports_the_repos_list_as_a_problem_of_the_repo_layer_and_does_not_apply_it() {
    let repo = file("run: { env_keep: [AWS_PROFILE] }\n");
    let settings = settings_layers(&LayerInputs {
        packs: &[],
        user: &ConfigFile::default(),
        user_board: &ConfigFile::default(),
        repo: &repo,
        profile: None,
    });
    let problem = settings
        .problems
        .iter()
        .find(|p| p.key == KEY)
        .expect("a problem names the key");
    assert_eq!(problem.layer, SettingLayer::Repo);
    let (value, layer) = entry(&ConfigFile::default(), &ConfigFile::default(), &repo);
    assert_eq!((value, layer), (None, SettingLayer::Default));
}

#[test]
fn the_generated_file_schema_holds_the_list_of_text() {
    let schema: Value =
        serde_json::from_str(&collide_core::schema::registry().render()["ConfigFile.input.json"])
            .unwrap();
    let name = schema["properties"]["run"]["$ref"]
        .as_str()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap();
    let property = &schema["$defs"][name]["properties"]["env_keep"];
    assert_eq!(property["items"]["type"], json!("string"));
}
