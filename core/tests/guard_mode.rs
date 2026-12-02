//! Tests for the run's guard mode (ts-0246-ft; 0.3, 0.7 Run guardrail keys, 0.9): resolving the launch, the board and
//! the user's default, the settings key and where it may be set, and the wire types that carry it.

use collide_core::guard_mode::{
    GuardChoice, GuardMode, GuardSource, UNTRUSTED_AUTHOR_REASON, resolve_guard_mode,
};
use collide_core::owner::{
    RunGuardParams, RunGuardResult, RunRecordResult, RunStartParams, SettingLayer,
};
use collide_core::profile::{Profile, ProfileSource};
use collide_core::schema;
use collide_core::settings::{ConfigFile, check_config_file, repo_file_refusals};
use collide_core::settings_layers::{LayerInputs, ProfileUse, settings_layers};
use collide_core::settings_registry::{collide_setting, repo_file_keys};
use collide_core::yaml::load_yaml;
use serde_json::{Value, json};

use GuardMode::{AskEverything, Contained};

fn choice(mode: GuardMode, source: GuardSource) -> GuardChoice {
    GuardChoice { mode, source }
}

// Resolving.

#[test]
fn the_launch_beats_the_board_and_the_default() {
    let got = resolve_guard_mode(Some(AskEverything), Some(Contained), Some(Contained), false);
    assert_eq!(got, choice(AskEverything, GuardSource::Launch));
}

#[test]
fn a_launch_of_contained_beats_a_board_of_ask_everything() {
    let got = resolve_guard_mode(
        Some(Contained),
        Some(AskEverything),
        Some(AskEverything),
        false,
    );
    assert_eq!(got, choice(Contained, GuardSource::Launch));
}

#[test]
fn the_board_beats_the_default_when_the_launch_names_none() {
    let got = resolve_guard_mode(None, Some(AskEverything), Some(Contained), false);
    assert_eq!(got, choice(AskEverything, GuardSource::Board));
}

#[test]
fn the_users_default_is_used_when_the_launch_and_the_board_name_none() {
    let got = resolve_guard_mode(None, None, Some(AskEverything), false);
    assert_eq!(got, choice(AskEverything, GuardSource::Default));
}

#[test]
fn with_nothing_set_the_mode_is_contained_and_the_source_is_the_default() {
    let got = resolve_guard_mode(None, None, None, false);
    assert_eq!(got, choice(Contained, GuardSource::Default));
}

#[test]
fn an_untrusted_author_forces_ask_everything_over_a_launch_of_contained() {
    let got = resolve_guard_mode(Some(Contained), Some(Contained), Some(Contained), true);
    assert_eq!(got, choice(AskEverything, GuardSource::UntrustedAuthor));
}

#[test]
fn an_untrusted_author_forces_ask_everything_with_nothing_set() {
    let got = resolve_guard_mode(None, None, None, true);
    assert_eq!(got, choice(AskEverything, GuardSource::UntrustedAuthor));
}

#[test]
fn only_an_untrusted_author_has_a_reason() {
    let untrusted = resolve_guard_mode(None, None, None, true);
    assert_eq!(untrusted.reason(), Some(UNTRUSTED_AUTHOR_REASON));
    for source in [
        GuardSource::Launch,
        GuardSource::Board,
        GuardSource::Default,
    ] {
        assert_eq!(choice(Contained, source).reason(), None);
    }
}

#[test]
fn the_mode_is_read_from_its_words_and_from_nothing_else() {
    assert_eq!(GuardMode::parse("contained"), Some(Contained));
    assert_eq!(GuardMode::parse("ask_everything"), Some(AskEverything));
    for text in ["ask everything", "Contained", "", "auto"] {
        assert_eq!(GuardMode::parse(text), None, "{text:?}");
    }
}

#[test]
fn the_wire_words_are_the_snake_case_of_the_names() {
    assert_eq!(serde_json::to_value(Contained).unwrap(), json!("contained"));
    assert_eq!(
        serde_json::to_value(AskEverything).unwrap(),
        json!("ask_everything")
    );
    assert_eq!(
        serde_json::to_value(GuardSource::UntrustedAuthor).unwrap(),
        json!("untrusted_author")
    );
}

// Settings.

fn file(text: &str) -> ConfigFile {
    load_yaml(text.as_bytes(), "config.yaml").unwrap_or_else(|error| panic!("{error}\n{text}"))
}

fn problems_of(user: &str, board: &str, repo: &str) -> Vec<(String, SettingLayer, String)> {
    let (user, board, repo) = (file(user), file(board), file(repo));
    settings_layers(&LayerInputs {
        packs: &[],
        user: &user,
        user_board: &board,
        repo: &repo,
        profile: None,
    })
    .problems
    .into_iter()
    .map(|problem| (problem.key, problem.layer, problem.message))
    .collect()
}

