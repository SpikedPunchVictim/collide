//! The hosts a run may reach without asking (ts-0248-nz; 0.7 Run guardrail keys, Stage 3e).
//!
//! The board's hosts are `run.hosts` in `~/.config/collide/config.yaml` for every board and in
//! `~/.config/collide/boards/<board-id>/config.yaml` for one board; a run gets both lists together. The repo's file is
//! never read for it: `core` refuses the key there, because a repo that listed its own hosts could open the way out for
//! a test it planted. [`resolve`] reads the files and calls the pure [`resolve_run_hosts`].
//!
//! An entry that is not a host name refuses the run, naming the file and the key, as a bad keep list does.

use crate::settings_files::{read_config_file, user_config_dir};
use crate::workspace::Git;
use collide_core::lock::{UrlTarget, url_target};
use collide_core::resolve::is_safe_token;
use collide_core::run_hosts::{RUN_HOSTS_KEY, RunHosts, check_host, resolve_run_hosts};
use std::collections::BTreeSet;
use std::path::Path;

/// The hosts the user lists for a run on `board` (`None` for a run with no board, as a file run has none): the two
/// files' lists together, lowercased, each once. A file that is there and wrong is an error naming it.
fn read(home: Option<&Path>, board: Option<&str>) -> Result<Vec<String>, String> {
    let Some(home) = home.filter(|home| !home.as_os_str().is_empty()) else {
        return Ok(Vec::new());
    };
    let dir = user_config_dir(home);
    let mut hosts = BTreeSet::new();
    let mut add = |path: &Path| -> Result<(), String> {
        for host in read_config_file(path)?.run.hosts.into_iter().flatten() {
            let lower = host.to_lowercase();
            check_host(&lower).map_err(|problem| {
                format!("{}: `{RUN_HOSTS_KEY}`: {host:?} {problem}", path.display())
            })?;
            hosts.insert(lower);
        }
        Ok(())
    };
    add(&dir.join("config.yaml"))?;
    match board {
        Some(board) if is_safe_token(board) => {
            add(&dir.join("boards").join(board).join("config.yaml"))?;
        }
        Some(board) => {
            return Err(format!(
                "the board id `{board}` is not a safe token, so its settings file is not read"
            ));
        }
        None => {}
    }
    Ok(hosts.into_iter().collect())
}

/// The run's list for a phase on `board`: `pack_hosts` (the hosts of the pack whose role the phase runs) and the user's
/// board hosts, with the git hosts left off (`git_hosts` are the ones besides [`collide_core::run_hosts::GIT_HOSTS`]).
pub fn resolve(
    home: Option<&Path>,
    board: Option<&str>,
    pack_hosts: &[String],
    git_hosts: &[String],
) -> Result<RunHosts, String> {
    let board_hosts = read(home, board)?;
    Ok(resolve_run_hosts(pack_hosts, &board_hosts, git_hosts))
}

/// The hosts of every remote of the repository whose main checkout is `repo`: the fetch URLs and the push URLs of each
/// remote `git remote` lists, as git gives them after the `url.<base>.insteadOf` and `pushInsteadOf` rewrites of its
/// configuration (`git remote get-url --all <name>` and `--push --all`). Only a URL with a host counts
/// ([`UrlTarget::Host`]): a path, a `file://` URL and a remote-helper URL name none. Lowercase, each once, sorted.
/// Git is run as the daemon's other git is run (`env` is [`crate::daemon::DaemonOptions::git_env`]) and reads local
/// files only: nothing is fetched. `Err` says why the list could not be read (the folder is gone, git did not run, or
/// git said no), so a caller that must not guess refuses on it.
///
/// A git host is allowed for one phase at a time, when it is asked about (ts-0253-et, the git-host card), so
/// [`resolve`]'s caller passes this list as `git_hosts`, and ts-0253-et reads it again to know which host a fetch or a
/// push would reach.
pub fn remote_hosts(env: &[(String, String)], repo: &Path) -> Result<Vec<String>, String> {
    if !repo.is_dir() {
        return Err(format!(
            "`{}` is not a folder (it is gone or was moved), so its git remotes cannot be read",
            repo.display()
        ));
    }
    let git = Git::with_env(env.to_vec());
    let read = |args: &[&str]| -> Result<String, String> {
        git.text(repo, args).map_err(|error| {
            format!(
                "the git remotes of `{}` could not be read: {error}",
                repo.display()
            )
        })
    };
    let mut hosts = BTreeSet::new();
    for name in read(&["remote"])?
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        for push in [false, true] {
            let mut args = vec!["remote", "get-url"];
            if push {
                args.push("--push");
            }
            args.extend(["--all", "--", name]);
            for url in read(&args)?.lines() {
                if let UrlTarget::Host(host) = url_target(url.trim()) {
                    hosts.insert(host.to_lowercase());
                }
            }
        }
    }
    Ok(hosts.into_iter().collect())
}
