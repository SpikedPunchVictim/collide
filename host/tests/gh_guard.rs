//! The tests never run the real `gh` (ts-0176-ds; 0.2 and 0.10, GitHub). A fake `gh` is a script in a test's own temp
//! folder, first on the `PATH` the test builds, and these scans fail when a test is written so that the real one could
//! be found instead: a test that starts `gh` by name, a host test of a GitHub board that never installs its own `gh`,
//! or a pack test that runs the provider with the environment it was started with.
//!
//! They read the test sources, as the guards of `checks/tests/real_tree.rs` do, and so cannot see a `PATH` made at run
//! time: see the item's Decisions for what they leave to review.

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the host crate is in the repository")
        .to_path_buf()
}

/// The files below `dir` whose name ends in `suffix`, in path order. A missing folder has none.
fn files(dir: &Path, suffix: &str) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<_> = read.map(|entry| entry.unwrap().path()).collect();
    entries.sort();
    let mut found = Vec::new();
    for path in entries {
        if path.is_dir() {
            found.extend(files(&path, suffix));
        } else if path.to_string_lossy().ends_with(suffix) {
            found.push(path);
        }
    }
    found
}

fn this_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == "gh_guard.rs")
}

fn rel(path: &Path) -> String {
    path.strip_prefix(repo()).unwrap().display().to_string()
}

/// The host test files and the pack's test files, with their text.
fn sources() -> Vec<(PathBuf, String)> {
    let mut all = files(&repo().join("host").join("tests"), ".rs");
    all.extend(files(
        &repo().join("packs").join("github").join("test"),
        ".ts",
    ));
    all.into_iter()
        .filter(|path| !this_file(path))
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            (path, text)
        })
        .collect()
}

/// What a scan found, as lines of "file: why".
fn assert_none(found: Vec<String>, rule: &str) {
    assert!(found.is_empty(), "{rule}\n{}", found.join("\n"));
}

/// A test that starts `gh` by name finds the first one on its own `PATH`, which on a developer's machine is the real
/// one with a real sign-in. The fake is reached only through the provider, which runs `gh` with the environment the
/// test gave it.
#[test]
fn no_test_starts_gh_by_name() {
    let starts = [
        ["Command::new(\"", "gh\")"].concat(),
        ["execFile('", "gh'"].concat(),
        ["execFileSync('", "gh'"].concat(),
        ["spawn('", "gh'"].concat(),
        ["spawnSync('", "gh'"].concat(),
        ["exec('", "gh "].concat(),
        ["execSync('", "gh "].concat(),
    ];
    let mut found = Vec::new();
    for (path, text) in sources() {
        for start in &starts {
            if text.contains(start.as_str()) {
                found.push(format!("{}: starts `gh` by name ({start})", rel(&path)));
            }
        }
    }
    assert_none(
        found,
        "a test may not start `gh`; run the provider with a `PATH` that has the fake `gh` first:",
    );
}

/// A host test that serves a GitHub board (it starts the fake API, or sets the first-run `gh` check) runs the pack's
/// `gh` through the daemon's login shell, whose `PATH` is the test's own unless the fake `gh` is put first. So each
/// such file installs one with `fake_gh::install`.
#[test]
fn every_host_test_that_serves_a_github_board_installs_its_own_gh() {
    let marks = [
        ["FakeApi", "::start"].concat(),
        ["Gh", "AuthStatus"].concat(),
    ];
    let mut found = Vec::new();
    for (path, text) in sources() {
        let in_common = path.components().any(|part| part.as_os_str() == "common");
        let host_test = path.extension().is_some_and(|ext| ext == "rs");
        if !host_test || in_common || !marks.iter().any(|mark| text.contains(mark.as_str())) {
            continue;
        }
        if !text.contains("fake_gh::install(") {
            found.push(format!(
                "{}: serves a GitHub board and installs no fake `gh`",
                rel(&path)
            ));
        }
    }
    assert_none(
        found,
        "put a fake `gh` first on the login shell's `PATH` (`fake_gh::install` with `clean_shell_with_path`):",
    );
}

/// A pack test that runs the provider, the token reader or the pack's `main` without its own environment runs them
/// with the process's own, whose `PATH` has the real `gh`. Each call names its `env` (or its `PATH`).
#[test]
fn every_pack_test_gives_the_gh_it_runs_an_environment_of_its_own() {
    let mut found = Vec::new();
    for (path, text) in sources() {
        if path.extension().is_none_or(|ext| ext != "ts")
            || path.components().any(|part| part.as_os_str() == "support")
        {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            let at = format!("{}: line {}", rel(&path), index + 1);
            if line.contains("process.env") && !line.contains("COLLIDE_PACK_DATA") {
                found.push(format!("{at}: reads the process's own environment"));
            }
            for call in ["githubProvider(", "readToken("] {
                if line.contains(call) && !line.contains("env") {
                    found.push(format!("{at}: `{call}` without an `env`"));
                }
            }
            if line.contains("spawn(process.execPath") {
                let call = lines[index..]
                    .iter()
                    .take(6)
                    .copied()
                    .collect::<Vec<_>>()
                    .join("\n");
                if !call.contains("env: {") {
                    found.push(format!("{at}: starts the pack's `main` without an `env`"));
                }
            }
        }
    }
    assert_none(
        found,
        "give the call a cleared environment with the fake `gh` first on its `PATH`:",
    );
}
