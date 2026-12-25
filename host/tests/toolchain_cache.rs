//! A board's private toolchain cache (ts-0257-gs; Stage 3e, "The snapshot's sandbox settings"; open question 24): the
//! folder, how it starts (a clone of each of the person's caches, one call per folder; empty when the clone is refused
//! or the person has no such cache; never a plain copy), the disk floor before anything is made, the four toolchain
//! variables, and the exact-path removal. The filesystem helper is a test double ([`RecordingClone`]) except in the
//! one test that clones for real. Every folder is under a temp root, which stands in for the person's home and caches:
//! no test reads the person's real ones.

mod common;

use collide_host::disk::{Before, DiskGuard, Floor, FreeSpace};
use collide_host::toolchain_cache::{
    CACHES_DIR, CacheError, CloneTree, LOCK_ROWS, PersonCaches, ROWS, Source, Start, SystemClone,
    cache_path, ensure, environment, lock_folders, pending, real_lock_folder, remove,
};
use common::TempRoot;
use common::cache_clone::{Answer, FROM_FILE, RecordingClone};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

const GIB: u64 = 1024 * 1024 * 1024;

struct Free(u64);

impl FreeSpace for Free {
    fn free_bytes(&self, _path: &Path) -> io::Result<u64> {
        Ok(self.0)
    }
}

/// The person's caches under `root/home`, named by the variables a login shell sets, each with one file in it.
struct Person {
    root: TempRoot,
    env: BTreeMap<String, String>,
}

impl Person {
    fn new() -> Person {
        let root = TempRoot::new();
        let env: BTreeMap<String, String> = [
            ("CARGO_HOME", "home/cargo-home"),
            ("PNPM_HOME", "home/pnpm-home"),
            ("pnpm_config_store_dir", "home/store"),
            ("pnpm_config_cache_dir", "home/metadata"),
        ]
        .iter()
        .map(|(name, path)| {
            (
                name.to_string(),
                root.join(path).to_str().unwrap().to_string(),
            )
        })
        .collect();
        let person = Person { root, env };
        for source in [
            Source::CargoRegistry,
            Source::PnpmStore,
            Source::PnpmMetadata,
            Source::PnpmEngine,
        ] {
            let folder = person.source(source);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("entry"), format!("{source:?}")).unwrap();
        }
        person
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    fn source(&self, source: Source) -> PathBuf {
        PersonCaches {
            home: &self.home(),
            env: &self.env,
        }
        .source(source)
    }

    fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    fn ensure(
        &self,
        board: &str,
        cloner: &RecordingClone,
        free: u64,
    ) -> Result<collide_host::toolchain_cache::Cache, CacheError> {
        let free = Free(free);
        let guard = DiskGuard::new(&free, Floor::from_gib(5));
        let home = self.home();
        let person = PersonCaches {
            home: &home,
            env: &self.env,
        };
        ensure(&self.data(), board, &person, cloner, &guard)
    }
}