#[test]
fn the_users_file_and_the_board_layer_accept_both_values() {
    for word in ["contained", "ask_everything"] {
        let text = format!("run: {{ guard_mode: {word} }}\n");
        assert_eq!(check_config_file(&file(&text)), Ok(()));
        assert_eq!(problems_of(&text, "", ""), []);
        assert_eq!(problems_of("", &text, ""), []);
    }
}

#[test]
fn any_other_value_is_a_problem_naming_the_key_and_the_allowed_values() {
    for (user, board) in [
        ("run: { guard_mode: auto }\n", ""),
        ("", "run: { guard_mode: \"ask everything\" }\n"),
    ] {
        let problems = problems_of(user, board, "");
        assert_eq!(problems.len(), 1, "{problems:?}");
        let (key, layer, message) = &problems[0];
        assert_eq!(key, "run.guard_mode");
        assert_eq!(*layer, SettingLayer::User);
        for part in ["run.guard_mode", "\"contained\"", "\"ask_everything\""] {
            assert!(message.contains(part), "`{part}` missing from: {message}");
        }
    }
}

#[test]
fn a_value_that_is_not_text_fails_to_load() {
    let error = load_yaml::<ConfigFile>(b"run: { guard_mode: 3 }\n", "config.yaml")
        .expect_err("a number is not a guard mode");
    assert!(error.to_string().contains("guard_mode"), "{error}");
}

#[test]
fn the_default_of_the_key_is_contained() {
    let settings = settings_layers(&LayerInputs {
        packs: &[],
        user: &ConfigFile::default(),
        user_board: &ConfigFile::default(),
        repo: &ConfigFile::default(),
        profile: None,
    });
    let entry = settings
        .entries
        .iter()
        .find(|entry| entry.key == "run.guard_mode")
        .expect("the key is listed");
    assert_eq!(entry.value, Some(json!("contained")));
    assert_eq!(entry.layer, SettingLayer::Default);
}

#[test]
fn the_board_layer_wins_over_the_users_default_in_the_listing() {
    let (user, board) = (
        file("run: { guard_mode: contained }\n"),
        file("run: { guard_mode: ask_everything }\n"),
    );
    let settings = settings_layers(&LayerInputs {
        packs: &[],
        user: &user,
        user_board: &board,
        repo: &ConfigFile::default(),
        profile: None,
    });
    let entry = settings
        .entries
        .iter()
        .find(|entry| entry.key == "run.guard_mode")
        .unwrap();
    assert_eq!(entry.value, Some(json!("ask_everything")));
    assert_eq!(entry.layer, SettingLayer::User);
}

#[test]
fn the_repos_file_with_the_key_is_refused_naming_it_and_saying_why() {
    let repo = file("run: { guard_mode: contained }\n");
    let refusals = repo_file_refusals(&repo);
    let keys: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.key.as_str())
        .collect();
    assert_eq!(keys, ["run.guard_mode"]);
    let message = refusals[0].to_string();
    assert!(message.contains("`run.guard_mode`"), "{message}");
    assert!(
        message.contains("decide for every developer how much their runs ask"),
        "{message}"
    );
}

#[test]
fn the_load_reports_the_repos_key_as_a_problem_of_the_repo_layer_and_does_not_apply_it() {
    let problems = problems_of("", "", "run: { guard_mode: ask_everything }\n");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].0, "run.guard_mode");
    assert_eq!(problems[0].1, SettingLayer::Repo);
    let repo = file("run: { guard_mode: ask_everything }\n");
    let settings = settings_layers(&LayerInputs {
        packs: &[],
        user: &ConfigFile::default(),
        user_board: &ConfigFile::default(),
        repo: &repo,
        profile: None,
    });
    let entry = settings
        .entries
        .iter()
        .find(|entry| entry.key == "run.guard_mode")
        .unwrap();
    assert_eq!(entry.layer, SettingLayer::Default, "{entry:?}");
}

#[test]
fn the_refusal_list_names_the_key_and_the_registry_keeps_it_out_of_a_repo_file() {
    let setting = collide_setting("run.guard_mode").expect("the key is in the registry");
    assert!(setting.per_user);
    assert!(!repo_file_keys().contains(&"run.guard_mode"));
}

#[test]
fn a_profile_of_the_repo_that_sets_the_key_is_refused_naming_it() {
    let profile: Profile = load_yaml(
        "config:\n  run:\n    guard_mode: contained\n".as_bytes(),
        "profile.yaml",
    )
    .unwrap();
    let source = ProfileSource::Repo;
    let settings = settings_layers(&LayerInputs {
        packs: &[],
        user: &ConfigFile::default(),
        user_board: &ConfigFile::default(),
        repo: &ConfigFile::default(),
        profile: Some(ProfileUse {
            name: "team",
            source: &source,
            profile: &profile,
        }),
    });
    assert_eq!(settings.problems.len(), 1, "{:?}", settings.problems);
    assert_eq!(settings.problems[0].key, "run.guard_mode");
    assert!(settings.problems[0].message.contains("per user"));
}

