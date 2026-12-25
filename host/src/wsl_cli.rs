//! `collide wsl`, on Windows: which Linux distribution of WSL 2 the app's daemon and its agents run in ([`crate::wsl`]).
//!
//! - `use <distro> [--link <path>]` checks the distribution and keeps it. Without `--link` it looks for
//!   `collide-app-link` on the login shell's `PATH` there.
//! - `status` says which one is used, and checks it again.
//! - `off` goes back to the daemon of Windows, which starts no run of Claude.
//!
//! It changes nothing in the distribution.

use crate::daemon::{DaemonPaths, ROOT_ENV};
use crate::task_cli::exit;
use crate::wsl::{Settings, Wsl, read_settings, write_settings};
use std::io::Write;

pub const USAGE: &str = "\
usage: collide wsl use <distro> [--link <path>]
usage: collide wsl status
usage: collide wsl off";

/// What the check asks the distribution: a line for each, `name=value`, with nothing after `=` for what is missing.
const CHECK: &str = r#"
echo "kernel=$(uname -r)"
for name in collide-app-link claude bwrap socat git; do echo "$name=$(command -v $name)"; done
"#;

/// What a run needs there, and what to say when it is missing.
const NEEDED: [(&str, &str); 4] = [
    ("claude", "install Claude Code there and sign in"),
    ("bwrap", "install the package `bubblewrap`"),
    ("socat", "install the package `socat`"),
    ("git", "install the package `git`"),
];

fn value<'a>(answers: &'a str, name: &str) -> Option<&'a str> {
    answers
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// What is wrong with the distribution that answered `answers`, a line each.
fn problems(answers: &str) -> Vec<String> {
    let mut found = Vec::new();
    if !value(answers, "kernel").is_some_and(|kernel| kernel.to_lowercase().contains("wsl2")) {
        found.push("it is not WSL 2, which Claude's sandbox needs".to_string());
    }
    for (name, fix) in NEEDED {
        if value(answers, name).is_none() {
            found.push(format!("`{name}` is missing: {fix}"));
        }
    }
    found
}

/// Runs the command and returns its exit code.
pub fn run(args: &[String], out: &mut impl Write, err: &mut impl Write) -> u8 {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let paths = DaemonPaths::from_env(
        std::env::var(ROOT_ENV).ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    );
    let done = paths.and_then(|paths| match words.as_slice() {
        ["use", distro] if !distro.starts_with('-') => use_distro(&paths, distro, None, out),
        ["use", distro, "--link", link] if !distro.starts_with('-') => {
            use_distro(&paths, distro, Some(link), out)
        }
        ["status"] => status(&paths, out),
        ["off"] => write_settings(&paths, None).map(|()| {
            let _ = writeln!(
                out,
                "The app uses the daemon of Windows. Restart it if it is open."
            );
            exit::OK
        }),
        _ => {
            let _ = writeln!(out, "{USAGE}");
            Ok(exit::USAGE)
        }
    });
    done.unwrap_or_else(|message| {
        let _ = writeln!(err, "collide wsl: {message}");
        exit::FAILED
    })
}

fn use_distro(
    paths: &DaemonPaths,
    distro: &str,
    link: Option<&str>,
    out: &mut impl Write,
) -> Result<u8, String> {
    let mut settings = Settings {
        distro: distro.to_string(),
        link: String::new(),
    };
    let answers = Wsl::new(settings.clone()).script(CHECK)?;
    settings.link = match link.or(value(&answers, "collide-app-link")) {
        Some(link) if link.starts_with('/') => link.to_string(),
        Some(link) => return Err(format!("`{link}` is not an absolute path in {distro}")),
        None => {
            return Err(format!(
                "`collide-app-link` is not on the PATH of a login shell in {distro}. Build Collide there, or name \
                 it with --link"
            ));
        }
    };
    // A connection proves the rest: the program is there, and a daemon starts and answers.
    Wsl::new(settings.clone()).connect()?;
    write_settings(paths, Some(&settings))?;
    let _ = writeln!(
        out,
        "The app uses the daemon in {distro} ({}). Restart it if it is open.",
        settings.link
    );
    Ok(report(&answers, out))
}

fn status(paths: &DaemonPaths, out: &mut impl Write) -> Result<u8, String> {
    let Some(settings) = read_settings(paths)? else {
        let _ = writeln!(
            out,
            "The app uses the daemon of Windows, which starts no run of Claude: its sandbox needs WSL 2."
        );
        return Ok(exit::OK);
    };
    let _ = writeln!(
        out,
        "The app uses the daemon in {} ({}).",
        settings.distro, settings.link
    );
    let wsl = Wsl::new(settings);
    let answers = wsl.script(CHECK)?;
    wsl.connect()?;
    let _ = writeln!(out, "The daemon there answers.");
    Ok(report(&answers, out))
}

/// Says what a run would still miss. The command failed when there is something.
fn report(answers: &str, out: &mut impl Write) -> u8 {
    let found = problems(answers);
    for problem in &found {
        let _ = writeln!(out, "Runs will not start: {problem}.");
    }
    if found.is_empty() {
        exit::OK
    } else {
        exit::FAILED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "kernel=6.6.87.2-microsoft-standard-WSL2\ncollide-app-link=\nclaude=/home/me/.local/bin/claude\n\
                        bwrap=/usr/bin/bwrap\nsocat=/usr/bin/socat\ngit=/usr/bin/git";

    #[test]
    fn the_check_names_what_is_missing_and_wsl_1() {
        assert_eq!(problems(GOOD), [""; 0]);
        assert_eq!(value(GOOD, "collide-app-link"), None);
        let bad = GOOD
            .replace("6.6.87.2-microsoft-standard-WSL2", "4.4.0-26300-Microsoft")
            .replace("/usr/bin/bwrap", "");
        let found = problems(&bad);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains("not WSL 2") && found[1].contains("bubblewrap"));
    }
}
