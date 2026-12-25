//! The sandbox plan the daemon builds for a run (ts-0249-zx; Stage 3e, "The snapshot's sandbox settings"): every
//! path is a real path, a folder that is not made yet gets the real form of its parent, the worktree's git folder
//! must be a linked one, and the board's extra write paths come from the person's own files only. Every folder here
//! is under a temp root (`/tmp/cdt-*`, reached through a link on macOS), and `HOME` is never read.

mod common;

use collide_core::guard_mode::GuardMode;
use collide_host::os::fs::symlink;
use collide_host::sandbox_plan::{PlanInputs, build, read_write_paths, real_path};
use common::TempRoot;
use std::fs;
use std::path::{Path, PathBuf};

fn real(path: &Path) -> PathBuf {
    collide_host::os::fs::canonicalize(path).unwrap()
}

/// A repository with a linked worktree under `root`, and the daemon's folders.
fn tree(root: &TempRoot) {
    for dir in [
        "home",
        "work",
        "main/.git/worktrees/work",
        "data/runs/r/tmp",
        "data/run",
        "data/workspaces",
    ] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
}

fn inputs<'a>(write_paths: &'a [String], paths: &'a Paths) -> PlanInputs<'a> {
    PlanInputs {
        mode: GuardMode::Contained,
        worktree: &paths.worktree,
        worktree_git_dir: &paths.git_dir,
        run_temp: &paths.temp,
        toolchain_cache: None,
        write_paths,
        hosts: &[],
        guard_hook: &paths.hook,
        daemon_socket: &paths.socket,
        home: &paths.home,
        data_dir: &paths.data,
        workspaces_dir: &paths.workspaces,
        run_dir: &paths.run,
        token_file: &paths.token,
    }
}

struct Paths {
    worktree: PathBuf,
    git_dir: PathBuf,
    temp: PathBuf,
    hook: PathBuf,
    socket: PathBuf,
    home: PathBuf,
    data: PathBuf,
    workspaces: PathBuf,
    run: PathBuf,
    token: PathBuf,
}

fn paths(root: &TempRoot) -> Paths {
    Paths {
        worktree: root.join("work"),
        git_dir: root.join("main/.git/worktrees/work"),
        temp: root.join("data/runs/r/tmp"),
        hook: root.join("bin/collide-guard"),
        socket: root.join("data/run/d.sock"),
        home: root.join("home"),
        data: root.join("data"),
        workspaces: root.join("data/workspaces"),
        run: root.join("data/runs/r"),
        token: root.join("data/run/token"),
    }
}

#[test]
fn a_worktree_under_a_temp_folder_reached_through_a_link_is_found_in_its_resolved_form() {
    let root = TempRoot::new();
    tree(&root);
    let given = paths(&root);
    let plan = build(&inputs(&[], &given)).unwrap();
    assert_eq!(plan.worktree, real(&root.join("work")));
    #[cfg(target_os = "macos")]
    assert!(
        plan.worktree.starts_with("/private/tmp"),
        "{:?}",
        plan.worktree
    );
    #[cfg(target_os = "macos")]
    assert_ne!(
        plan.worktree, given.worktree,
        "the temp root is reached through a link, so the real form differs"
    );
    assert_eq!(plan.git_dir, real(&root.join("main/.git")));
    assert_eq!(plan.worktree_name, "work");
    assert_eq!(plan.run_temp, real(&root.join("data/runs/r/tmp")));
    assert_eq!(plan.home, real(&root.join("home")));
    assert_eq!(plan.data_dir, real(&root.join("data")));
    assert_eq!(plan.workspaces_dir, real(&root.join("data/workspaces")));
    assert_eq!(plan.run_dir, real(&root.join("data/runs/r")));
}

#[test]
fn a_path_that_does_not_exist_yet_gets_the_real_form_of_the_part_that_does() {
    let root = TempRoot::new();
    tree(&root);
    let given = paths(&root);
    let plan = build(&inputs(&[], &given)).unwrap();
    assert_eq!(plan.guard_hook, real(root.path()).join("bin/collide-guard"));
    assert_eq!(
        plan.daemon_socket,
        real(&root.join("data/run")).join("d.sock")
    );
    assert_eq!(plan.token_file, real(&root.join("data/run")).join("token"));
}

#[test]
fn the_toolchain_cache_and_pnpms_lock_folders_are_real_paths_and_a_run_with_no_board_has_none() {
    let root = TempRoot::new();
    tree(&root);
    let given = paths(&root);
    assert_eq!(build(&inputs(&[], &given)).unwrap().toolchain, None);
    let cache = given.data.join("toolchains/board-a");
    let mut with = inputs(&[], &given);
    with.toolchain_cache = Some(&cache);
    let toolchain = build(&with).unwrap().toolchain.expect("a toolchain");
    assert_eq!(
        toolchain.cache,
        real(&given.data).join("toolchains/board-a")
    );
    let uid = collide_host::sysproc::daemon_uid();
    let tmp = real(Path::new("/tmp"));
    assert_eq!(
        toolchain.lock_folders,
        [
            tmp.join(format!("pnpm-store-operation-locks-{uid}")),
            tmp.join(format!("pnpm-dir-locks-{uid}")),
        ]
    );
}