#[test]
fn a_profile_of_the_user_that_sets_the_key_is_refused_naming_it() {
    let profile: Profile = load_yaml(
        "config:\n  run:\n    guard_mode: contained\n".as_bytes(),
        "profile.yaml",
    )
    .unwrap();
    let source = ProfileSource::User;
    let settings = settings_layers(&LayerInputs {
        packs: &[],
        user: &ConfigFile::default(),
        user_board: &ConfigFile::default(),
        repo: &ConfigFile::default(),
        profile: Some(ProfileUse {
            name: "mine",
            source: &source,
            profile: &profile,
        }),
    });
    assert_eq!(settings.problems.len(), 1, "{:?}", settings.problems);
    assert_eq!(settings.problems[0].key, "run.guard_mode");
}

// Owner types.

#[test]
fn a_run_start_round_trips_its_launch_value_and_leaves_it_out_when_none() {
    let asked: RunStartParams = serde_json::from_value(
        json!({ "board": "bd-1", "tasks": ["scratch:1"], "guard_mode": "ask_everything" }),
    )
    .unwrap();
    assert_eq!(asked.guard_mode, Some(AskEverything));
    let back = serde_json::to_value(&asked).unwrap();
    assert_eq!(back["guard_mode"], json!("ask_everything"));

    let old: RunStartParams =
        serde_json::from_value(json!({ "board": "bd-1", "tasks": ["scratch:1"] })).unwrap();
    assert_eq!(old.guard_mode, None);
    assert!(
        !serde_json::to_value(&old)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("guard_mode")
    );
    let got = resolve_guard_mode(old.guard_mode, None, None, false);
    assert_eq!(got, choice(Contained, GuardSource::Default));
}

#[test]
fn a_run_record_round_trips_the_mode_and_its_source() {
    let payload = json!({
        "run": "R-1", "state": { "state": "running" },
        "guard_mode": "ask_everything", "guard_source": "untrusted_author"
    });
    let record: RunRecordResult = serde_json::from_value(payload.clone()).unwrap();
    assert_eq!(record.guard_mode, Some(AskEverything));
    assert_eq!(record.guard_source, Some(GuardSource::UntrustedAuthor));
    let back = serde_json::to_value(&record).unwrap();
    assert_eq!(back["guard_mode"], payload["guard_mode"]);
    assert_eq!(back["guard_source"], payload["guard_source"]);
}

#[test]
fn an_old_run_record_has_no_mode_and_no_source() {
    let record: RunRecordResult =
        serde_json::from_value(json!({ "run": "R-1", "state": { "state": "running" } })).unwrap();
    assert_eq!((record.guard_mode, record.guard_source), (None, None));
    let back = serde_json::to_value(&record).unwrap();
    let keys = back.as_object().unwrap();
    assert!(!keys.contains_key("guard_mode") && !keys.contains_key("guard_source"));
}

#[test]
fn the_launch_facts_round_trip_with_and_without_a_reason() {
    let params: RunGuardParams =
        serde_json::from_value(json!({ "board": "board-1", "guard_mode": "contained" })).unwrap();
    assert_eq!(params.guard_mode, Some(Contained));
    let plain: RunGuardParams = serde_json::from_value(json!({ "board": "board-1" })).unwrap();
    assert_eq!(plain.guard_mode, None);

    let said: RunGuardResult = serde_json::from_value(json!({
        "guard_mode": "ask_everything", "source": "untrusted_author", "reason": "why"
    }))
    .unwrap();
    assert_eq!(said.reason.as_deref(), Some("why"));
    let bare: RunGuardResult =
        serde_json::from_value(json!({ "guard_mode": "contained", "source": "default" })).unwrap();
    assert_eq!(bare.reason, None);
    assert!(
        !serde_json::to_value(&bare)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("reason")
    );
}

#[test]
fn the_generated_schemas_hold_the_guard_mode_with_its_two_words() {
    let rendered = schema::registry().render();
    let mode: Value = serde_json::from_str(&rendered["GuardMode.output.json"]).unwrap();
    assert_eq!(mode["enum"], json!(["contained", "ask_everything"]));
    let source: Value = serde_json::from_str(&rendered["GuardSource.output.json"]).unwrap();
    assert_eq!(
        source["enum"],
        json!(["launch", "board", "default", "untrusted_author"])
    );
    for name in ["RunGuardParams.input.json", "RunGuardResult.output.json"] {
        assert!(rendered.contains_key(name), "{name}");
    }
}
