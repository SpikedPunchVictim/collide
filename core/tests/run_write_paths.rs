//! Tests for the board's extra write paths (ts-0249-zx; 0.7 Run guardrail keys, Stage 3e, "The board's extra write
//! paths"): the entry syntax, and the key in the settings registry and its layers.

use collide_core::run_write_paths::{
    RUN_WRITE_PATHS_KEY, WritePathProblem, check_write_path, split_write_path,
};
use collide_core::settings::{ConfigFile, check_config_file, repo_file_refusals};
use collide_core::settings_registry::{ValueType, collide_setting, repo_file_keys};
use collide_core::yaml::load_yaml;
use serde_json::json;

#[test]
fn an_absolute_path_that_ends_in_two_stars_is_accepted() {
    for entry in [
        "/tmp/cdt-**",
        "/tmp/lk-**",
        "/var/folders/x/**",
        "/opt/cache/**",
    ] {
        assert_eq!(check_write_path(entry), Ok(()), "{entry}");
    }
}

#[test]
fn an_entry_that_is_not_absolute_is_refused() {
    for entry in ["cdt-**", "tmp/cdt-**", "~/cache/**", "./cdt-**"] {
        assert_eq!(
            check_write_path(entry),
            Err(WritePathProblem::NotAbsolute),
            "{entry}"
        );
    }
}

#[test]
fn an_entry_that_does_not_end_in_two_stars_is_refused() {
    for entry in [
        "/tmp/cdt-",
        "/tmp/cdt-*",
        "/tmp/cdt",
        "/tmp/cdt-*/",
        "/tmp/cdt-**/x",
    ] {
        assert_eq!(
            check_write_path(entry),
            Err(WritePathProblem::NoTrailingStars),
            "{entry}"
        );
    }
}

#[test]
fn a_star_before_the_last_two_is_refused_because_it_was_measured_not_to_work() {
    for entry in ["/tmp/cdt-*/**", "/tmp/*/**", "/tmp/a*b**", "/tmp/cdt-***"] {
        assert_eq!(
            check_write_path(entry),
            Err(WritePathProblem::EarlyStar),
            "{entry}"
        );
    }
}

#[test]
fn an_empty_entry_a_dot_dot_and_a_whole_disk_are_refused() {
    assert_eq!(check_write_path(""), Err(WritePathProblem::Empty));
    assert_eq!(
        check_write_path("/tmp/../etc/**"),
        Err(WritePathProblem::DotDot)
    );
    assert_eq!(check_write_path("/**"), Err(WritePathProblem::TooBroad));
}

#[test]
fn every_refusal_says_why_in_words() {
    for problem in [
        WritePathProblem::Empty,
        WritePathProblem::NotAbsolute,
        WritePathProblem::NoTrailingStars,
        WritePathProblem::EarlyStar,
        WritePathProblem::DotDot,
        WritePathProblem::TooBroad,
    ] {
        assert!(!problem.to_string().is_empty(), "{problem:?}");
    }
}

#[test]
fn an_entry_splits_into_the_folder_to_resolve_and_the_rest_to_keep() {
    assert_eq!(
        split_write_path("/tmp/cdt-**"),
        Some(("/tmp/".to_string(), "cdt-**".to_string()))
    );
    assert_eq!(
        split_write_path("/opt/cache/**"),
        Some(("/opt/cache/".to_string(), "**".to_string()))
    );
    assert_eq!(split_write_path("tmp/**"), None);
}

const KEY_FILE: &str = "run: { write_paths: [/tmp/cdt-**, /tmp/lk-**] }\n";

fn file(text: &str) -> ConfigFile {
    load_yaml(text.as_bytes(), "a settings file").expect("the file parses")
}

#[test]
fn the_key_is_a_per_user_list_of_text_with_no_default() {
    assert_eq!(RUN_WRITE_PATHS_KEY, "run.write_paths");
    let setting = collide_setting(RUN_WRITE_PATHS_KEY).expect("the key is in the registry");
    assert_eq!(setting.value_type, ValueType::StringList);
    assert!(setting.per_user);
    assert!(setting.default.is_none());
    assert!(!repo_file_keys().contains(&RUN_WRITE_PATHS_KEY));
}

#[test]
fn the_key_is_read_from_a_file_and_listed_as_set() {
    let user = file(KEY_FILE);
    assert_eq!(user.collide_keys_set(), [RUN_WRITE_PATHS_KEY]);
    assert_eq!(
        user.collide_value(RUN_WRITE_PATHS_KEY),
        Some(json!(["/tmp/cdt-**", "/tmp/lk-**"]))
    );
    assert!(check_config_file(&user).is_ok());
}

#[test]
fn the_repos_file_may_not_set_it_and_the_refusal_names_the_key_and_says_why() {
    let refusals = repo_file_refusals(&file(KEY_FILE));
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].key, RUN_WRITE_PATHS_KEY);
    let text = refusals[0].to_string();
    assert!(text.contains("`run.write_paths`"), "{text}");
    assert!(text.contains("write"), "{text}");
}

#[test]
fn a_list_written_with_a_value_reads_back_as_the_same_file() {
    let written = ConfigFile::default()
        .with_value(&["run", "write_paths"], json!(["/tmp/cdt-**"]))
        .expect("a list of paths is a value of the key");
    assert_eq!(
        written.run.write_paths,
        Some(vec!["/tmp/cdt-**".to_string()])
    );
}

#[test]
fn a_bad_entry_is_a_problem_that_names_the_key_and_the_entry() {
    let errors = check_config_file(&file("run: { write_paths: ['/tmp/fine-**', 'cdt-*'] }\n"))
        .expect_err("a relative path is not an entry");
    let text = errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("run.write_paths"), "{text}");
    assert!(text.contains("cdt-*"), "{text}");
    assert!(!text.contains("fine-"), "{text}");
}
