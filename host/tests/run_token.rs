//! A run's token file and how it is found (ts-0264-aa; 0.2, The CLI's token): the daemon finds the run by the token in
//! `<runs>/<run>/token`, and a run's `collide` finds the token by the run. Every folder is below the test's own root
//! under `/tmp`; nothing here reads the user's home or starts a process.

mod common;

use collide_host::daemon::DaemonPaths;
use collide_host::owner_client::sign_in_token;
use collide_host::run_token::{run_of_token, token_path};
use common::TempRoot;
use std::fs;
use std::path::Path;

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn write_token(runs: &Path, run: &str, text: &str, mode: u32) {
    let dir = runs.join(run);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("token");
    fs::write(&file, text).unwrap();
    collide_host::os::fs::set_mode(&file, mode).unwrap();
}

#[test]
fn the_run_whose_token_file_holds_the_token_is_found() {
    let root = TempRoot::new();
    write_token(root.path(), "run-1", "another-token", 0o600);
    write_token(root.path(), "run-2", TOKEN, 0o600);

    assert_eq!(run_of_token(root.path(), TOKEN).as_deref(), Some("run-2"));
}

#[test]
fn a_token_no_file_holds_finds_no_run() {
    let root = TempRoot::new();
    write_token(root.path(), "run-1", TOKEN, 0o600);

    assert_eq!(run_of_token(root.path(), "not-that-token"), None);
    assert_eq!(run_of_token(&root.join("no-such-folder"), TOKEN), None);
}

#[test]
fn a_run_whose_token_file_is_gone_finds_nothing() {
    let root = TempRoot::new();
    write_token(root.path(), "run-1", TOKEN, 0o600);
    fs::remove_file(root.join("run-1/token")).unwrap();

    assert_eq!(run_of_token(root.path(), TOKEN), None);
}

#[test]
fn an_empty_token_matches_no_run_even_when_a_file_is_empty() {
    let root = TempRoot::new();
    write_token(root.path(), "run-1", "", 0o600);

    assert_eq!(run_of_token(root.path(), ""), None);
}

#[test]
fn a_token_file_others_can_read_is_not_taken() {
    let root = TempRoot::new();
    write_token(root.path(), "run-1", TOKEN, 0o644);
    common::open_to_others(root.join("run-1/token"));

    assert_eq!(run_of_token(root.path(), TOKEN), None);
}

#[test]
fn a_token_file_that_is_a_link_is_not_followed() {
    let root = TempRoot::new();
    let runs = root.join("runs");
    write_token(root.path(), "outside", TOKEN, 0o600);
    fs::create_dir_all(runs.join("run-1")).unwrap();
    collide_host::os::fs::symlink(root.join("outside/token"), runs.join("run-1/token")).unwrap();

    assert_eq!(run_of_token(&runs, TOKEN), None);
}

#[test]
fn the_path_of_a_run_token_is_made_only_for_a_safe_run_id() {
    let runs = Path::new("/tmp/cdt-runs");
    assert_eq!(
        token_path(runs, "run-1700-2"),
        Some(runs.join("run-1700-2").join("token"))
    );
    for bad in ["", "..", "../x", "a/b", "-flag", ".hidden", "a..b", "run 1"] {
        assert_eq!(token_path(runs, bad), None, "{bad:?}");
    }
}

// ---- what a command signs in with ----------------------------------------------------------------------------------

fn paths_with_both_tokens(root: &TempRoot) -> DaemonPaths {
    let paths = DaemonPaths::under(root.path());
    fs::create_dir_all(&paths.socket_dir).unwrap();
    fs::write(&paths.token_file, "owner-token").unwrap();
    collide_host::os::fs::set_mode(&paths.token_file, 0o600).unwrap();
    write_token(&paths.runs_dir, "run-1", TOKEN, 0o600);
    paths
}

#[test]
fn a_command_in_a_run_signs_in_with_the_runs_token_and_does_not_read_the_owners_file() {
    let root = TempRoot::new();
    let paths = paths_with_both_tokens(&root);
    // The owner's file is out of reach, as the run's sandbox makes it.
    collide_host::os::fs::set_mode(&paths.token_file, 0o000).unwrap();

    let token = sign_in_token(&paths, Some("run-1")).unwrap();

    assert_eq!(token, TOKEN);
}

#[test]
fn a_command_outside_a_run_signs_in_with_the_owners_token_as_before() {
    let root = TempRoot::new();
    let paths = paths_with_both_tokens(&root);

    assert_eq!(sign_in_token(&paths, None).unwrap(), "owner-token");
}

#[test]
fn a_run_id_that_is_not_safe_fails_in_plain_words_and_reads_nothing() {
    let root = TempRoot::new();
    let paths = paths_with_both_tokens(&root);
    // A file that a path built from the bad value would reach.
    write_token(root.path(), "stray", "stray-token", 0o600);

    for bad in ["../../stray", "", "a/b", "-x"] {
        let message = sign_in_token(&paths, Some(bad)).unwrap_err().to_string();
        assert!(
            message.contains("COLLIDE_RUN") && message.contains("not a run id"),
            "{bad:?}: {message}"
        );
        assert!(!message.contains("stray-token"), "{message}");
    }
}

#[test]
#[cfg_attr(windows, ignore = "a mode of 0 closes no file to its owner on Windows")]
fn a_run_whose_token_file_is_gone_says_the_run_has_no_token() {
    let root = TempRoot::new();
    let paths = paths_with_both_tokens(&root);
    fs::remove_file(paths.runs_dir.join("run-1/token")).unwrap();
    // Nothing to fall back to either: the owner's file is out of reach, as the run's sandbox makes it.
    collide_host::os::fs::set_mode(&paths.token_file, 0o000).unwrap();

    let message = sign_in_token(&paths, Some("run-1"))
        .unwrap_err()
        .to_string();

    assert!(
        message.contains("run-1") && message.contains("token"),
        "{message}"
    );
}

#[test]
fn a_process_with_the_marker_and_no_run_token_file_signs_in_as_a_person_does() {
    let root = TempRoot::new();
    let paths = paths_with_both_tokens(&root);
    fs::remove_file(paths.runs_dir.join("run-1/token")).unwrap();

    assert_eq!(sign_in_token(&paths, Some("run-1")).unwrap(), "owner-token");
}
