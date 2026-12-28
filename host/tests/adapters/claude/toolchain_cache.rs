//! A board's private toolchain cache through the daemon (ts-0257-gs; Stage 3e, "The snapshot's sandbox settings"; open
//! question 24): the first run of a board makes the cache as clones of the person's caches, the agent's environment
//! names it, the snapshot's write list holds it and pnpm's two lock folders (and none of the person's own caches or
//! their home), a floor above the free space pauses the run before the clone, and a run with no board has none. The
//! filesystem helper is a test double; every daemon here has a login shell of `env -i` and a temp home, so the person's
//! caches are the fixture's, at the tools' defaults under it. Nothing here reads the person's real caches.

use super::common::TempRoot;
use super::common::cache_clone::{Answer, RecordingClone};
use super::file_run::{Fixture, Setup, recording_with};
use super::quick_run::{
    answer, create, quick_in, report_with, start, start_params, started, wait_item,
};
use collide_core::owner::{QueueAnswer, QueueItem, QueueKind};
use collide_core::state::{PauseCause, PhaseState, RunState};
use collide_host::disk::FreeSpace;
use collide_host::sysproc::daemon_uid;
use collide_host::toolchain_cache::{PersonCaches, ROWS};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A login shell whose capture is `PATH` and a `HOME` and nothing of the test process's environment.
pub(super) const PROFILE: &str =
    "exec /usr/bin/env -i PATH=\"$PATH\" HOME=/nonexistent-home /bin/sh -c \"$4\"";

fn setup(cloner: &Arc<RecordingClone>) -> Setup {
    Setup {
        profile: PROFILE.to_string(),
        cache_clone: Some(cloner.clone()),
        ..Setup::default()
    }
}

fn real(path: &Path) -> PathBuf {
    collide_host::os::fs::canonicalize(path).unwrap()
}

/// Where the fixture's person has each cache: the tools' defaults under the fixture's home.
fn person_sources(fx: &Fixture) -> Vec<PathBuf> {
    let home = fx.root.join("home");
    let env = BTreeMap::new();
    let person = PersonCaches {
        home: &home,
        env: &env,
    };
    ROWS.iter().map(|row| person.source(row.source)).collect()
}

/// Makes each of the person's caches in the fixture's home, with one file.
pub(super) fn person_has_caches(fx: &Fixture) -> Vec<PathBuf> {
    let sources = person_sources(fx);
    for source in &sources {
        fs::create_dir_all(source).unwrap();
        fs::write(source.join("entry"), "the person's").unwrap();
    }
    sources
}

pub(super) fn cache_of(fx: &Fixture, board: &str) -> PathBuf {
    real(&fx.root.join("data")).join("toolchains").join(board)
}

fn dumped_env(dumped: &Path) -> serde_json::Map<String, Value> {
    let seen: Value = serde_json::from_str(&fs::read_to_string(dumped).unwrap()).unwrap();
    seen["env"].as_object().expect("an environment").clone()
}

fn settings_of(fx: &Fixture, run: &str) -> Value {
    let path = fx.paths().runs_dir.join(run).join("snapshot/settings.json");
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item.as_str().unwrap().to_string())
        .collect()
}

/// A board with the person's caches, one run of it that has ended, and what the agent's environment and settings were.
struct First {
    _root: TempRoot,
    fx: Fixture,
    board: String,
    key: String,
    run: String,
    dumped: PathBuf,
    sources: Vec<PathBuf>,
    cloner: Arc<RecordingClone>,
}

fn first_run() -> First {
    let root = TempRoot::new();
    let dumped = root.join("launch.json");
    let recording = report_with(&root, &[json!({"dump_launch": dumped})]);
    let cloner = RecordingClone::new(Answer::Clone);
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, setup(&cloner)));
    let sources = person_has_caches(&fx);
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);
    First {
        _root: root,
        fx,
        board,
        key,
        run,
        dumped,
        sources,
        cloner,
    }
}

