//! Which environment variables are secret-shaped (0.2, The base environment; open question 13). A run's agent child
//! gets the base environment minus every variable whose name passes [`is_secret_shaped`]: a guess from the name alone,
//! because the value of a variable says nothing the name does not.
//!
//! This is wider than [`crate::settings::is_secret_name`], which the 0.7 `env` line check uses and which stays as it
//! is: a role's literal `env` of `AWS_PROFILE` or `DOCKER_HOST` still loads, and the scrub still removes both from the
//! base environment.
//!
//! The test is case-insensitive. A suffix is the end of the name, so `MONKEY` ends in `KEY` and is secret-shaped, as
//! `is_secret_name` has it: a false positive removes a variable the person can keep by name, and a false negative
//! would leak.

/// A name that ends in one of these is secret-shaped. `_PAT` keeps its underscore, so `PATH` and `PAT` are not.
pub const SECRET_SUFFIXES: [&str; 6] =
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "_PAT", "CREDENTIALS"];

/// A name that begins with one of these is secret-shaped: the tools whose variables hold credentials or name where
/// they are (`AWS_PROFILE` names a profile whose keys are in a file the child could read).
pub const SECRET_PREFIXES: [&str; 5] = ["AWS_", "GH_", "GITHUB_", "NPM_", "DOCKER_"];

/// These names, whole, are secret-shaped: a database URL holds a password, and the three others reach an agent, a
/// socket or a cluster that holds the person's credentials (open question 23: `SSH_AUTH_SOCK` is stripped).
pub const SECRET_NAMES: [&str; 4] = [
    "DATABASE_URL",
    "SSH_AUTH_SOCK",
    "GPG_AGENT_INFO",
    "KUBECONFIG",
];

/// Whether `name` is secret-shaped. A pure function of the name.
pub fn is_secret_shaped(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    SECRET_SUFFIXES.iter().any(|end| upper.ends_with(end))
        || SECRET_PREFIXES.iter().any(|start| upper.starts_with(start))
        || SECRET_NAMES.contains(&upper.as_str())
}
