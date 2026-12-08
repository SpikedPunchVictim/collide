//! The first-run checks for `claude` (ts-0192-es; 0.11, First run works with no pack and no tasks; Stage 6a, No-setup
//! open). `board.open` and `board.checks` answer the `git_repo` check ([`crate::boards`]) and these two:
//!
//! - `claude_installed`: `claude` is found on the `PATH` of the base environment, with its version when it can be read.
//!   Not required. Missing, the fix is the install command, for a Copy button.
//! - `claude_logged_in`: the probe of [`crate::adapters::claude::auth_status`]. Not required. Logged out, the fix is to
//!   run `claude` and log in. A probe that did not answer in time, or whose answer made no sense, is "could not check":
//!   not a failure. Left out when `claude` is missing.
//!
//! Neither check is required, because a board opens without `claude`: only runs need it. The two reads that start
//! `claude` (its version, and the probe) run side by side, each for at most [`CHECK_TIMEOUT`], so the checks add at
//! most that to an open once the base environment is captured. The probe's output is never kept; see
//! [`crate::adapters::claude::auth_status`].

use crate::adapters::claude::PROGRAM;
use crate::adapters::claude::auth_status::{Login, LoginProbe};
use crate::bounded_run::run_bounded_in_group;
use crate::claude_versions::ClaudeVersions;
use crate::file_run::find_on_path;
use collide_core::owner::{CheckId, FirstRunCheck};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// The longest the checks wait on one `claude` process (its `--version`, or `auth status`). `claude` starts a runtime
/// and answers in about a second; a first start on a machine that checks each new program can take far longer, and
/// that says "could not check", not "logged out", so the person is never told something false. Five seconds is the most
/// an open waits for them; Check again asks once more.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(5);

/// What the install fix tells a person to run: Claude Code's own installer for macOS (the owner's choice, 2026-11-25).
/// Its setup page also lists npm, as an alternative.
pub const INSTALL_COMMAND: &str = "curl -fsSL https://claude.ai/install.sh | bash";

/// What the checks ask of `claude`: the daemon's cache of versions, its login probe, and the wait on each.
pub struct ClaudeProbes<'a> {
    pub versions: &'a ClaudeVersions,
    pub login: &'a dyn LoginProbe,
    pub timeout: Duration,
}

/// The `claude_installed` check and, when `claude` is found, the `claude_logged_in` check. `env` is the environment a
/// child of the daemon gets ([`crate::base_env::BaseEnvironment::for_child`]); `None` is a daemon with no captured
/// environment to look in.
pub fn claude_checks(
    env: Option<&BTreeMap<String, String>>,
    probes: &ClaudeProbes<'_>,
) -> Vec<FirstRunCheck> {
    let Some(env) = env else {
        return vec![
            installed_unchecked("the daemon has no environment to look for it in yet"),
            login_unchecked("the daemon has no environment to look for it in yet"),
        ];
    };
    let Some(binary) = find_on_path(PROGRAM, env.get("PATH").map(String::as_str)) else {
        return vec![installed_missing()];
    };
    let (version, login) = std::thread::scope(|scope| {
        let version = scope.spawn(|| probes.versions.read_within(&binary, env, probes.timeout));
        let login = scope.spawn(|| probes.login.probe(&binary, env, probes.timeout));
        (version.join(), login.join())
    });
    let version = version.ok().and_then(Result::ok);
    let login =
        login.unwrap_or_else(|_| Login::CouldNotCheck("the check itself failed".to_string()));
    vec![
        installed(version.map(|version| version.to_string())),
        logged_in(login),
    ]
}

/// What the `gh_logged_in` check runs (ts-0289-fe): the GitHub CLI, found on the `PATH` of the base environment.
pub const GH_PROGRAM: &str = "gh";

/// What the sign-in fix tells a person to run, for a Copy button.
pub const GH_LOGIN_COMMAND: &str = "gh auth login";

/// What the `gh` probe found. `CouldNotCheck` carries a reason that is safe to show: it never holds the probe's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GhLogin {
    SignedIn,
    SignedOut,
    CouldNotCheck(String),
}

/// Asks whether `binary` (the GitHub CLI) is signed in, with exactly `env` and no longer than `timeout`.
pub trait GhProbe: Send + Sync {
    fn probe(&self, binary: &Path, env: &BTreeMap<String, String>, timeout: Duration) -> GhLogin;
}

/// `gh auth status`: exit 0 when signed in, exit 1 when not. Its output is read by no one: it can name the account, and
/// `gh` may print a token in it, so nothing of it is kept, in an answer, a message or a log. Any other exit (or none)
/// is "could not check", never "signed out". It runs in a process group of its own, so a timeout ends what it started.
pub struct GhAuthStatus;