#[test]
fn the_agents_environment_names_the_four_toolchain_variables_in_the_boards_cache() {
    let first = first_run();
    let env = dumped_env(&first.dumped);
    let cache = cache_of(&first.fx, &first.board);
    for row in ROWS {
        let want = cache.join(row.folder);
        assert_eq!(
            // The names of variables have no case on Windows, and python gives them in capitals.
            env.get(&if cfg!(windows) {
                row.variable.to_uppercase()
            } else {
                row.variable.to_string()
            }),
            Some(&json!(want.to_str().unwrap())),
            "{}",
            row.variable
        );
        assert!(want.is_dir(), "{}", want.display());
    }
}

#[test]
fn the_first_run_clones_each_of_the_persons_caches_once_and_a_second_run_clones_nothing() {
    let mut first = first_run();
    let cache = cache_of(&first.fx, &first.board);
    let want: Vec<(PathBuf, PathBuf)> = ROWS
        .iter()
        .zip(&first.sources)
        .map(|(row, source)| {
            let making = cache.join(format!("{}.making", row.folder));
            (source.clone(), making.join(row.clone_at))
        })
        .collect();
    assert_eq!(first.cloner.calls(), want);
    let second_key = create(&mut first.fx, &first.board, "a second task");
    let second = started(&mut first.fx, &first.board, &second_key);
    wait_item(&mut first.fx, &second, QueueKind::Review);
    assert_eq!(first.cloner.calls(), want, "the cache was there");
    assert_ne!(first.key, second_key);
    assert_ne!(first.run, second);
}

#[test]
fn the_snapshots_write_list_holds_the_cache_and_pnpms_lock_folders_and_nothing_of_the_persons() {
    let first = first_run();
    let settings = settings_of(&first.fx, &first.run);
    let written = strings(&settings["sandbox"]["filesystem"]["allowWrite"]);
    let cache = cache_of(&first.fx, &first.board);
    assert!(
        written.contains(&cache.to_str().unwrap().to_string()),
        "{written:?}"
    );
    let tmp = real(Path::new("/tmp"));
    for name in ["pnpm-store-operation-locks", "pnpm-dir-locks"] {
        let folder = format!("{}/{name}-{}", tmp.display(), daemon_uid());
        let written: Vec<String> = written
            .iter()
            .map(|path| super::common::with_slashes(path))
            .collect();
        let folder = super::common::with_slashes(&folder);
        assert!(written.contains(&folder), "{folder} not in {written:?}");
    }
    let home = real(&first.fx.root.join("home"));
    for path in &written {
        assert!(
            !Path::new(path).starts_with(&home),
            "{path} is under the home"
        );
        assert_ne!(Path::new(path), home);
        for source in &first.sources {
            assert!(
                !Path::new(path).starts_with(source),
                "{path} is a shared cache"
            );
        }
    }
    let read_again = strings(&settings["sandbox"]["filesystem"]["allowRead"]);
    assert!(
        read_again.contains(&cache.to_str().unwrap().to_string()),
        "{read_again:?}"
    );
    let denied = strings(&settings["sandbox"]["filesystem"]["denyRead"]);
    let data = real(&first.fx.root.join("data"));
    assert!(
        denied.contains(&data.to_str().unwrap().to_string()),
        "the data folder stays denied"
    );
}

#[test]
fn a_run_with_no_board_has_no_cache_and_no_toolchain_variables() {
    let root = TempRoot::new();
    let dumped = root.join("launch.json");
    let path = recording_with(
        root.path(),
        "no-board.jsonl",
        &[json!({"dump_launch": dumped})],
    );
    let cloner = RecordingClone::new(Answer::Clone);
    let mut fx = Fixture::new(&path, setup(&cloner));
    person_has_caches(&fx);
    let run = fx.started();
    assert_eq!(fx.wait_final(&run), PhaseState::Ended {});
    let env = dumped_env(&dumped);
    for row in ROWS {
        assert!(!env.contains_key(row.variable), "{}", row.variable);
    }
    let settings = settings_of(&fx, &run);
    let written = strings(&settings["sandbox"]["filesystem"]["allowWrite"]);
    assert!(
        !written
            .iter()
            .any(|path| path.contains("toolchains") || path.contains("pnpm-")),
        "{written:?}"
    );
    assert!(cloner.calls().is_empty());
    assert!(!fx.root.join("data/toolchains").exists());
}

/// Free space that is low for the board's cache folder and high everywhere else, until `freed`.
pub(super) struct LowForTheCache {
    pub(super) freed: Arc<AtomicBool>,
}

