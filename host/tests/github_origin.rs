//! `github_repo_of` and `board_info` (ts-0168-tq): which GitHub repository a remote URL names, and what a provider is
//! told of the board at `initialize`. Temp repositories use the clean git environment of `common::git_repo`.

mod common;

use collide_core::board::Board;
use collide_host::github_origin::{board_info, github_repo_of};
use common::git_repo::GitRepo;
use serde_json::json;

#[test]
fn the_three_url_forms_name_their_repo() {
    for url in [
        "https://github.com/acme/shop",
        "https://github.com/acme/shop.git",
        "https://github.com/acme/shop/",
        "https://user:token@github.com/acme/shop.git",
        "http://github.com/acme/shop.git",
        "ssh://git@github.com/acme/shop.git",
        "ssh://git@github.com:22/acme/shop.git",
        "git@github.com:acme/shop.git",
        "git@github.com:acme/shop",
        "github.com:acme/shop.git",
        "https://GitHub.com/acme/shop.git",
        "git://github.com/acme/shop.git",
    ] {
        assert_eq!(github_repo_of(url).as_deref(), Some("acme/shop"), "{url}");
    }
}

#[test]
fn another_host_names_no_repo() {
    for url in [
        "https://gitlab.com/acme/shop.git",
        "git@gitlab.com:acme/shop.git",
        "ssh://git@bitbucket.org/acme/shop.git",
        "https://github.com.evil.example/acme/shop.git",
        "https://example.com/github.com/acme/shop.git",
        "git@github.company.com:acme/shop.git",
    ] {
        assert_eq!(github_repo_of(url), None, "{url}");
    }
}

#[test]
fn a_path_that_is_not_owner_and_repo_names_no_repo() {
    for url in [
        "",
        "   ",
        "https://github.com",
        "https://github.com/",
        "https://github.com/acme",
        "https://github.com/acme/shop/issues",
        "https://github.com//shop",
        "git@github.com:acme",
        "git@github.com:acme/shop/extra.git",
        "/local/path/to/repo",
        "../relative/repo.git",
        "file:///srv/git/acme/shop.git",
        "ftp://github.com/acme/shop.git",
    ] {
        assert_eq!(github_repo_of(url), None, "{url:?}");
    }
}

fn git_env(repo: &GitRepo) -> Vec<(String, String)> {
    vec![
        ("HOME".to_string(), repo.root().path().display().to_string()),
        ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
        ("GIT_CONFIG_SYSTEM".to_string(), "/dev/null".to_string()),
        ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
    ]
}

fn board(value: serde_json::Value) -> Board {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_checkout_with_a_github_origin_and_repos_gives_both() {
    let repo = GitRepo::new();
    repo.git(&[
        "remote",
        "add",
        "origin",
        "https://github.com/acme/shop.git",
    ]);
    let board = board(json!({ "sources": { "github": { "repos": ["acme/shop", "acme/web"] } } }));

    let info = board_info(&board, repo.work(), &git_env(&repo));
    assert_eq!(info.repos, ["acme/shop", "acme/web"]);
    assert_eq!(info.origin.as_deref(), Some("acme/shop"));
}

#[test]
fn a_board_with_no_github_source_gets_no_repos() {
    let repo = GitRepo::new();
    repo.git(&["remote", "add", "origin", "git@github.com:acme/shop.git"]);

    let info = board_info(&board(json!({})), repo.work(), &git_env(&repo));
    assert!(info.repos.is_empty());
    assert_eq!(info.origin.as_deref(), Some("acme/shop"));
}

#[test]
fn no_remote_gives_a_null_origin() {
    let repo = GitRepo::new();

    let info = board_info(&board(json!({})), repo.work(), &git_env(&repo));
    assert_eq!(info.origin, None);
}

#[test]
fn a_remote_that_is_not_called_origin_gives_a_null_origin() {
    let repo = GitRepo::new();
    repo.git(&[
        "remote",
        "add",
        "upstream",
        "https://github.com/acme/shop.git",
    ]);

    let info = board_info(&board(json!({})), repo.work(), &git_env(&repo));
    assert_eq!(info.origin, None);
}

#[test]
fn a_remote_on_another_host_gives_a_null_origin() {
    let repo = GitRepo::new();
    repo.git(&[
        "remote",
        "add",
        "origin",
        "https://gitlab.com/acme/shop.git",
    ]);

    let info = board_info(&board(json!({})), repo.work(), &git_env(&repo));
    assert_eq!(info.origin, None);
}