fn real(path: &Path) -> PathBuf {
    collide_host::os::fs::canonicalize(path).unwrap()
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

// ---- the folder -----------------------------------------------------------------------------------------------------

#[test]
fn the_cache_is_a_folder_of_the_data_folder_for_the_board_id_with_a_real_path() {
    let person = Person::new();
    fs::create_dir_all(person.data()).unwrap();
    let linked = person.root.join("linked-data");
    collide_host::os::fs::symlink(person.data(), &linked).unwrap();
    let free = Free(50 * GIB);
    let guard = DiskGuard::new(&free, Floor::from_gib(5));
    let home = person.home();
    let caches = PersonCaches {
        home: &home,
        env: &person.env,
    };
    let refusing = RecordingClone::new(Answer::Refuse);
    let cache = ensure(&linked, "board-a", &caches, &*refusing, &guard).expect("a cache");
    assert_eq!(
        cache.dir,
        real(&person.data()).join(CACHES_DIR).join("board-a")
    );
    assert_eq!(
        cache.dir,
        real(&cache.dir),
        "a link in the path would deny what it allows"
    );
}

#[test]
fn every_toolchain_folder_is_made_for_a_first_run() {
    let person = Person::new();
    let cache = person
        .ensure("board-a", &RecordingClone::new(Answer::Refuse), 50 * GIB)
        .unwrap();
    assert_eq!(
        entries(&cache.dir),
        ["cargo", "pnpm-cache", "pnpm-home", "pnpm-store"]
    );
}

#[test]
fn the_cache_is_not_made_twice_and_what_a_run_added_stays() {
    let person = Person::new();
    let cloner = RecordingClone::new(Answer::Clone);
    let first = person.ensure("board-a", &cloner, 50 * GIB).unwrap();
    assert_eq!(first.made.len(), 4);
    let added = first.dir.join("pnpm-store/added-by-a-run");
    fs::write(&added, "mine").unwrap();
    let again = person.ensure("board-a", &cloner, 50 * GIB).unwrap();
    assert_eq!(again.dir, first.dir);
    assert!(again.made.is_empty(), "{:?}", again.made);
    assert_eq!(
        cloner.calls().len(),
        4,
        "one clone call for each folder, once"
    );
    assert_eq!(fs::read_to_string(&added).unwrap(), "mine");
}

#[test]
fn a_board_id_that_is_not_a_safe_token_makes_no_folder() {
    let person = Person::new();
    let cloner = RecordingClone::new(Answer::Clone);
    for board in ["../escape", "a/b", "", ".."] {
        let error = person.ensure(board, &cloner, 50 * GIB).unwrap_err();
        assert!(matches!(error, CacheError::Failed(_)), "{board:?}: {error}");
        assert!(cache_path(&person.data(), board).is_err(), "{board:?}");
    }
    assert!(!person.data().exists(), "nothing was made");
    assert!(cloner.calls().is_empty());
}

// ---- the start ------------------------------------------------------------------------------------------------------

#[test]
fn a_clone_is_one_call_for_each_of_the_four_caches_landing_where_the_table_says() {
    let person = Person::new();
    let cloner = RecordingClone::new(Answer::Clone);
    let cache = person.ensure("board-a", &cloner, 50 * GIB).unwrap();
    // A clone lands under a temporary name beside its folder, and is renamed into place.
    let want: Vec<(PathBuf, PathBuf)> = ROWS
        .iter()
        .map(|row| {
            (
                person.source(row.source),
                cache
                    .dir
                    .join(format!("{}.making", row.folder))
                    .join(row.clone_at),
            )
        })
        .collect();
    assert_eq!(cloner.calls(), want);
    assert!(cache.made.iter().all(|(_, start)| *start == Start::Cloned));
    for (row, (from, _)) in ROWS.iter().zip(&want) {
        let landed = cache.dir.join(row.folder).join(row.clone_at);
        assert_eq!(
            fs::read_to_string(landed.join(FROM_FILE)).unwrap(),
            from.to_str().unwrap()
        );
    }
}

#[test]
fn a_refused_clone_leaves_that_folder_empty_and_the_others_cloned() {
    let person = Person::new();
    let store = person.source(Source::PnpmStore);
    let cloner = RecordingClone::refusing_only(&store);
    let cache = person.ensure("board-a", &cloner, 50 * GIB).unwrap();
    let store_folder = cache.dir.join("pnpm-store");
    assert!(
        store_folder.is_dir(),
        "the folder is there for pnpm to fill"
    );
    assert!(
        entries(&store_folder).is_empty(),
        "{:?}",
        entries(&store_folder)
    );
    let started: BTreeMap<_, _> = cache.made.iter().cloned().collect();
    assert!(matches!(&started["pnpm-store"], Start::Empty(why) if why.contains("refused")));
    assert_eq!(started["pnpm-cache"], Start::Cloned);
    assert_eq!(started["cargo"], Start::Cloned);
    assert!(cache.dir.join("cargo/registry").join(FROM_FILE).is_file());
}

#[test]
fn a_cache_the_person_lacks_starts_empty_and_no_clone_is_tried() {
    let person = Person::new();
    fs::remove_dir_all(person.source(Source::CargoRegistry)).unwrap();
    fs::remove_dir_all(person.source(Source::PnpmEngine)).unwrap();
    let cloner = RecordingClone::new(Answer::Clone);
    let cache = person.ensure("board-a", &cloner, 50 * GIB).unwrap();
    assert_eq!(cloner.calls().len(), 2);
    assert!(entries(&cache.dir.join("cargo")).is_empty());
    assert!(entries(&cache.dir.join("pnpm-home")).is_empty());
    let started: BTreeMap<_, _> = cache.made.iter().cloned().collect();
    assert!(matches!(&started["cargo"], Start::Empty(why) if why.contains("there is no")));
}

#[test]
fn no_plain_copy_is_made_when_every_clone_is_refused() {
    let person = Person::new();
    let cache = person
        .ensure("board-a", &RecordingClone::new(Answer::Refuse), 50 * GIB)
        .unwrap();
    for row in ROWS {
        let folder = cache.dir.join(row.folder);
        assert!(
            entries(&folder).is_empty(),
            "{}: {:?}",
            row.folder,
            entries(&folder)
        );
    }
    // The person's own caches are as they were.
    for row in ROWS {
        assert_eq!(entries(&person.source(row.source)), ["entry"]);
    }
}

#[test]
fn a_real_clone_shares_the_files_and_leaves_the_persons_cache_alone() {
    let person = Person::new();
    let probe = person.root.join("probe-clone");
    if let Err(error) = collide_host::toolchain_cache::CloneTree::clone_tree(
        &SystemClone,
        &person.source(Source::PnpmStore),
        &probe,
    ) {
        eprintln!("skipped: this volume or platform cannot clone ({error})");
        return;
    }
    fs::remove_dir_all(&probe).unwrap();
    let free = Free(50 * GIB);
    let guard = DiskGuard::new(&free, Floor::from_gib(5));
    let home = person.home();
    let caches = PersonCaches {
        home: &home,
        env: &person.env,
    };
    let cache = ensure(&person.data(), "board-a", &caches, &SystemClone, &guard).unwrap();
    assert!(
        cache.made.iter().all(|(_, start)| *start == Start::Cloned),
        "{:?}",
        cache.made
    );
    let store = cache.dir.join("pnpm-store");
    assert_eq!(
        fs::read_to_string(store.join("entry")).unwrap(),
        "PnpmStore"
    );
    assert_eq!(
        fs::read_to_string(cache.dir.join("cargo/registry/entry")).unwrap(),
        "CargoRegistry"
    );
    fs::write(store.join("entry"), "changed by a run").unwrap();
    fs::write(store.join("added"), "new").unwrap();
    let source = person.source(Source::PnpmStore);
    assert_eq!(
        fs::read_to_string(source.join("entry")).unwrap(),
        "PnpmStore"
    );
    assert_eq!(entries(&source), ["entry"]);
}

// ---- where the person's caches are ---------------------------------------------------------------------------------

#[test]
fn the_persons_caches_are_at_the_tools_own_defaults_under_the_home() {
    let home = Path::new("/home/person");
    let env = BTreeMap::new();
    let person = PersonCaches { home, env: &env };
    assert_eq!(
        person.source(Source::CargoRegistry),
        home.join(".cargo/registry")
    );
    let (pnpm, cache) = if cfg!(target_os = "macos") {
        (home.join("Library/pnpm"), home.join("Library/Caches/pnpm"))
    } else {
        (home.join(".local/share/pnpm"), home.join(".cache/pnpm"))
    };
    assert_eq!(person.source(Source::PnpmStore), pnpm.join("store"));
    assert_eq!(
        person.source(Source::PnpmEngine),
        pnpm.join("package-manager-store")
    );
    assert_eq!(person.source(Source::PnpmMetadata), cache);
}

#[test]
fn a_variable_in_the_base_environment_names_the_cache_when_it_is_an_absolute_path() {
    let home = Path::new("/home/person");
    // A path with no drive is not absolute on Windows.
    let elsewhere = if cfg!(windows) {
        "C:/elsewhere"
    } else {
        "/elsewhere"
    };
    let under = |name: &str| format!("{elsewhere}/{name}");
    let env: BTreeMap<String, String> = [
        ("CARGO_HOME", under("cargo")),
        ("PNPM_HOME", under("pnpm")),
        ("npm_config_store_dir", under("old-store")),
        ("pnpm_config_cache_dir", "relative/ignored".to_string()),
    ]
    .iter()
    .map(|(name, value)| (name.to_string(), value.clone()))
    .collect();
    let person = PersonCaches { home, env: &env };
    assert_eq!(
        person.source(Source::CargoRegistry),
        PathBuf::from(under("cargo/registry"))
    );
    assert_eq!(
        person.source(Source::PnpmEngine),
        PathBuf::from(under("pnpm/package-manager-store"))
    );
    // pnpm 11 ignores `npm_config_store_dir` (`ts-0243-zv`, measured), so the store is the one under `PNPM_HOME`.
    assert_eq!(
        person.source(Source::PnpmStore),
        PathBuf::from(under("pnpm/store"))
    );
    assert_ne!(
        person.source(Source::PnpmMetadata),
        Path::new("relative/ignored")
    );
}

// ---- the disk floor -------------------------------------------------------------------------------------------------

#[test]
fn a_floor_above_the_free_space_pauses_before_anything_is_made_or_cloned() {
    let person = Person::new();
    let cloner = RecordingClone::new(Answer::Clone);
    let error = person.ensure("board-a", &cloner, 4 * GIB).unwrap_err();
    let CacheError::Disk(pause) = error else {
        panic!("not a pause: {error}");
    };
    assert_eq!(pause.before, Before::Cache);
    assert!(
        pause.queue_item().title.contains("toolchain cache"),
        "{}",
        pause.queue_item().title
    );
    assert!(
        cloner.calls().is_empty(),
        "no clone before the floor is read"
    );
    assert!(!person.data().exists(), "no folder was made");
}

#[test]
fn a_cache_that_is_there_needs_no_free_space() {
    let person = Person::new();
    let cloner = RecordingClone::new(Answer::Clone);
    person.ensure("board-a", &cloner, 50 * GIB).unwrap();
    let again = person
        .ensure("board-a", &cloner, 0)
        .expect("nothing to make");
    assert!(again.made.is_empty());
}

// ---- no half-made cache ---------------------------------------------------------------------------------------------

/// A clone that is stopped half way, as a daemon that stops mid-clone: it leaves part of the new folder and never
/// returns (the panic stands for the stop).
struct StoppedClone;

impl CloneTree for StoppedClone {
    fn clone_tree(&self, _from: &Path, to: &Path) -> io::Result<()> {
        fs::create_dir(to)?;
        fs::write(to.join("stale-partial-file"), "half a clone")?;
        panic!("the daemon stopped in the middle of the clone");
    }
}

#[test]
fn a_clone_stopped_before_the_rename_leaves_no_cache_folder_and_the_next_start_clones_again() {
    let person = Person::new();
    let home = person.home();
    let caches = PersonCaches {
        home: &home,
        env: &person.env,
    };
    let free = Free(50 * GIB);
    let guard = DiskGuard::new(&free, Floor::from_gib(5));
    let stopped = catch_unwind(AssertUnwindSafe(|| {
        ensure(&person.data(), "board-a", &caches, &StoppedClone, &guard)
    }));
    assert!(stopped.is_err(), "the clone was stopped");
    let dir = real(&person.data()).join(CACHES_DIR).join("board-a");
    for row in ROWS {
        assert!(
            !dir.join(row.folder).exists(),
            "{} would be kept as made",
            row.folder
        );
    }
    assert!(
        entries(&dir).iter().any(|name| name.ends_with(".making")),
        "the stop left its temporary folder: {:?}",
        entries(&dir)
    );
    assert!(
        pending(&person.data(), "board-a", &guard).unwrap(),
        "the cache is still to be made"
    );

    let cloner = RecordingClone::new(Answer::Clone);
    let cache = person.ensure("board-a", &cloner, 50 * GIB).unwrap();
    assert!(cache.made.iter().all(|(_, start)| *start == Start::Cloned));
    assert_eq!(cloner.calls().len(), 4, "it cloned again");
    assert_eq!(
        entries(&cache.dir),
        ["cargo", "pnpm-cache", "pnpm-home", "pnpm-store"],
        "no temporary folder is left"
    );
    for row in ROWS {
        let landed = cache.dir.join(row.folder).join(row.clone_at);
        assert!(landed.join(FROM_FILE).is_file(), "{}", landed.display());
        assert!(
            !landed.join("stale-partial-file").exists(),
            "{}",
            row.folder
        );
    }
}

#[test]
fn a_cache_is_pending_until_every_folder_is_made_and_pending_makes_nothing() {
    let person = Person::new();
    let free = Free(50 * GIB);
    let guard = DiskGuard::new(&free, Floor::from_gib(5));
    assert!(pending(&person.data(), "board-a", &guard).unwrap());
    assert!(!person.data().exists(), "reading it made nothing");
    person
        .ensure("board-a", &RecordingClone::new(Answer::Clone), 50 * GIB)
        .unwrap();
    assert!(!pending(&person.data(), "board-a", &guard).unwrap());
    let dir = real(&person.data()).join(CACHES_DIR).join("board-a");
    fs::remove_dir_all(dir.join("pnpm-cache")).unwrap();
    assert!(pending(&person.data(), "board-a", &guard).unwrap());
}

#[test]
fn a_pending_cache_under_the_floor_is_a_pause_and_one_that_is_there_needs_no_space() {
    let person = Person::new();
    let low = Free(GIB);
    let low_guard = DiskGuard::new(&low, Floor::from_gib(5));
    let error = pending(&person.data(), "board-a", &low_guard).unwrap_err();
    assert!(matches!(error, CacheError::Disk(_)), "{error}");
    assert!(!person.data().exists(), "no folder was made");
    person
        .ensure("board-a", &RecordingClone::new(Answer::Clone), 50 * GIB)
        .unwrap();
    assert!(!pending(&person.data(), "board-a", &low_guard).unwrap());
}

// ---- the table ------------------------------------------------------------------------------------------------------

#[test]
fn the_environment_names_the_four_toolchain_variables_each_in_the_cache() {
    let cache = Path::new("/data/toolchains/board-a");
    let env = environment(cache);
    let names: Vec<&str> = env.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        [
            "CARGO_HOME",
            "pnpm_config_store_dir",
            "pnpm_config_cache_dir",
            "PNPM_HOME"
        ]
    );
    for (name, value) in &env {
        assert!(
            Path::new(value).starts_with(cache) && Path::new(value) != cache,
            "{name}={value}"
        );
    }
}

