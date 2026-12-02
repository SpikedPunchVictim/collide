//! Tests for the hosts a run may reach without asking (ts-0248-nz; 0.7 Pack manifest and Run guardrail keys, Stage 3e):
//! the one pure function that makes the run's list, the host syntax a manifest and a board's list both follow, the
//! manifest's `hosts` key, and the board's key in the settings registry and its layers.

use collide_core::pack::PackManifest;
use collide_core::pack_check::check_manifest;
use collide_core::run_hosts::{
    GIT_HOSTS, HostProblem, RUN_HOSTS_KEY, check_host, resolve_run_hosts,
};
use collide_core::settings::{ConfigFile, check_config_file, repo_file_refusals};
use collide_core::settings_registry::{ValueType, collide_setting, repo_file_keys};
use collide_core::yaml::load_yaml;
use serde_json::json;

fn list(hosts: &[&str]) -> Vec<String> {
    hosts.iter().map(ToString::to_string).collect()
}

// The run's list.

#[test]
fn the_pack_and_the_board_hosts_are_one_list_lowercased_deduplicated_and_sorted() {
    let got = resolve_run_hosts(
        &list(&["registry.npmjs.org", "Example.COM"]),
        &list(&["crates.io", "example.com", "REGISTRY.npmjs.org"]),
        &[],
    );
    assert_eq!(
        got.hosts,
        list(&["crates.io", "example.com", "registry.npmjs.org"])
    );
    assert!(got.problems.is_empty(), "{:?}", got.problems);
}

#[test]
fn the_list_is_empty_when_neither_has_any() {
    let got = resolve_run_hosts(&[], &[], &[]);
    assert!(got.hosts.is_empty());
    assert!(got.problems.is_empty());
}

#[test]
fn a_host_of_the_pack_alone_or_the_board_alone_is_on_the_list() {
    assert_eq!(
        resolve_run_hosts(&list(&["a.example"]), &[], &[]).hosts,
        list(&["a.example"])
    );
    assert_eq!(
        resolve_run_hosts(&[], &list(&["b.example"]), &[]).hosts,
        list(&["b.example"])
    );
}

#[test]
fn a_host_that_serves_git_is_left_off_with_a_problem_that_names_it() {
    let got = resolve_run_hosts(
        &list(&["github.com", "ok.example"]),
        &list(&["GitLab.com"]),
        &[],
    );
    assert_eq!(got.hosts, list(&["ok.example"]));
    assert_eq!(got.problems.len(), 2, "{:?}", got.problems);
    assert!(got.problems.iter().any(|text| text.contains("github.com")));
    assert!(got.problems.iter().any(|text| text.contains("gitlab.com")));
    assert!(
        got.problems.iter().all(|text| text.contains("git")),
        "{:?}",
        got.problems
    );
}

#[test]
fn a_git_host_listed_by_both_is_one_problem() {
    let got = resolve_run_hosts(&list(&["github.com"]), &list(&["github.com"]), &[]);
    assert!(got.hosts.is_empty());
    assert_eq!(got.problems.len(), 1, "{:?}", got.problems);
}

#[test]
fn the_callers_own_git_hosts_are_left_off_too() {
    let got = resolve_run_hosts(
        &list(&["git.corp.example", "ok.example"]),
        &[],
        &list(&["Git.Corp.Example"]),
    );
    assert_eq!(got.hosts, list(&["ok.example"]));
    assert_eq!(got.problems.len(), 1);
    assert!(got.problems[0].contains("git.corp.example"));
}

#[test]
fn a_git_hosts_subdomains_are_left_off_too() {
    // `gist.github.com` serves git, and `api.github.com` can write a repo, so a name under a git host counts as it.
    let got = resolve_run_hosts(
        &list(&["gist.github.com", "api.github.com", "notgithub.com"]),
        &list(&["ci.git.corp.example"]),
        &list(&["git.corp.example"]),
    );
    assert_eq!(got.hosts, list(&["notgithub.com"]));
    assert_eq!(got.problems.len(), 3, "{:?}", got.problems);
}

#[test]
fn the_fixed_git_hosts_are_github_and_gitlab() {
    assert_eq!(GIT_HOSTS, ["github.com", "gitlab.com"]);
}

// The syntax of a host.

#[test]
fn a_plain_host_name_is_accepted() {
    for host in [
        "example.com",
        "registry.npmjs.org",
        "localhost",
        "a-b.c1.example",
        "xn--bcher-kva.example",
    ] {
        assert_eq!(check_host(host), Ok(()), "{host}");
    }
}

