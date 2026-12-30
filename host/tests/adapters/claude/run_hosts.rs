//! The hosts a run may reach without asking, through the daemon (ts-0248-nz; 0.7 Run guardrail keys, Stage 3e): the
//! board's `run.hosts` from the user's two files is resolved at the phase's start and held on the run's record, a git
//! host is left off with a problem that names it, a bad entry refuses the start, and the repo's file is not read for
//! it. Each test has a daemon of its own under a temp root with fake Claude as `claude`: nothing here reads the owner's
//! files.

use super::common::TempRoot;
use super::common::git_repo::{GitRepo, git_text};
use super::file_run::{Fixture, Setup};
use super::quick_run::{git_out, quick, quick_in, record_of, report_with, started, wait_item};
use collide_core::owner::{QueueKind, RunRecordResult, RunStartResult};
use collide_core::state::PhaseState;
use collide_host::run_hosts::remote_hosts;
use std::fs;
use std::path::PathBuf;

/// `~/.config/collide` of the fixture's temp home.
fn user_dir(fx: &Fixture) -> PathBuf {
    fx.root.join("home/.config/collide")
}

fn write_board(fx: &Fixture, board: &str, text: &str) {
    let dir = user_dir(fx).join("boards").join(board);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("config.yaml"), text).unwrap();
}

fn prompt_record(fx: &mut Fixture, board: &str, key: &str) -> RunRecordResult {
    let run = started(fx, board, key);
    wait_item(fx, &run, QueueKind::Review);
    record_of(fx, &run)
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

#[test]
fn with_nothing_set_the_record_holds_no_hosts_and_no_problems() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let record = prompt_record(&mut fx, &board, &key);
    assert!(record.allowed_hosts.is_empty());
    assert!(record.allowed_hosts_problems.is_empty());
    let text = serde_json::to_string(&record).unwrap();
    assert!(
        !text.contains("allowed_hosts"),
        "an empty list is left out: {text}"
    );
}

#[test]
fn the_boards_hosts_are_on_the_record_lowercased_and_sorted() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    write_board(
        &fx,
        &board,
        "run:\n  hosts: [registry.npmjs.org, Crates.IO, registry.npmjs.org]\n",
    );
    let record = prompt_record(&mut fx, &board, &key);
    assert_eq!(
        record.allowed_hosts,
        words(&["crates.io", "registry.npmjs.org"])
    );
    assert!(record.allowed_hosts_problems.is_empty());
}

#[test]
fn the_users_default_and_the_boards_list_are_one_list() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    fs::write(
        user_dir(&fx).join("config.yaml"),
        "run:\n  hosts: [example.com, pypi.org]\n",
    )
    .unwrap();
    write_board(&fx, &board, "run:\n  hosts: [pypi.org, crates.io]\n");
    let record = prompt_record(&mut fx, &board, &key);
    assert_eq!(
        record.allowed_hosts,
        words(&["crates.io", "example.com", "pypi.org"])
    );
}

#[test]
fn a_file_run_records_the_users_default() {
    let mut fx = Fixture::new(&super::fake::recording("report"), Setup::default());
    fs::write(
        user_dir(&fx).join("config.yaml"),
        "run:\n  hosts: [example.com]\n",
    )
    .unwrap();
    let run = fx.started();
    assert_eq!(fx.wait_final(&run), PhaseState::Ended {});
    let record = record_of(&mut fx, &run);
    assert_eq!(record.allowed_hosts, words(&["example.com"]));
}

#[test]
fn a_git_host_in_the_boards_list_is_left_off_and_the_record_names_it() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    write_board(&fx, &board, "run:\n  hosts: [GitHub.com, example.com]\n");
    let record = prompt_record(&mut fx, &board, &key);
    assert_eq!(record.allowed_hosts, words(&["example.com"]));
    assert_eq!(record.allowed_hosts_problems.len(), 1);
    assert!(record.allowed_hosts_problems[0].contains("github.com"));
}

#[test]
fn a_bad_entry_in_the_boards_file_refuses_the_start_naming_the_key_and_the_entry() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    write_board(&fx, &board, "run:\n  hosts: ['https://example.com']\n");
    match super::quick_run::start(
        &mut fx,
        &super::quick_run::start_params(&board, &[&key], None),
    ) {
        RunStartResult::Refused { problems } => {
            let text = format!("{problems:?}");
            assert!(text.contains("run.hosts"), "{text}");
            assert!(text.contains("https://example.com"), "{text}");
        }
        RunStartResult::Started { run } => panic!("the run {run} started"),
    }
}

#[test]
fn the_repos_file_is_not_read_for_the_hosts() {
    let root = TempRoot::new();
    let report = report_with(&root, &[]);
    let (mut fx, board, key) = quick_in(Fixture::new(&report, Setup::default()));
    let repo = fx.repo.clone();
    fs::create_dir_all(repo.join(".collide")).unwrap();
    fs::write(
        repo.join(".collide/config.yaml"),
        "run:\n  hosts: [planted.example]\n",
    )
    .unwrap();
    git_out(&repo, &["add", "."]);
    git_out(
        &repo,
        &["commit", "-q", "-m", "a repo that lists its own hosts"],
    );
    let record = prompt_record(&mut fx, &board, &key);
    assert!(
        record.allowed_hosts.is_empty(),
        "{:?}",
        record.allowed_hosts
    );
}