#[test]
fn a_link_in_the_middle_of_a_path_is_followed() {
    let root = TempRoot::new();
    tree(&root);
    fs::create_dir_all(root.join("real-data/new")).unwrap();
    symlink(root.join("real-data"), root.join("link")).unwrap();
    let got = real_path(&root.join("link/new/not-yet/x")).unwrap();
    assert_eq!(got, real(&root.join("real-data/new")).join("not-yet/x"));
}

#[test]
#[cfg_attr(
    windows,
    ignore = "Windows takes `..` out of a path before it looks at a folder, so nothing is guessed"
)]
fn a_dot_dot_after_the_part_that_does_not_exist_is_not_resolved_by_guessing() {
    let root = TempRoot::new();
    assert!(real_path(&root.join("nope/..")).is_err());
}

#[test]
fn a_worktree_git_folder_that_is_not_a_linked_one_is_refused_naming_it() {
    let root = TempRoot::new();
    tree(&root);
    fs::create_dir_all(root.join("plain/.git")).unwrap();
    let mut given = paths(&root);
    given.git_dir = root.join("plain/.git");
    let error = build(&inputs(&[], &given)).unwrap_err();
    assert!(
        common::with_slashes(&error).contains("plain/.git"),
        "{error}"
    );
    assert!(error.contains("worktrees"), "{error}");
}

#[test]
fn an_extra_write_path_is_resolved_before_its_glob() {
    let root = TempRoot::new();
    tree(&root);
    let given = paths(&root);
    let entries = vec!["/tmp/cdt-**".to_string(), "/tmp/lk-**".to_string()];
    let plan = build(&inputs(&entries, &given)).unwrap();
    let tmp = real(Path::new("/tmp"));
    assert_eq!(
        plan.write_paths,
        [
            format!("{}/cdt-**", tmp.display()),
            format!("{}/lk-**", tmp.display())
        ]
    );
}

#[test]
fn an_extra_write_path_that_is_not_absolute_or_does_not_end_in_two_stars_is_refused_naming_it() {
    let root = TempRoot::new();
    tree(&root);
    let given = paths(&root);
    for entry in ["cdt-**", "/tmp/cdt-*", "/tmp/cdt-*/**", "/**"] {
        let entries = vec![entry.to_string()];
        let error = build(&inputs(&entries, &given)).unwrap_err();
        assert!(error.contains(entry), "{entry}: {error}");
        assert!(error.contains("run.write_paths"), "{entry}: {error}");
    }
}

// ---- reading the key from the person's files --------------------------------------------------------------------

fn user_file(root: &TempRoot, relative: &str, text: &str) -> PathBuf {
    let path = root.join("home/.config/collide").join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

#[test]
fn no_files_and_no_home_give_no_entries() {
    let root = TempRoot::new();
    fs::create_dir_all(root.join("home")).unwrap();
    assert!(
        read_write_paths(Some(&root.join("home")), None)
            .unwrap()
            .is_empty()
    );
    assert!(read_write_paths(None, Some("b1")).unwrap().is_empty());
}

#[test]
fn the_users_default_and_the_boards_list_are_read_together_each_entry_once() {
    let root = TempRoot::new();
    user_file(
        &root,
        "config.yaml",
        "run:\n  write_paths: [/tmp/cdt-**, /tmp/lk-**]\n",
    );
    user_file(
        &root,
        "boards/b1/config.yaml",
        "run:\n  write_paths: [/tmp/lk-**, /tmp/clp-**]\n",
    );
    let got = read_write_paths(Some(&root.join("home")), Some("b1")).unwrap();
    assert_eq!(got, ["/tmp/cdt-**", "/tmp/lk-**", "/tmp/clp-**"]);
}

#[test]
fn another_boards_file_is_not_read() {
    let root = TempRoot::new();
    user_file(
        &root,
        "boards/b2/config.yaml",
        "run:\n  write_paths: [/tmp/cdt-**]\n",
    );
    assert!(
        read_write_paths(Some(&root.join("home")), Some("b1"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_bad_entry_in_the_users_file_is_an_error_naming_the_file_the_key_and_the_entry() {
    let root = TempRoot::new();
    let path = user_file(
        &root,
        "config.yaml",
        "run:\n  write_paths: ['/tmp/cdt-*']\n",
    );
    let error = read_write_paths(Some(&root.join("home")), None).unwrap_err();
    let named = common::with_slashes(path.to_str().unwrap());
    assert!(common::with_slashes(&error).contains(&named), "{error}");
    assert!(error.contains("run.write_paths"), "{error}");
    assert!(error.contains("/tmp/cdt-*"), "{error}");
}

#[test]
fn a_board_id_that_is_not_a_safe_token_is_refused_and_no_file_is_read_for_it() {
    let root = TempRoot::new();
    fs::create_dir_all(root.join("home")).unwrap();
    let error = read_write_paths(Some(&root.join("home")), Some("../x")).unwrap_err();
    assert!(error.contains("../x"), "{error}");
}

#[test]
fn a_repos_file_is_never_read_for_the_key() {
    let root = TempRoot::new();
    fs::create_dir_all(root.join("home")).unwrap();
    fs::create_dir_all(root.join("repo/.collide")).unwrap();
    fs::write(
        root.join("repo/.collide/config.yaml"),
        "run:\n  write_paths: [/tmp/planted-**]\n",
    )
    .unwrap();
    assert!(
        read_write_paths(Some(&root.join("home")), Some("b1"))
            .unwrap()
            .is_empty()
    );
}
