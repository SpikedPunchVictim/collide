//! A fake `gh` for the tests of the built-in `collide/github` pack (ts-0172-xc): a shell script in a folder of the
//! test's own root that logs each call's arguments to a file and either prints a made-up token or fails as a signed-out
//! `gh` does. No test runs the real `gh`, reads a real token or reaches GitHub.

use super::write_executable;
use std::fs;
use std::path::{Path, PathBuf};

/// The token the signed-in fake prints. A test that sees it in any output has found a leak.
pub const FAKE_TOKEN: &str = "fake-token-for-host-tests-0001";

/// What the fake `gh` does when it is run.
#[derive(Clone, Copy)]
pub enum Gh {
    SignedIn,
    SignedOut,
}

/// The folder of the fake `gh` below `root`; put it first on the `PATH` of the login shell.
pub fn folder(root: &Path) -> PathBuf {
    root.join("fake-gh-bin")
}

/// The file the fake `gh` appends one line of arguments to, per call.
pub fn log(root: &Path) -> PathBuf {
    root.join("fake-gh-calls.log")
}

/// Installs the fake `gh` below `root`, and returns its folder.
pub fn install(root: &Path, mode: Gh) -> PathBuf {
    let dir = folder(root);
    fs::create_dir_all(&dir).unwrap();
    let body = match mode {
        Gh::SignedIn => format!("echo '{FAKE_TOKEN}'\n"),
        Gh::SignedOut => "echo 'not logged in' >&2\nexit 1\n".to_string(),
    };
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> '{}'\n{body}",
        log(root).display()
    );
    write_executable(&dir.join("gh"), &script);
    dir
}

/// What the fake `gh` was called with, one line per call; empty when it never ran.
pub fn calls(root: &Path) -> String {
    fs::read_to_string(log(root)).unwrap_or_default()
}