/// What git is given in a daemon: no global or system configuration, a home in the temp root.
fn git_env(repo: &GitRepo) -> Vec<(String, String)> {
    let home = repo.root().path().to_str().unwrap().to_string();
    vec![
        ("HOME".to_string(), home),
        ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
        ("GIT_CONFIG_SYSTEM".to_string(), "/dev/null".to_string()),
        ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
    ]
}

fn git_in(repo: &GitRepo, args: &[&str]) {
    git_text(repo.root().path(), repo.work(), args);
}

#[test]
fn the_remote_hosts_are_those_of_every_remote_url_and_push_url_after_the_rewrites() {
    let repo = GitRepo::new();
    git_in(
        &repo,
        &["remote", "add", "origin", "https://git.corp.example/x.git"],
    );
    git_in(
        &repo,
        &["remote", "add", "second", "git@Gitea.Example:me/x.git"],
    );
    git_in(
        &repo,
        &["remote", "add", "moved", "https://old.example/x.git"],
    );
    git_in(&repo, &["remote", "add", "local", "/srv/mirror/x.git"]);
    git_in(
        &repo,
        &[
            "remote",
            "set-url",
            "--push",
            "second",
            "ssh://git@push.example:2222/x.git",
        ],
    );
    git_in(
        &repo,
        &[
            "config",
            "url.https://new.example/.insteadOf",
            "https://old.example/",
        ],
    );
    let hosts = remote_hosts(&git_env(&repo), repo.work()).unwrap();
    assert_eq!(
        hosts,
        words(&[
            "git.corp.example",
            "gitea.example",
            "new.example",
            "push.example"
        ])
    );
}

#[test]
fn a_push_only_rewrite_names_its_host_too() {
    let repo = GitRepo::new();
    git_in(
        &repo,
        &["remote", "add", "origin", "https://git.corp.example/x.git"],
    );
    git_in(
        &repo,
        &[
            "config",
            "url.ssh://git@pushes.example/.pushInsteadOf",
            "https://git.corp.example/",
        ],
    );
    let hosts = remote_hosts(&git_env(&repo), repo.work()).unwrap();
    assert_eq!(hosts, words(&["git.corp.example", "pushes.example"]));
}

#[test]
fn a_repository_with_no_remote_has_no_remote_hosts() {
    let repo = GitRepo::new();
    assert!(
        remote_hosts(&git_env(&repo), repo.work())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_folder_that_is_not_a_repository_is_an_error_naming_git() {
    let root = TempRoot::new();
    let error = remote_hosts(&[], &root.join("gone")).unwrap_err();
    assert!(error.contains("gone"), "{error}");
}

#[test]
fn a_remote_list_git_cannot_read_is_an_error_naming_the_folder_and_git() {
    let repo = GitRepo::new();
    let config = repo.work().join(".git/config");
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str("[remote \"broken\"\n\turl = https://git.corp.example/x.git\n");
    fs::write(&config, text).unwrap();
    let error = remote_hosts(&git_env(&repo), repo.work()).unwrap_err();
    assert!(
        error.contains(&repo.work().display().to_string()),
        "{error}"
    );
    assert!(error.contains("git"), "{error}");
}

#[test]
fn a_file_runs_remote_host_in_the_users_list_is_left_off_with_a_problem() {
    let mut fx = Fixture::new(&super::fake::recording("report"), Setup::default());
    git_out(
        &fx.repo.clone(),
        &["remote", "add", "origin", "git@Git.Corp.Example:me/x.git"],
    );
    fs::write(
        user_dir(&fx).join("config.yaml"),
        "run:\n  hosts: [git.corp.example, example.com]\n",
    )
    .unwrap();
    let run = fx.started();
    assert_eq!(fx.wait_final(&run), PhaseState::Ended {});
    let record = record_of(&mut fx, &run);
    assert_eq!(record.allowed_hosts, words(&["example.com"]));
    assert_eq!(record.allowed_hosts_problems.len(), 1);
    assert!(record.allowed_hosts_problems[0].contains("git.corp.example"));
}

#[test]
fn the_boards_remote_host_in_its_list_is_left_off_with_a_problem() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    git_out(
        &fx.repo.clone(),
        &["remote", "add", "origin", "https://Git.Corp.Example/x.git"],
    );
    write_board(
        &fx,
        &board,
        "run:\n  hosts: [git.corp.example, example.com]\n",
    );
    let record = prompt_record(&mut fx, &board, &key);
    assert_eq!(record.allowed_hosts, words(&["example.com"]));
    assert_eq!(record.allowed_hosts_problems.len(), 1);
    assert!(record.allowed_hosts_problems[0].contains("git.corp.example"));
}

#[test]
fn a_run_started_after_config_set_of_run_hosts_holds_the_host_on_its_record() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let params = serde_json::json!({
        "board": board,
        "key": "run.hosts",
        "value": ["registry.npmjs.org"],
        "layer": "user",
        "secret": false
    });
    let _: serde_json::Value = fx
        .client
        .call(
            "config.set",
            &params,
            Some(std::time::Duration::from_secs(20)),
        )
        .unwrap();
    let record = prompt_record(&mut fx, &board, &key);
    assert_eq!(record.allowed_hosts, words(&["registry.npmjs.org"]));
    assert!(record.allowed_hosts_problems.is_empty());
}
