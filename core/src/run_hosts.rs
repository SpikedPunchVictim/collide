//! The hosts a run may reach without asking (0.7, Pack manifest and Run guardrail keys; Stage 3e, The snapshot's
//! sandbox settings; ts-0248-nz).
//!
//! Two places declare them: the pack's manifest (`hosts`, for the pack whose role the phase runs) and the board's
//! `run.hosts` key in the person's own files. A repo's `config.yaml` may not set the key, so a repo cannot open the way
//! out for a test it planted. [`resolve_run_hosts`] makes the run's one list from both, with no IO. The caller reads
//! the files and the manifest, and writes the result where the run goes on (the sandbox's network list, the prompt).
//!
//! A host that serves git is never on the list: such a host is allowed for one phase, when the person is asked.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

/// The settings key of the board's hosts.
pub const RUN_HOSTS_KEY: &str = "run.hosts";

/// The hosts that serve git whatever a board's source configuration says. A board's forge host is passed to
/// [`resolve_run_hosts`] besides these. A name under one (`gist.github.com`, `api.github.com`) counts as it.
pub const GIT_HOSTS: [&str; 2] = ["github.com", "gitlab.com"];

/// The longest host name DNS allows, in bytes, and the longest label in it.
const MAX_HOST_BYTES: usize = 253;
const MAX_LABEL_BYTES: usize = 63;

/// Why a host entry is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostProblem {
    Empty,
    /// It has `://`.
    Scheme,
    /// It has a `*`.
    Wildcard,
    /// It has a `/`.
    Path,
    /// It has a `:`.
    Port,
    /// It has a capital letter.
    UpperCase,
    /// It is not made of dot-separated labels of letters, digits and hyphens.
    NotAHostName,
}

impl fmt::Display for HostProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            HostProblem::Empty => "is empty",
            HostProblem::Scheme => "has a scheme; write the host name alone",
            HostProblem::Wildcard => "has a wildcard; name each host",
            HostProblem::Path => "has a path; write the host name alone",
            HostProblem::Port => "has a port; write the host name alone",
            HostProblem::UpperCase => "is not lower case",
            HostProblem::NotAHostName => {
                "is not a host name (dot-separated labels of letters, digits and hyphens)"
            }
        })
    }
}

/// Whether `host` is a host name as a manifest's `hosts` writes one: lowercase, no scheme, port, path or wildcard.
pub fn check_host(host: &str) -> Result<(), HostProblem> {
    if host.is_empty() {
        return Err(HostProblem::Empty);
    }
    if host.contains("://") {
        return Err(HostProblem::Scheme);
    }
    if host.contains('*') {
        return Err(HostProblem::Wildcard);
    }
    if host.contains('/') {
        return Err(HostProblem::Path);
    }
    if host.contains(':') {
        return Err(HostProblem::Port);
    }
    if host.chars().any(|c| c.is_ascii_uppercase()) {
        return Err(HostProblem::UpperCase);
    }
    let label_ok = |label: &str| {
        !label.is_empty()
            && label.len() <= MAX_LABEL_BYTES
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    if host.len() > MAX_HOST_BYTES || !host.split('.').all(label_ok) {
        return Err(HostProblem::NotAHostName);
    }
    Ok(())
}

/// The run's hosts and what was left off.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RunHosts {
    /// Lowercase, each once, sorted.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// One text per host left off, each naming it, sorted by host.
    #[serde(default)]
    pub problems: Vec<String>,
    /// The hosts that serve git for this run, lowercase, each once, sorted: [`GIT_HOSTS`] and the caller's. A name
    /// under one counts as it ([`serves_git`]). The daemon reads it to know which host request is a git host's
    /// (ts-0253-et).
    #[serde(default)]
    pub git_hosts: Vec<String>,
}

/// Whether `host` serves git: it is one of `git_hosts` or a name under one (`gist.github.com` under `github.com`).
/// `git_hosts` holds lowercase names; [`GIT_HOSTS`] is not added here.
pub fn serves_git(host: &str, git_hosts: &[String]) -> bool {
    let host = host.to_lowercase();
    git_hosts.iter().any(|git_host| {
        host == *git_host
            || host
                .strip_suffix(git_host.as_str())
                .is_some_and(|rest| rest.ends_with('.'))
    })
}

/// Whether `host` serves git for a run whose further git hosts (a remote's, the board's forge) are `git_hosts`:
/// [`GIT_HOSTS`] count as well, and a name under any of them.
pub fn is_git_host(host: &str, git_hosts: &[String]) -> bool {
    let fixed: Vec<String> = GIT_HOSTS.iter().map(|host| host.to_string()).collect();
    serves_git(host, &fixed) || serves_git(host, git_hosts)
}

/// The run's list: the union of `pack` (the hosts of the pack whose role the phase runs) and `board` (`run.hosts`),
/// lowercased, each once, sorted. A host that serves git is left off with a problem naming it: [`GIT_HOSTS`] and
/// `git_hosts`, the further ones the caller knows (the board's forge host), and any name under one of them. Nothing
/// is read or written here.
pub fn resolve_run_hosts(pack: &[String], board: &[String], git_hosts: &[String]) -> RunHosts {
    let git: BTreeSet<String> = GIT_HOSTS
        .iter()
        .map(|host| host.to_string())
        .chain(git_hosts.iter().map(|host| host.to_lowercase()))
        .collect();
    let git: Vec<String> = git.into_iter().collect();
    let wanted: BTreeSet<String> = pack
        .iter()
        .chain(board)
        .map(|host| host.to_lowercase())
        .collect();
    let (left_off, hosts): (Vec<String>, Vec<String>) =
        wanted.into_iter().partition(|host| serves_git(host, &git));
    let problems = left_off
        .into_iter()
        .map(|host| {
            format!(
                "`{host}` serves git, so it is not on the run's list of hosts; a git host is allowed for one phase \
                 at a time, when it is asked about"
            )
        })
        .collect();
    RunHosts {
        hosts,
        problems,
        git_hosts: git,
    }
}