impl GhProbe for GhAuthStatus {
    fn probe(&self, binary: &Path, env: &BTreeMap<String, String>, timeout: Duration) -> GhLogin {
        let mut command = Command::new(binary);
        command.args(["auth", "status"]).env_clear().envs(env);
        match run_bounded_in_group(command, None, timeout) {
            Err(reason) => {
                GhLogin::CouldNotCheck(format!("`gh auth status` did not answer: {reason}"))
            }
            Ok(run) => match run.code {
                Some(0) => GhLogin::SignedIn,
                Some(1) => GhLogin::SignedOut,
                _ => GhLogin::CouldNotCheck(
                    "`gh auth status` ended in a way that is neither signed in nor signed out"
                        .to_string(),
                ),
            },
        }
    }
}

/// The probe that never runs `gh`: it says "could not check". [`crate::daemon::DaemonOptions::new`] gives it, and only
/// the daemon's own binary gives [`GhAuthStatus`] ([`gh_probe_from_env`]).
pub struct GhNotChecked;

impl GhProbe for GhNotChecked {
    fn probe(&self, _: &Path, _: &BTreeMap<String, String>, _: Duration) -> GhLogin {
        GhLogin::CouldNotCheck("this daemon does not ask `gh` whether it is signed in".to_string())
    }
}

/// What `collide-daemon` uses, from `COLLIDE_DAEMON_ROOT` as it has it: [`GhAuthStatus`] for a daemon of the user's
/// own, and [`GhNotChecked`] for one under an overridden root, which is a test's or a developer's and runs no real `gh`
/// (the same rule as [`crate::adapters::claude::auth_status::probe_from_env`]).
pub fn gh_probe_from_env(root: Option<&str>) -> std::sync::Arc<dyn GhProbe> {
    match root {
        Some(_) => std::sync::Arc::new(GhNotChecked),
        None => std::sync::Arc::new(GhAuthStatus),
    }
}

/// The `gh_logged_in` check, for a folder that has GitHub to read: `repos` are the `owner/name` it reads (the repos of
/// its `board.yaml`, or else its `origin`). The check is optional: signed out, it names `gh auth login`, and the board
/// opens all the same. `env` is as for [`claude_checks`].
pub fn gh_check(
    env: Option<&BTreeMap<String, String>>,
    repos: &[String],
    probe: &dyn GhProbe,
    timeout: Duration,
) -> FirstRunCheck {
    let of = repos.join(", ");
    let Some(env) = env else {
        return gh_unchecked("the daemon has no environment to look for it in yet");
    };
    let Some(binary) = find_on_path(GH_PROGRAM, env.get("PATH").map(String::as_str)) else {
        return check(
            CheckId::GhLoggedIn,
            false,
            format!(
                "The GitHub CLI (`{GH_PROGRAM}`) is not installed. Install it from https://cli.github.com, then run \
                 `{GH_LOGIN_COMMAND}`. You can open the board now; the issues of {of} show once it is signed in."
            ),
            None,
            false,
        );
    };
    match probe.probe(&binary, env, timeout) {
        GhLogin::SignedIn => check(
            CheckId::GhLoggedIn,
            true,
            format!("The GitHub CLI is signed in. The issues of {of} load into the board."),
            None,
            false,
        ),
        GhLogin::SignedOut => check(
            CheckId::GhLoggedIn,
            false,
            format!(
                "The GitHub CLI is not signed in. Run `{GH_LOGIN_COMMAND}` in a terminal. You can open the board now; \
                 the issues of {of} show once you are signed in."
            ),
            Some(GH_LOGIN_COMMAND),
            false,
        ),
        GhLogin::CouldNotCheck(reason) => gh_unchecked(&reason),
    }
}

fn gh_unchecked(reason: &str) -> FirstRunCheck {
    check(
        CheckId::GhLoggedIn,
        true,
        format!(
            "Could not check whether the GitHub CLI is signed in: {reason}. Check again, or run `gh auth status` in a \
             terminal to see. You can open the board now."
        ),
        None,
        true,
    )
}

fn check(
    id: CheckId,
    ok: bool,
    message: String,
    copy: Option<&str>,
    could_not_check: bool,
) -> FirstRunCheck {
    FirstRunCheck {
        id,
        ok,
        required: false,
        message,
        copy: copy.map(str::to_string),
        could_not_check,
    }
}

fn installed(version: Option<String>) -> FirstRunCheck {
    let message = match version {
        Some(version) => format!("Claude Code is installed, version {version}."),
        None => "Claude Code is installed. Its version could not be read.".to_string(),
    };
    check(CheckId::ClaudeInstalled, true, message, None, false)
}

fn installed_missing() -> FirstRunCheck {
    check(
        CheckId::ClaudeInstalled,
        false,
        format!("Claude Code is not installed. Install it, then check again: `{INSTALL_COMMAND}`"),
        Some(INSTALL_COMMAND),
        false,
    )
}