#[test]
fn a_scheme_a_port_a_path_a_wildcard_upper_case_or_nothing_is_refused() {
    for (host, problem) in [
        ("https://example.com", HostProblem::Scheme),
        ("example.com:8080", HostProblem::Port),
        ("example.com/path", HostProblem::Path),
        ("*.example.com", HostProblem::Wildcard),
        ("Example.com", HostProblem::UpperCase),
        ("", HostProblem::Empty),
        ("exa mple.com", HostProblem::NotAHostName),
        (".example.com", HostProblem::NotAHostName),
        ("example..com", HostProblem::NotAHostName),
        ("-example.com", HostProblem::NotAHostName),
    ] {
        assert_eq!(check_host(host), Err(problem), "{host:?}");
    }
}

// The manifest's `hosts`.

fn manifest(body: &str) -> PackManifest {
    let text = format!("apiVersion: collide/v0\nname: demo\n{body}");
    load_yaml(text.as_bytes(), "pack.yaml").unwrap_or_else(|error| panic!("{error}\n{text}"))
}

fn refusal_text(body: &str) -> String {
    check_manifest(&manifest(body))
        .expect_err(body)
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_manifest_without_hosts_has_none_and_one_with_hosts_passes_the_check() {
    assert!(manifest("").hosts.is_empty());
    let with = manifest("hosts:\n  - registry.npmjs.org\n  - example.com\n");
    assert_eq!(with.hosts, list(&["registry.npmjs.org", "example.com"]));
    assert!(check_manifest(&with).is_ok());
}

#[test]
fn a_hosts_entry_with_a_scheme_a_port_a_path_a_wildcard_or_upper_case_fails_the_load_naming_it() {
    for (entry, word) in [
        ("https://example.com", "scheme"),
        ("example.com:8080", "port"),
        ("example.com/x", "path"),
        ("*.example.com", "wildcard"),
        ("Example.com", "lower case"),
    ] {
        let text = refusal_text(&format!("hosts:\n  - fine.example\n  - '{entry}'\n"));
        assert!(text.contains(entry), "{text}");
        assert!(text.contains("hosts[1]"), "{text}");
        assert!(text.contains(word), "{entry}: {text}");
        assert!(!text.contains("fine.example"), "{text}");
    }
}

// The board's key.

const KEY_FILE: &str = "run:\n  hosts: [Registry.npmjs.org, example.com]\n";

fn file(text: &str) -> ConfigFile {
    load_yaml(text.as_bytes(), "config.yaml").expect("the file loads")
}

#[test]
fn the_key_is_a_per_user_list_of_text_with_no_default() {
    assert_eq!(RUN_HOSTS_KEY, "run.hosts");
    let setting = collide_setting(RUN_HOSTS_KEY).expect("the key is in the registry");
    assert_eq!(setting.value_type, ValueType::StringList);
    assert!(setting.per_user);
    assert!(setting.default.is_none());
    assert!(!repo_file_keys().contains(&RUN_HOSTS_KEY));
}

#[test]
fn the_key_is_read_from_a_file_and_listed_as_set() {
    let user = file(KEY_FILE);
    assert_eq!(user.collide_keys_set(), [RUN_HOSTS_KEY]);
    assert_eq!(
        user.collide_value(RUN_HOSTS_KEY),
        Some(json!(["Registry.npmjs.org", "example.com"]))
    );
    assert!(check_config_file(&user).is_ok());
}

#[test]
fn the_repos_file_may_not_set_it_and_the_refusal_names_the_key() {
    let refusals = repo_file_refusals(&file(KEY_FILE));
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].key, RUN_HOSTS_KEY);
    let text = refusals[0].to_string();
    assert!(text.contains("`run.hosts`"), "{text}");
    assert!(text.contains("hosts"), "{text}");
}

#[test]
fn a_list_written_with_a_value_reads_back_as_the_same_file() {
    let written = ConfigFile::default()
        .with_value(&["run", "hosts"], json!(["example.com"]))
        .expect("a list of names is a value of the key");
    assert_eq!(written.run.hosts, Some(list(&["example.com"])));
}

#[test]
fn a_bad_entry_in_the_list_is_a_problem_that_names_the_key_and_the_entry() {
    let errors = check_config_file(&file(
        "run: { hosts: [fine.example, 'https://x.example'] }\n",
    ))
    .expect_err("a scheme is not a host name");
    let text = errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("run.hosts"), "{text}");
    assert!(text.contains("https://x.example"), "{text}");
    assert!(!text.contains("fine.example"), "{text}");
}

#[test]
fn an_upper_case_entry_in_the_boards_list_is_fine_because_the_run_lowercases_it() {
    assert!(check_config_file(&file(KEY_FILE)).is_ok());
}