impl FreeSpace for LowForTheCache {
    fn free_bytes(&self, path: &Path) -> io::Result<u64> {
        let low = path
            .components()
            .any(|part| part.as_os_str() == "toolchains");
        Ok(if low && !self.freed.load(Ordering::SeqCst) {
            0
        } else {
            u64::MAX
        })
    }
}

#[test]
fn a_floor_above_the_free_space_pauses_the_run_before_the_cache_is_cloned_and_a_resume_makes_it() {
    let root = TempRoot::new();
    let recording = report_with(&root, &[]);
    let cloner = RecordingClone::new(Answer::Clone);
    let freed = Arc::new(AtomicBool::new(false));
    let mut options = setup(&cloner);
    options.free_space = Some(Arc::new(LowForTheCache {
        freed: freed.clone(),
    }));
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, options));
    person_has_caches(&fx);
    let run = started(&mut fx, &board, &key);
    let item: QueueItem = wait_item(&mut fx, &run, QueueKind::DiskFull);
    assert!(item.title.contains("toolchain cache"), "{}", item.title);
    assert_eq!(
        fx.phases.run_state(&run),
        Some(RunState::Paused {
            cause: PauseCause::Disk
        })
    );
    assert!(
        cloner.calls().is_empty(),
        "no clone before the floor is read"
    );
    assert!(
        !fx.root.join("data/toolchains").exists(),
        "no folder was made"
    );
    assert_eq!(
        fx.phases.state(&Fixture::key(&run)),
        None,
        "no phase was started"
    );
    freed.store(true, Ordering::SeqCst);
    answer(&mut fx, &item, QueueAnswer::Resume {});
    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(cloner.calls().len(), 4);
    assert!(cache_of(&fx, &board).join("pnpm-store").is_dir());
}

#[test]
fn a_refused_clone_still_starts_the_run_with_empty_folders() {
    let root = TempRoot::new();
    let dumped = root.join("launch.json");
    let recording = report_with(&root, &[json!({"dump_launch": dumped})]);
    let cloner = RecordingClone::new(Answer::Refuse);
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, setup(&cloner)));
    person_has_caches(&fx);
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);
    let cache = cache_of(&fx, &board);
    for row in ROWS {
        let folder = cache.join(row.folder);
        assert!(folder.is_dir(), "{}", folder.display());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "{}", row.folder);
    }
    assert_eq!(
        dumped_env(&dumped).get("CARGO_HOME"),
        Some(&json!(cache.join("cargo").to_str().unwrap()))
    );
}

#[test]
fn a_run_that_cannot_make_the_cache_is_refused_naming_it() {
    let root = TempRoot::new();
    let recording = report_with(&root, &[]);
    let cloner = RecordingClone::new(Answer::Clone);
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, setup(&cloner)));
    // A file where the folder of all the caches goes.
    fs::write(fx.root.join("data/toolchains"), "in the way").unwrap();
    let result = start(&mut fx, &start_params(&board, &[&key], None));
    let text = format!("{result:?}");
    assert!(text.contains("toolchain cache"), "{text}");
    assert!(cloner.calls().is_empty());
}

#[test]
fn a_run_does_not_start_while_its_boards_cache_is_being_cleared() {
    let root = TempRoot::new();
    let recording = report_with(&root, &[]);
    let cloner = RecordingClone::new(Answer::Clone);
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, setup(&cloner)));
    // Taken out of the fixture, so the hold does not borrow it while the run is started.
    let daemon = fx.daemon.take().unwrap();
    let held = daemon.hold_cache(&board).unwrap();
    let result = start(&mut fx, &start_params(&board, &[&key], None));
    let text = format!("{result:?}");
    assert!(text.contains("being cleared"), "{text}");
    assert!(cloner.calls().is_empty());
    let worktrees = fs::read_dir(fx.root.join("data/workspaces"))
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(worktrees, 0, "the refused start left its worktree");
    let branches = std::process::Command::new("git")
        .args(["branch", "--list", "collide/*"])
        .current_dir(&fx.repo)
        .output()
        .unwrap();
    assert!(branches.status.success());
    assert_eq!(
        String::from_utf8_lossy(&branches.stdout),
        "",
        "the refused start left its branch"
    );
    drop(held);
    fx.daemon = Some(daemon);
}