#[test]
fn every_row_has_a_reason_and_no_two_rows_share_a_variable_or_a_folder() {
    for row in ROWS {
        assert!(row.reason.len() > 20, "{}", row.variable);
    }
    for row in LOCK_ROWS {
        assert!(row.reason.len() > 10, "{}", row.prefix);
    }
    let mut variables: Vec<&str> = ROWS.iter().map(|row| row.variable).collect();
    let mut folders: Vec<&str> = ROWS.iter().map(|row| row.folder).collect();
    variables.sort_unstable();
    variables.dedup();
    folders.sort_unstable();
    folders.dedup();
    assert_eq!(variables.len(), 4);
    assert_eq!(folders.len(), 4);
}

#[test]
fn pnpms_two_lock_folders_are_named_with_the_user_id_in_the_shared_temp_folder() {
    assert_eq!(
        lock_folders(501),
        [
            PathBuf::from("/tmp/pnpm-store-operation-locks-501"),
            PathBuf::from("/tmp/pnpm-dir-locks-501"),
        ]
    );
}

#[test]
fn a_lock_folder_that_is_a_link_is_refused_so_the_write_list_never_follows_it() {
    // The shared temp folder is anyone's to write: a link there could name a folder of the person's.
    let root = TempRoot::new();
    let tmp = root.join("tmp");
    let elsewhere = root.join("person/Documents");
    fs::create_dir_all(&tmp).unwrap();
    fs::create_dir_all(&elsewhere).unwrap();
    let link = tmp.join("pnpm-dir-locks-501");
    collide_host::os::fs::symlink(&elsewhere, &link).unwrap();
    let refused = real_lock_folder(&link).unwrap_err();
    assert!(refused.contains("is a link"), "{refused}");
}

