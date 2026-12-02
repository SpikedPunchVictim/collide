//! The scrub's test (ts-0247-vb; 0.2, The base environment; open question 13): which names are secret-shaped. One case
//! per suffix, prefix and exact name, in upper and lower case, and the names that must not match.

use collide_core::env_scrub::{SECRET_NAMES, SECRET_PREFIXES, SECRET_SUFFIXES, is_secret_shaped};
use collide_core::settings::is_secret_name;

#[test]
fn each_suffix_matches_in_upper_and_lower_case() {
    for suffix in SECRET_SUFFIXES {
        let name = format!("MY{suffix}");
        assert!(is_secret_shaped(&name), "{name}");
        assert!(
            is_secret_shaped(&name.to_ascii_lowercase()),
            "{name} in lower case"
        );
    }
}

#[test]
fn the_six_suffixes_are_the_ones_the_item_names() {
    assert_eq!(
        SECRET_SUFFIXES,
        ["KEY", "TOKEN", "SECRET", "PASSWORD", "_PAT", "CREDENTIALS"]
    );
}

#[test]
fn each_prefix_matches_in_upper_and_lower_case() {
    for prefix in SECRET_PREFIXES {
        let name = format!("{prefix}ANYTHING");
        assert!(is_secret_shaped(&name), "{name}");
        assert!(
            is_secret_shaped(&name.to_ascii_lowercase()),
            "{name} in lower case"
        );
    }
}

#[test]
fn the_five_prefixes_are_the_ones_the_item_names() {
    assert_eq!(
        SECRET_PREFIXES,
        ["AWS_", "GH_", "GITHUB_", "NPM_", "DOCKER_"]
    );
}

#[test]
fn each_exact_name_matches_in_upper_and_lower_case() {
    for name in SECRET_NAMES {
        assert!(is_secret_shaped(name), "{name}");
        assert!(
            is_secret_shaped(&name.to_ascii_lowercase()),
            "{name} in lower case"
        );
    }
}

#[test]
fn the_four_exact_names_are_the_ones_the_item_names() {
    assert_eq!(
        SECRET_NAMES,
        [
            "DATABASE_URL",
            "SSH_AUTH_SOCK",
            "GPG_AGENT_INFO",
            "KUBECONFIG"
        ]
    );
}

#[test]
fn the_eleven_names_of_the_criterion_are_all_secret_shaped() {
    for name in [
        "GITHUB_TOKEN",
        "GH_TOKEN",
        "AWS_PROFILE",
        "MY_API_KEY",
        "my_service_token",
        "PGPASSWORD",
        "DATABASE_URL",
        "DEPLOY_PAT",
        "npm_config__auth",
        "SSH_AUTH_SOCK",
        "GATEWAY_API_KEY",
    ] {
        assert!(is_secret_shaped(name), "{name}");
    }
}

#[test]
fn ordinary_names_are_not_secret_shaped() {
    for name in [
        "PATH", "HOME", "LANG", "SHELL", "USER", "TERM", "PWD", "EDITOR", "TMPDIR",
    ] {
        assert!(!is_secret_shaped(name), "{name}");
    }
}

#[test]
fn a_pat_that_is_not_after_an_underscore_is_not_a_suffix_match() {
    assert!(!is_secret_shaped("PAT"));
    assert!(!is_secret_shaped("PATH"));
    assert!(!is_secret_shaped("COMPAT"));
    assert!(is_secret_shaped("DEPLOY_PAT"));
}

#[test]
fn a_prefix_is_the_start_of_the_name_and_not_a_part_of_it() {
    assert!(!is_secret_shaped("MY_AWS_REGION_NAME"));
    assert!(!is_secret_shaped("AWSOME"));
    assert!(!is_secret_shaped("GHOST"));
    assert!(!is_secret_shaped("NPMRC"));
    assert!(!is_secret_shaped("DOCKERFILE"));
}

#[test]
fn an_exact_name_matches_whole_and_not_as_a_part() {
    assert!(!is_secret_shaped("MY_DATABASE_URL"));
    assert!(!is_secret_shaped("DATABASE_URL_FILE"));
    assert!(!is_secret_shaped("KUBECONFIG_DIR"));
    assert!(!is_secret_shaped("SSH_AUTH_SOCK_PATH"));
}

#[test]
fn a_suffix_is_matched_as_the_end_of_the_name_so_monkey_matches_key_and_keyboard_does_not() {
    assert!(is_secret_shaped("MONKEY"));
    assert!(is_secret_shaped("monkey"));
    assert!(!is_secret_shaped("KEYBOARD"));
    assert!(!is_secret_shaped("TOKENIZER"));
}

#[test]
fn the_empty_name_is_not_secret_shaped() {
    assert!(!is_secret_shaped(""));
}

#[test]
fn the_wider_test_leaves_the_load_checks_is_secret_name_alone() {
    // 0.7's `env` line check uses `is_secret_name`: a role's literal `AWS_PROFILE` or `DOCKER_HOST` still loads.
    assert!(!is_secret_name("AWS_PROFILE"));
    assert!(!is_secret_name("DOCKER_HOST"));
    assert!(is_secret_shaped("AWS_PROFILE"));
    assert!(is_secret_shaped("DOCKER_HOST"));
    assert!(!is_secret_name("DEPLOY_PAT"));
    assert!(!is_secret_name("DATABASE_URL"));
    for name in ["API_KEY", "TOKEN", "CLIENT_SECRET", "DB_PASSWORD"] {
        assert!(is_secret_name(name), "{name}");
    }
}
