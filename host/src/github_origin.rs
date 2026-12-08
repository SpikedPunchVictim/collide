//! The GitHub repository a checkout's `origin` remote names (ts-0168-tq; 0.10, Protocol): the `board.origin` that every
//! provider is given at `initialize`, beside `board.repos` from `board.yaml`. Only github.com counts; another host, or
//! no remote, is `None`.

use crate::boards::{git_dir_of, remote_origin_url};
use crate::git_objects::GitObjects;
use collide_core::board::Board;
use collide_core::provider::BoardInfo;
use collide_core::yaml::load_yaml;
use std::path::Path;

/// Where a board's own `board.yaml` is in a checkout.
const BOARD_YAML: &str = ".collide/board.yaml";

/// The `owner/repo` that `url` names on github.com, or `None` for another host or a path that is not two names. The
/// forms are `https://github.com/o/r(.git)`, `ssh://git@github.com(:port)/o/r(.git)` and `git@github.com:o/r(.git)`; a
/// trailing slash is ignored and the host is not case sensitive.
pub fn github_repo_of(url: &str) -> Option<String> {
    let url = url.trim();
    let path = match url.split_once("://") {
        Some((scheme, rest)) => {
            if !["https", "http", "ssh", "git"].contains(&scheme.to_ascii_lowercase().as_str()) {
                return None;
            }
            let (authority, path) = rest.split_once('/')?;
            let host = authority
                .rsplit_once('@')
                .map_or(authority, |(_, host)| host);
            let host = host.split_once(':').map_or(host, |(host, _)| host);
            if !host.eq_ignore_ascii_case("github.com") {
                return None;
            }
            path
        }
        None => {
            let (authority, path) = url.split_once(':')?;
            let host = authority
                .rsplit_once('@')
                .map_or(authority, |(_, host)| host);
            if authority.contains('/') || !host.eq_ignore_ascii_case("github.com") {
                return None;
            }
            path
        }
    };
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, repo) = path.split_once('/')?;
    let name =
        |part: &str| !part.is_empty() && !part.contains('/') && !part.contains(char::is_whitespace);
    (name(owner) && name(repo)).then(|| format!("{owner}/{repo}"))
}

/// What a provider is told of the board: `sources.github.repos` and `sources.github.projects` of its `board.yaml`
/// (none when it has no `github` source), its `status_mapping.github` (none when it has none), and the GitHub
/// repository the checkout's `origin` names. `env` is the git environment of the daemon.
pub fn board_info(board: &Board, root: &Path, env: &[(String, String)]) -> BoardInfo {
    let github = board.sources.github.as_ref();
    BoardInfo {
        repos: github
            .map(|github| github.repos.clone())
            .unwrap_or_default(),
        origin: origin_of(root, env),
        projects: github
            .map(|github| github.projects.clone())
            .unwrap_or_default(),
        status_mapping: board.status_mapping.github.clone(),
    }
}

/// The GitHub repository the checkout at `root` names as its `origin`, as [`board_info`] gives it to the providers.
pub fn origin_of(root: &Path, env: &[(String, String)]) -> Option<String> {
    remote_origin_url(root, env).and_then(|url| github_repo_of(&url))
}

/// The GitHub repositories the checkout at `root` has to read, as the first-run check asks (ts-0289-fe): the
/// `sources.github.repos` of its `board.yaml` at `HEAD`, or when it names none, the repository its `origin` names
/// (`origin` is [`origin_of`] for `root`, read by the caller, who has its own use for it). Empty when the folder has
/// no GitHub to read, and then no `gh` runs for it. It reads the committed `board.yaml` only, so a folder opens nothing
/// and no pack loads; a `.collide` that is a pointer file, or a `board.yaml` that does not read, names no repos here.
pub fn github_to_read(root: &Path, env: &[(String, String)], origin: Option<&str>) -> Vec<String> {
    let repos = git_dir_of(root, env)
        .ok()
        .and_then(|git_dir| GitObjects::new().blob_at(&git_dir, "HEAD", BOARD_YAML).ok())
        .flatten()
        .and_then(|bytes| load_yaml::<Board>(&bytes, BOARD_YAML).ok())
        .and_then(|board| board.sources.github)
        .map(|github| github.repos)
        .unwrap_or_default();
    if !repos.is_empty() {
        return repos;
    }
    origin.map(str::to_string).into_iter().collect()
}