#[test]
fn a_lock_folder_that_is_missing_or_a_real_folder_is_its_real_path() {
    let root = TempRoot::new();
    let tmp = root.join("tmp");
    fs::create_dir_all(tmp.join("pnpm-dir-locks-501")).unwrap();
    let real_tmp = collide_host::os::fs::canonicalize(&tmp).unwrap();
    assert_eq!(
        real_lock_folder(&tmp.join("pnpm-dir-locks-501")),
        Ok(real_tmp.join("pnpm-dir-locks-501"))
    );
    assert_eq!(
        real_lock_folder(&tmp.join("pnpm-store-operation-locks-501")),
        Ok(real_tmp.join("pnpm-store-operation-locks-501"))
    );
}

// ---- removal --------------------------------------------------------------------------------------------------------

#[test]
fn removal_deletes_the_boards_cache_by_its_exact_path_and_leaves_the_other_boards() {
    let person = Person::new();
    let cloner = RecordingClone::new(Answer::Clone);
    let one = person.ensure("board-a", &cloner, 50 * GIB).unwrap();
    let other = person.ensure("board-b", &cloner, 50 * GIB).unwrap();
    assert_eq!(remove(&person.data(), "board-a"), Ok(true));
    assert!(!one.dir.exists());
    assert!(other.dir.join("pnpm-store").join(FROM_FILE).is_file());
    assert_eq!(
        remove(&person.data(), "board-a"),
        Ok(false),
        "nothing left to delete"
    );
    assert_eq!(entries(&person.source(Source::PnpmStore)), ["entry"]);
}

#[test]
fn removal_refuses_a_board_id_that_could_name_another_folder() {
    let person = Person::new();
    let cloner = RecordingClone::new(Answer::Clone);
    let kept = person.ensure("board-a", &cloner, 50 * GIB).unwrap();
    assert!(remove(&person.data(), "..").is_err());
    assert!(remove(&person.data(), "board-a/..").is_err());
    assert!(kept.dir.exists());
}
