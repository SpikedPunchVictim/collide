//! The GitHub repository a checkout's `origin` remote names (ts-0168-tq; 0.10, Protocol): the `board.origin` that every
//! provider is given at `initialize`, beside `board.repos` from `board.yaml`. Only github.com counts; another host, or
//! no remote, is `None`.

use crate::boards::remote_origin_url;
use collide_core::board::Board;
use collide_core::provider::BoardInfo;
use std::path::Path;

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

/// What a provider is told of the board: `sources.github.repos` of its `board.yaml` (none when it has no `github`
/// source) and the GitHub repository the checkout's `origin` names. `env` is the git environment of the daemon.
pub fn board_info(board: &Board, root: &Path, env: &[(String, String)]) -> BoardInfo {
    let repos = board
        .sources
        .github
        .as_ref()
        .map(|github| github.repos.clone())
        .unwrap_or_default();
    let origin = remote_origin_url(root, env).and_then(|url| github_repo_of(&url));
    BoardInfo { repos, origin }
}