fn installed_unchecked(reason: &str) -> FirstRunCheck {
    check(
        CheckId::ClaudeInstalled,
        true,
        format!(
            "Could not check whether Claude Code is installed: {reason}. Check again in a moment."
        ),
        None,
        true,
    )
}

fn logged_in(login: Login) -> FirstRunCheck {
    match login {
        Login::LoggedIn => check(CheckId::ClaudeLoggedIn, true, "Claude Code is logged in.".to_string(), None, false),
        Login::LoggedOut => check(
            CheckId::ClaudeLoggedIn,
            false,
            "Claude Code is not logged in. Run `claude` in a terminal and log in. You can open the board now; \
             runs need it."
                .to_string(),
            Some(PROGRAM),
            false,
        ),
        Login::CouldNotCheck(reason) => login_unchecked(&reason),
    }
}

fn login_unchecked(reason: &str) -> FirstRunCheck {
    check(
        CheckId::ClaudeLoggedIn,
        true,
        format!(
            "Could not check whether Claude Code is logged in: {reason}. Check again, or run `{PROGRAM}` in a \
             terminal to see. You can open the board now; runs need it."
        ),
        None,
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::claude::auth_status::NotChecked;
    use crate::claude_versions::VersionsOptions;
    use std::sync::Arc;

    #[test]
    fn with_no_environment_to_look_in_both_checks_say_could_not_check() {
        let versions = ClaudeVersions::new(VersionsOptions::new(None, Arc::new(|_| {})));
        let probes = ClaudeProbes {
            versions: &versions,
            login: &NotChecked,
            timeout: CHECK_TIMEOUT,
        };

        let checks = claude_checks(None, &probes);

        let ids: Vec<CheckId> = checks.iter().map(|check| check.id).collect();
        assert_eq!(ids, [CheckId::ClaudeInstalled, CheckId::ClaudeLoggedIn]);
        for check in &checks {
            assert!(
                check.ok && check.could_not_check && !check.required,
                "{check:?}"
            );
        }
    }

    #[test]
    fn an_environment_with_no_path_finds_no_claude() {
        let versions = ClaudeVersions::new(VersionsOptions::new(None, Arc::new(|_| {})));
        let probes = ClaudeProbes {
            versions: &versions,
            login: &NotChecked,
            timeout: CHECK_TIMEOUT,
        };

        let checks = claude_checks(Some(&BTreeMap::new()), &probes);

        assert_eq!(checks.len(), 1, "{checks:?}");
        assert_eq!(checks[0].id, CheckId::ClaudeInstalled);
        assert!(!checks[0].ok);
        assert_eq!(checks[0].copy.as_deref(), Some(INSTALL_COMMAND));
    }

    #[test]
    fn with_no_environment_to_look_in_the_gh_check_says_could_not_check() {
        let check = gh_check(
            None,
            &["acme/shop".to_string()],
            &GhNotChecked,
            CHECK_TIMEOUT,
        );

        assert_eq!(check.id, CheckId::GhLoggedIn);
        assert!(
            check.ok && check.could_not_check && !check.required,
            "{check:?}"
        );
    }

    #[test]
    fn an_environment_with_no_path_finds_no_gh_and_the_check_fails_with_the_fix() {
        let check = gh_check(
            Some(&BTreeMap::new()),
            &["acme/shop".to_string()],
            &GhNotChecked,
            CHECK_TIMEOUT,
        );

        assert!(
            !check.ok && !check.required && !check.could_not_check,
            "{check:?}"
        );
        assert!(check.message.contains("not installed"), "{}", check.message);
        assert!(check.message.contains("acme/shop"), "{}", check.message);
    }

    #[test]
    fn a_daemon_under_an_overridden_root_never_asks_gh() {
        let probe = gh_probe_from_env(Some("/tmp/x"));
        let found = probe.probe(
            Path::new("/nonexistent/gh"),
            &BTreeMap::new(),
            Duration::from_secs(1),
        );
        let GhLogin::CouldNotCheck(reason) = found else {
            panic!("a daemon that does not ask gives no answer");
        };
        assert!(reason.contains("does not ask"), "{reason}");
    }

    #[test]
    fn a_daemon_with_no_root_override_runs_gh_auth_status() {
        // The real probe on a program that is not there: it tries to start it, and cannot.
        let probe = gh_probe_from_env(None);
        let GhLogin::CouldNotCheck(reason) = probe.probe(
            Path::new("/nonexistent/gh"),
            &BTreeMap::new(),
            Duration::from_secs(1),
        ) else {
            panic!("a program that is not there gives no answer");
        };
        assert!(reason.contains("auth status"), "{reason}");
    }
}
