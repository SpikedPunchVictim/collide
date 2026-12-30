//! `config.hosts` and `config.set` for `run.hosts` (ts-0486-hk): both user files are reported separately with comment
//! detection, invalid names and git hosts are refused by `config.set`, and removing a pre-existing hand-edited git
//! host is allowed.

mod common;

use collide_core::owner::{ConfigHostsResult, RunHostScope};
use common::config_fixture::Fixture;
use serde_json::{Value, json};
use std::time::Duration;

#[test]
fn config_hosts_lists_both_files_with_comments_and_config_set_refuses_git_and_bad_hosts() {
    let fixture = Fixture::new();
    let board = fixture.board();
    let global_path = fixture.home().join(".config/collide/config.yaml");
    fixture.write_user("config.yaml", "# keep me\nrun:\n  hosts: [crates.io]\n");
    fixture.write_user(
        &format!("boards/{board}/config.yaml"),
        "run:\n  hosts: [registry.npmjs.org, github.com]\n",
    );

    let mut client = fixture.client();
    let result: ConfigHostsResult = client
        .call(
            "config.hosts",
            &json!({ "board": board }),
            Some(Duration::from_secs(20)),
        )
        .unwrap();
    assert_eq!(result.files.len(), 2);
    assert_eq!(result.files[0].scope, RunHostScope::Global);
    assert!(result.files[0].has_comment);
    assert_eq!(result.files[0].hosts, vec!["crates.io"]);
    assert_eq!(result.files[1].scope, RunHostScope::Board);
    assert!(!result.files[1].has_comment);
    assert_eq!(
        result.files[1].hosts,
        vec!["github.com", "registry.npmjs.org"]
    );

    // Adding a git host is refused.
    let err = client
        .call::<_, Value>(
            "config.set",
            &json!({
                "board": board,
                "key": "run.hosts",
                "value": ["registry.npmjs.org", "github.com", "gitlab.com"],
                "layer": "user",
                "secret": false
            }),
            Some(Duration::from_secs(20)),
        )
        .unwrap_err();
    assert!(err.to_string().contains("serves git"), "{err}");

    // Removing a pre-existing hand-edited git host is allowed.
    client
        .call::<_, Value>(
            "config.set",
            &json!({
                "board": board,
                "key": "run.hosts",
                "value": ["registry.npmjs.org"],
                "layer": "user",
                "secret": false
            }),
            Some(Duration::from_secs(20)),
        )
        .unwrap();

    // Invalid host name is refused.
    let err = client
        .call::<_, Value>(
            "config.set",
            &json!({
                "board": board,
                "key": "run.hosts",
                "value": ["https://registry.npmjs.org"],
                "layer": "user",
                "secret": false
            }),
            Some(Duration::from_secs(20)),
        )
        .unwrap_err();
    assert!(err.to_string().contains("scheme"), "{err}");

    // Global file with a comment is refused by config.set.
    let err = client
        .call::<_, Value>(
            "config.set",
            &json!({
                "board": Value::Null,
                "key": "run.hosts",
                "value": ["crates.io", "pypi.org"],
                "layer": "user",
                "secret": false
            }),
            Some(Duration::from_secs(20)),
        )
        .unwrap_err();
    assert!(err.to_string().contains("comment"), "{err}");
    assert!(
        err.to_string().contains(global_path.to_str().unwrap()),
        "{err}"
    );
}
