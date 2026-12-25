//! A board's name and where it lives (ts-0191-nv; 0.2, After a restart, Boards and lines): a new board has a random
//! name that no earlier folder of the user's has, a linked worktree opens the board of its main checkout, a board whose
//! folder is gone is listed `missing`, and `board.locate` points it at the folder again without deleting anything. A
//! daemon runs in the test's own process over fixture repositories in a temp root, which is also the home. Every git
//! command clears its environment and reads no configuration of the user's. Nothing here touches the user's home, a
//! real daemon or `launchd`.
//!
//! The last tests are the time a board was last picked (ts-0218-sc), which `board.list` carries so that a window
//! opens on the board the person was on. A window sends `board.pick` for what it opens or picks; `board.open` itself
//! marks nothing, so the command line's opens do not move the window.

mod common;

use collide_core::owner::{
    BoardListParams, BoardListResult, BoardLocateParams, BoardLocateResult, BoardOpenParams,
    BoardOpenResult, BoardSummary, MissingReason, TrustState, code,
};
use collide_host::base_env::CaptureOptions;
use collide_host::board_lines::Lines;
use collide_host::daemon::{Daemon, DaemonOptions, DaemonPaths};
use collide_host::owner_client::{ClientError, OwnerClient};
use collide_host::store::Store;
use common::TempRoot;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

// ---- the fixtures -------------------------------------------------------------------------------------------------

fn fake_shell(root: &TempRoot) -> String {
    root.script("fake-shell", "#!/bin/sh\neval \"$4\"\n")
        .to_str()
        .unwrap()
        .to_string()
}

/// What git reads: the root of the test as home, and no configuration of the user's or the system's.
fn git_env(root: &TempRoot) -> Vec<(String, String)> {
    vec![
        (
            "HOME".to_string(),
            root.path().to_str().unwrap().to_string(),
        ),
        ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
        ("GIT_CONFIG_SYSTEM".to_string(), "/dev/null".to_string()),
        ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
    ]
}

fn start(root: &TempRoot) -> Daemon {
    start_with_git_env(root, git_env(root))
}

fn start_with_git_env(root: &TempRoot, git_env: Vec<(String, String)>) -> Daemon {
    let mut options = DaemonOptions::new(
        DaemonPaths::under(root.path()),
        fake_shell(root),
        Box::new(std::io::sink()),
    );
    options.process_tree = common::test_process_tree();
    options.capture = CaptureOptions {
        timeout: Duration::from_secs(10),
        cap_bytes: 1024 * 1024,
        fallback: BTreeMap::from([("PATH".to_string(), common::SYSTEM_PATH.to_string())]),
    };
    options.home = Some(root.path().to_str().unwrap().to_string());
    options.git_env = git_env;
    options.load_context = Some(common::config_fixture::plain_factory(root.path()));
    Daemon::start(options).expect("the daemon starts")
}

fn git(root: &TempRoot, dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", common::SYSTEM_PATH)
        .env("HOME", root.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("COLLIDE_DAEMON_ROOT", root.path())
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// A checkout named `name` below the root, on `main`, with one commit that holds `content`. Two repositories made with
/// the same content in the same second would share a root commit, so a test that needs two says so in the content.
fn checkout(root: &TempRoot, name: &str, content: &str) -> PathBuf {
    let dir = root.join(name);
    fs::create_dir_all(&dir).unwrap();
    git(root, &dir, &["init", "-q", "-b", "main"]);
    fs::write(dir.join("file.txt"), content).unwrap();
    git(root, &dir, &["add", "."]);
    git(root, &dir, &["commit", "-q", "-m", "start"]);
    collide_host::os::fs::canonicalize(dir).unwrap()
}

fn connect(daemon: &Daemon) -> OwnerClient {
    OwnerClient::connect(daemon.paths(), "identity-test").expect("the client connects")
}

fn call<P: Serialize, R: DeserializeOwned>(
    client: &mut OwnerClient,
    method: &str,
    params: &P,
) -> R {
    client
        .call(method, params, Some(Duration::from_secs(10)))
        .unwrap_or_else(|e| panic!("{method}: {e}"))
}

fn refused<P: Serialize>(client: &mut OwnerClient, method: &str, params: &P) -> (i64, String) {
    let answer: Result<Value, ClientError> =
        client.call(method, params, Some(Duration::from_secs(10)));
    match answer {
        Err(ClientError::Rpc(error)) => (error.code, error.message),
        other => panic!("{method} should be refused, and gave {other:?}"),
    }
}

fn open(client: &mut OwnerClient, folder: &Path) -> BoardOpenResult {
    call(
        client,
        "board.open",
        &BoardOpenParams {
            root: folder.to_str().unwrap().to_string(),
            init_git: false,
        },
    )
}

fn board_of(client: &mut OwnerClient, folder: &Path) -> BoardSummary {
    open(client, folder)
        .board
        .expect("the folder opens as a board")
}

fn list(client: &mut OwnerClient) -> Vec<BoardSummary> {
    call::<_, BoardListResult>(client, "board.list", &BoardListParams {}).boards
}

fn listed(client: &mut OwnerClient, board: &str) -> BoardSummary {
    list(client)
        .into_iter()
        .find(|each| each.id == board)
        .unwrap_or_else(|| panic!("{board} is not listed"))
}

fn locate_params(board: &str, path: &Path) -> BoardLocateParams {
    BoardLocateParams {
        board: board.to_string(),
        path: path.to_str().unwrap().to_string(),
    }
}

fn locate(client: &mut OwnerClient, board: &str, path: &Path) -> BoardLocateResult {
    call(client, "board.locate", &locate_params(board, path))
}

fn create_task(client: &mut OwnerClient, board: &str, prompt: &str) {
    let params = json!({
        "board": board,
        "source": "scratch",
        "apply": { "op": "create", "args": { "prompt": prompt } },
        "commit": false,
    });
    let _: Value = call(client, "task.apply", &params);
}

/// The title of the board's first scratch task, or `None` when it has none.
fn first_task(client: &mut OwnerClient, board: &str) -> Option<String> {
    let params = json!({ "board": board, "id": "scratch:1" });
    let answer: Value = call(client, "task.get", &params);
    answer["task"]["title"].as_str().map(str::to_string)
}

/// Lists the board's tasks, which starts its corpus, and gives how many there are once it has read them.
fn task_count(client: &mut OwnerClient, board: &str) -> usize {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let answer: Value = call(client, "task.list", &json!({ "board": board }));
        let tasks = answer["tasks"].as_array().map_or(0, Vec::len);
        if tasks > 0 || std::time::Instant::now() > deadline {
            return tasks;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn view_names(client: &mut OwnerClient, board: &str) -> Vec<String> {
    let answer: Value = call(client, "task.views", &json!({ "board": board }));
    answer["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["view"]["name"].as_str().unwrap().to_string())
        .collect()
}

fn pack_data(root: &TempRoot) -> PathBuf {
    DaemonPaths::under(root.path())
        .runs_dir
        .with_file_name("pack-data")
}

/// A board that was opened by an earlier build, as the store holds it: no record of its repository.
fn old_board(root: &TempRoot, folder: &Path) -> String {
    let store = Store::open(&DaemonPaths::under(root.path()).store_dir).unwrap();
    let id = store
        .open_board(folder.to_str().unwrap(), &|_| false)
        .unwrap();
    assert_eq!(store.root_commits(&id).unwrap(), None);
    id
}

fn stored(root: &TempRoot) -> Vec<collide_host::scratch_store::StoredBoard> {
    Store::open(&DaemonPaths::under(root.path()).store_dir)
        .unwrap()
        .boards()
        .unwrap()
}

// ---- the name ---------------------------------------------------------------------------------------------------

#[test]
fn a_new_board_is_named_with_six_random_letters_and_the_same_root_gives_the_same_name() {
    let root = TempRoot::new();
    let first = checkout(&root, "first", "one\n");
    let second = checkout(&root, "second", "two\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);

    let one = board_of(&mut client, &first).id;
    let two = board_of(&mut client, &second).id;
    let again = board_of(&mut client, &first).id;

    let letters = |id: &str| {
        id.strip_prefix("board-")
            .is_some_and(|rest| rest.len() == 6 && rest.chars().all(|c| c.is_ascii_lowercase()))
    };
    assert!(letters(&one) && letters(&two), "{one} {two}");
    assert_ne!(one, two);
    assert_eq!(again, one);
    daemon.stop();
}

#[test]
fn a_name_taken_in_the_store_or_on_disk_is_never_given_to_a_new_board() {
    let root = TempRoot::new();
    let store = Store::open(&root.join("store")).unwrap();
    let mut letters = ["aaaaaa", "aaaaaa", "bbbbbb", "cccccc"].into_iter();
    let mut next = || letters.next().unwrap().to_string();
    let on_disk = |name: &str| name == "bbbbbb" || name == "board-bbbbbb";

    let first = store
        .open_board_with("/one", &|_| false, &mut next)
        .unwrap();
    // `aaaaaa` is the store's, `bbbbbb` is a folder of an earlier store's views.
    let second = store.open_board_with("/two", &on_disk, &mut next).unwrap();

    assert_eq!(first, "board-aaaaaa");
    assert_eq!(second, "board-cccccc");
}

#[test]
fn a_board_folder_of_an_earlier_store_is_a_name_the_lines_say_is_taken() {
    let root = TempRoot::new();
    let home = root.path().to_path_buf();
    let lines = Lines::new(
        Some(home.clone()),
        common::config_fixture::plain_factory(root.path()),
        Vec::new(),
        Arc::new(Vec::new),
    );
    fs::create_dir_all(home.join(".config/collide/boards/board-abcdef")).unwrap();

    assert!(lines.board_folder_exists("board-abcdef"));
    assert!(!lines.board_folder_exists("board-ghijkl"));
}

#[test]
fn a_store_that_cannot_give_a_free_name_says_so_and_adds_no_board() {
    let root = TempRoot::new();
    let store = Store::open(&root.join("store")).unwrap();

    let error = store
        .open_board_with("/one", &|_| true, &mut || "zzzzzz".to_string())
        .unwrap_err()
        .to_string();

    assert!(error.contains("no free board name"), "{error}");
    assert!(store.boards().unwrap().is_empty());
}

// ---- a linked worktree --------------------------------------------------------------------------------------------

fn worktree(root: &TempRoot, main: &Path, name: &str, branch: &str) -> PathBuf {
    let dir = root.join(name);
    git(
        root,
        main,
        &["worktree", "add", "-q", "-b", branch, dir.to_str().unwrap()],
    );
    collide_host::os::fs::canonicalize(dir).unwrap()
}

#[test]
fn a_linked_worktree_opens_the_board_of_the_main_checkout_with_itself_as_a_line() {
    let root = TempRoot::new();
    let main = checkout(&root, "main-checkout", "main\n");
    let linked = worktree(&root, &main, "linked", "feature");
    let daemon = start(&root);
    let mut client = connect(&daemon);

    let board = board_of(&mut client, &linked);

    assert_eq!(board.root, main.to_str().unwrap());
    let lines: Vec<(&str, &str)> = board
        .lines
        .iter()
        .map(|line| (line.ref_name.as_str(), line.root.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            ("main", main.to_str().unwrap()),
            ("feature", linked.to_str().unwrap())
        ]
    );
    daemon.stop();
}

#[test]
fn opening_the_main_checkout_after_its_worktree_finds_the_same_board() {
    let root = TempRoot::new();
    let main = checkout(&root, "main-checkout", "main\n");
    let linked = worktree(&root, &main, "linked", "feature");
    let daemon = start(&root);
    let mut client = connect(&daemon);

    let from_worktree = board_of(&mut client, &linked).id;
    let from_main = board_of(&mut client, &main);

    assert_eq!(from_main.id, from_worktree);
    assert_eq!(list(&mut client).len(), 1);
    // Asked for from the main checkout, the board has the one line it is: the main checkout's.
    assert_eq!(from_main.lines.len(), 1);
    daemon.stop();
}

#[test]
fn opening_the_worktree_after_the_main_checkout_finds_the_same_board() {
    let root = TempRoot::new();
    let main = checkout(&root, "main-checkout", "main\n");
    let linked = worktree(&root, &main, "linked", "feature");
    let daemon = start(&root);
    let mut client = connect(&daemon);

    let from_main = board_of(&mut client, &main).id;
    let from_worktree = board_of(&mut client, &linked);

    assert_eq!(from_worktree.id, from_main);
    assert_eq!(from_worktree.root, main.to_str().unwrap());
    assert_eq!(from_worktree.lines.len(), 2);
    daemon.stop();
}

#[test]
fn a_board_that_has_a_worktree_as_its_root_is_left_as_it_is_and_the_main_checkout_is_another_board()
{
    let root = TempRoot::new();
    let main = checkout(&root, "main-checkout", "main\n");
    let linked = worktree(&root, &main, "linked", "feature");
    // An earlier build rooted a board at the worktree.
    let old = old_board(&root, &linked);
    let daemon = start(&root);
    let mut client = connect(&daemon);

    let found = listed(&mut client, &old);
    let main_board = board_of(&mut client, &main);

    assert_eq!(found.root, linked.to_str().unwrap());
    assert_ne!(main_board.id, old);
    daemon.stop();
}

// ---- a missing board ----------------------------------------------------------------------------------------------

#[test]
fn a_board_whose_folder_moved_is_listed_missing_and_nothing_is_deleted() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);
    assert!(!board.missing);
    create_task(&mut client, &board.id, "Outlives the folder");
    let data = pack_data(&root).join(&board.id).join("some-pack");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("state.json"), "{}").unwrap();

    let moved = root.join("moved");
    fs::rename(&repo, &moved).unwrap();
    let found = listed(&mut client, &board.id);

    assert!(found.missing);
    assert_eq!(found.root, repo.to_str().unwrap());
    assert!(found.lines.is_empty());
    assert_eq!(
        first_task(&mut client, &board.id).as_deref(),
        Some("Outlives the folder")
    );
    assert!(data.join("state.json").exists());
    assert!(moved.is_dir());
    daemon.stop();
}

#[test]
fn a_board_with_its_folder_is_not_missing() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);

    assert!(!listed(&mut client, &board.id).missing);
    daemon.stop();
}

// ---- a folder that is no longer the board's checkout (ts-0221-pp) -------------------------------------------------

/// The folder of a board moved away and made again with only a `Library` folder in it, as the owner's check found it.
fn moved_and_made_again(root: &TempRoot, repo: &Path) -> PathBuf {
    let moved = root.join("moved");
    fs::rename(repo, &moved).unwrap();
    fs::create_dir_all(repo.join("Library")).unwrap();
    collide_host::os::fs::canonicalize(moved).unwrap()
}

#[test]
fn a_board_whose_folder_is_gone_says_so_with_the_reason_gone() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);
    fs::rename(&repo, root.join("moved")).unwrap();

    let found = listed(&mut client, &board.id);

    assert!(found.missing);
    assert_eq!(found.missing_reason, Some(MissingReason::Gone));
    daemon.stop();
}

#[test]
fn a_board_whose_folder_is_there_and_is_its_checkout_has_no_reason() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);

    let found = listed(&mut client, &board.id);

    assert!(!found.missing);
    assert_eq!(found.missing_reason, None);
    assert!(!found.lines.is_empty());
    daemon.stop();
}

#[test]
fn a_folder_made_again_with_no_checkout_in_it_is_missing_because_it_is_not_a_checkout_and_locate_finds_the_board()
 {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);
    create_task(&mut client, &board.id, "Outlives the move");
    let moved = moved_and_made_again(&root, &repo);

    let found = listed(&mut client, &board.id);

    assert!(found.missing);
    assert_eq!(found.missing_reason, Some(MissingReason::NotACheckout));
    assert!(found.lines.is_empty());
    assert_eq!(found.root, repo.to_str().unwrap());
    let located = locate(&mut client, &board.id, &moved);
    assert_eq!(located.board.id, board.id);
    let again = listed(&mut client, &board.id);
    assert!(!again.missing);
    assert_eq!(again.missing_reason, None);
    assert_eq!(
        first_task(&mut client, &board.id).as_deref(),
        Some("Outlives the move")
    );
    daemon.stop();
}

#[test]
fn another_repository_in_the_folder_is_missing_because_it_is_another_repository_and_has_no_line() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);
    let moved = root.join("moved");
    fs::rename(&repo, &moved).unwrap();
    let moved = collide_host::os::fs::canonicalize(moved).unwrap();
    checkout(&root, "repo", "something else entirely\n");

    let found = listed(&mut client, &board.id);

    assert!(found.missing);
    assert_eq!(found.missing_reason, Some(MissingReason::OtherRepository));
    assert!(found.lines.is_empty());
    // Nothing was deleted or replaced: the board still has its record, and locate points it at its own repository.
    let located = locate(&mut client, &board.id, &moved);
    assert_eq!(located.board.id, board.id);
    assert!(!listed(&mut client, &board.id).missing);
    daemon.stop();
}

#[test]
fn a_folder_made_again_inside_another_checkout_is_not_a_checkout_and_its_commits_are_not_recorded()
{
    let root = TempRoot::new();
    let outer = checkout(&root, "outer", "the outer repository\n");
    let inner = checkout(&root, "outer/inner", "the board's repository\n");
    let unrecorded_folder = checkout(&root, "outer/old", "an older board\n");
    let unrecorded = old_board(&root, &unrecorded_folder);
    let first = start(&root);
    let recorded = board_of(&mut connect(&first), &inner).id;
    first.stop();
    fs::rename(&inner, root.join("moved-inner")).unwrap();
    fs::rename(&unrecorded_folder, root.join("moved-old")).unwrap();
    fs::create_dir_all(&inner).unwrap();
    fs::create_dir_all(&unrecorded_folder).unwrap();
    assert!(outer.join("inner").is_dir());
    let daemon = start(&root);
    let mut client = connect(&daemon);

    let recorded_found = listed(&mut client, &recorded);
    let unrecorded_found = listed(&mut client, &unrecorded);
    daemon.stop();

    assert_eq!(
        recorded_found.missing_reason,
        Some(MissingReason::NotACheckout)
    );
    assert_eq!(
        unrecorded_found.missing_reason,
        Some(MissingReason::NotACheckout)
    );
    let store = Store::open(&DaemonPaths::under(root.path()).store_dir).unwrap();
    assert_eq!(store.root_commits(&unrecorded).unwrap(), None);
}

#[test]
fn a_board_with_no_record_of_its_repository_is_never_another_repository() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let id = old_board(&root, &repo);
    fs::rename(&repo, root.join("moved")).unwrap();
    checkout(&root, "repo", "something else entirely\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);

    let found = listed(&mut client, &id);

    assert!(!found.missing);
    assert_eq!(found.missing_reason, None);
    daemon.stop();
}

#[test]
fn a_board_with_no_record_is_still_missing_when_its_folder_is_gone_or_is_not_a_checkout() {
    let root = TempRoot::new();
    let gone = checkout(&root, "gone", "one\n");
    let plain = checkout(&root, "plain", "two\n");
    let gone_id = old_board(&root, &gone);
    let plain_id = old_board(&root, &plain);
    fs::remove_dir_all(&gone).unwrap();
    moved_and_made_again(&root, &plain);
    let daemon = start(&root);
    let mut client = connect(&daemon);

    let gone_found = listed(&mut client, &gone_id);
    let plain_found = listed(&mut client, &plain_id);

    assert_eq!(gone_found.missing_reason, Some(MissingReason::Gone));
    assert_eq!(
        plain_found.missing_reason,
        Some(MissingReason::NotACheckout)
    );
    daemon.stop();
}

#[test]
fn a_repository_with_no_commit_yet_in_the_folder_is_not_marked_another_repository() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);
    fs::rename(&repo, root.join("moved")).unwrap();
    fs::create_dir_all(&repo).unwrap();
    git(&root, &repo, &["init", "-q", "-b", "main"]);

    let found = listed(&mut client, &board.id);

    assert!(!found.missing);
    assert_eq!(found.missing_reason, None);
    daemon.stop();
}

#[test]
#[cfg_attr(
    windows,
    ignore = "Windows also looks for git on the PATH of the process that starts it"
)]
fn with_no_git_on_the_path_a_folder_that_is_there_is_not_marked_missing() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let id = {
        let daemon = start(&root);
        let mut client = connect(&daemon);
        let id = board_of(&mut client, &repo).id;
        drop(client);
        daemon.stop();
        id
    };
    moved_and_made_again(&root, &repo);
    let empty_path = root.join("no-tools");
    fs::create_dir_all(&empty_path).unwrap();
    let mut env = git_env(&root);
    env.push(("PATH".to_string(), empty_path.to_str().unwrap().to_string()));
    let daemon = start_with_git_env(&root, env);
    let mut client = connect(&daemon);

    let found = listed(&mut client, &id);

    assert!(!found.missing, "a passing fault offers no Locate");
    assert_eq!(found.missing_reason, None);
    daemon.stop();
}

#[test]
fn with_no_git_on_the_path_a_folder_that_is_gone_is_still_gone() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let id = {
        let daemon = start(&root);
        let mut client = connect(&daemon);
        let id = board_of(&mut client, &repo).id;
        drop(client);
        daemon.stop();
        id
    };
    fs::rename(&repo, root.join("moved")).unwrap();
    let empty_path = root.join("no-tools");
    fs::create_dir_all(&empty_path).unwrap();
    let mut env = git_env(&root);
    env.push(("PATH".to_string(), empty_path.to_str().unwrap().to_string()));
    let daemon = start_with_git_env(&root, env);
    let mut client = connect(&daemon);

    assert_eq!(
        listed(&mut client, &id).missing_reason,
        Some(MissingReason::Gone)
    );
    daemon.stop();
}

// ---- locate -------------------------------------------------------------------------------------------------------

#[test]
#[cfg_attr(
    windows,
    ignore = "Windows does not move a folder that a program works in"
)]
fn locate_keeps_the_name_the_tasks_the_trust_the_views_and_the_pack_data() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);
    create_task(&mut client, &board.id, "Keep me");
    // The board's corpus is running at the old root.
    assert_eq!(task_count(&mut client, &board.id), 1);
    let hash = match &board.lines[0].trust {
        TrustState::Untrusted { hash } | TrustState::Trusted { hash } => hash.clone(),
    };
    let _: Value = call(
        &mut client,
        "board.trust",
        &json!({ "board": board.id, "line": "main", "hash": hash }),
    );
    let view = json!({ "name": "mine", "where": "true" });
    let _: Value = call(
        &mut client,
        "task.save_view",
        &json!({ "board": board.id, "view": view, "target": "personal" }),
    );
    let data = pack_data(&root).join(&board.id).join("some-pack");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("state.json"), "{}").unwrap();
    let moved = root.join("moved");
    fs::rename(&repo, &moved).unwrap();
    let moved = collide_host::os::fs::canonicalize(moved).unwrap();
    assert!(listed(&mut client, &board.id).missing);

    let located = locate(&mut client, &board.id, &moved);

    assert_eq!(located.note, None);
    assert_eq!(located.board.id, board.id);
    assert_eq!(located.board.root, moved.to_str().unwrap());
    assert!(!located.board.missing);
    assert!(matches!(
        located.board.lines[0].trust,
        TrustState::Trusted { .. }
    ));
    let again = listed(&mut client, &board.id);
    assert!(!again.missing);
    assert_eq!(again.root, moved.to_str().unwrap());
    assert!(matches!(again.lines[0].trust, TrustState::Trusted { .. }));
    assert_eq!(
        first_task(&mut client, &board.id).as_deref(),
        Some("Keep me")
    );
    assert!(view_names(&mut client, &board.id).contains(&"mine".to_string()));
    assert!(data.join("state.json").exists());
    // The corpus was started again at the new root, and lists the same task.
    assert_eq!(task_count(&mut client, &board.id), 1);
    // Opening the new folder finds the same board, so no second one was made.
    assert_eq!(board_of(&mut client, &moved).id, board.id);
    assert_eq!(list(&mut client).len(), 1);
    daemon.stop();
}

#[test]
fn locate_survives_a_daemon_restart() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let moved = root.join("moved");
    let board = {
        let daemon = start(&root);
        let mut client = connect(&daemon);
        let board = board_of(&mut client, &repo);
        fs::rename(&repo, &moved).unwrap();
        let moved = collide_host::os::fs::canonicalize(&moved).unwrap();
        locate(&mut client, &board.id, &moved);
        drop(client);
        daemon.stop();
        board
    };

    let daemon = start(&root);
    let mut client = connect(&daemon);
    let found = listed(&mut client, &board.id);

    assert_eq!(
        found.root,
        collide_host::os::fs::canonicalize(&moved)
            .unwrap()
            .to_str()
            .unwrap()
    );
    assert!(!found.missing);
    daemon.stop();
}

#[test]
fn locate_refuses_a_different_repository_with_the_reason_and_the_board_stays_missing() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let other = checkout(&root, "other", "something else entirely\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);
    create_task(&mut client, &board.id, "Stays");
    fs::rename(&repo, root.join("moved")).unwrap();

    let (error, message) = refused(
        &mut client,
        "board.locate",
        &locate_params(&board.id, &other),
    );

    assert_eq!(error, code::CONFLICT);
    assert!(message.contains("different repository"), "{message}");
    let found = listed(&mut client, &board.id);
    assert!(found.missing);
    assert_eq!(found.root, repo.to_str().unwrap());
    assert_eq!(first_task(&mut client, &board.id).as_deref(), Some("Stays"));
    assert!(other.is_dir() && root.join("moved").is_dir());
    daemon.stop();
}

#[test]
fn locate_refuses_a_folder_that_is_another_boards_root() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let first = board_of(&mut client, &repo);
    let moved = root.join("moved");
    fs::rename(&repo, &moved).unwrap();
    let moved = collide_host::os::fs::canonicalize(moved).unwrap();
    let second = board_of(&mut client, &moved);
    assert_ne!(first.id, second.id);

    let (error, message) = refused(
        &mut client,
        "board.locate",
        &locate_params(&first.id, &moved),
    );

    assert_eq!(error, code::CONFLICT);
    assert!(message.contains(&second.id), "{message}");
    assert!(listed(&mut client, &first.id).missing);
    daemon.stop();
}

#[test]
fn locate_refuses_a_folder_that_is_not_a_checkout_and_a_board_the_daemon_does_not_have() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let plain = root.join("plain");
    fs::create_dir_all(&plain).unwrap();
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);

    let (not_checkout, _) = refused(
        &mut client,
        "board.locate",
        &locate_params(&board.id, &plain),
    );
    let (no_board, _) = refused(
        &mut client,
        "board.locate",
        &locate_params("board-nope", &repo),
    );
    let (relative, _) = refused(
        &mut client,
        "board.locate",
        &json!({ "board": board.id, "path": "relative/path" }),
    );

    assert_eq!(not_checkout, code::INVALID_PARAMS);
    assert_eq!(no_board, code::NOT_FOUND);
    assert_eq!(relative, code::INVALID_PARAMS);
    daemon.stop();
}

#[test]
fn locate_to_a_folder_inside_the_moved_checkout_roots_the_board_at_its_top_level() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);
    let moved = root.join("moved");
    fs::rename(&repo, &moved).unwrap();
    let moved = collide_host::os::fs::canonicalize(moved).unwrap();
    fs::create_dir_all(moved.join("sub")).unwrap();

    let located = locate(&mut client, &board.id, &moved.join("sub"));

    assert_eq!(located.board.root, moved.to_str().unwrap());
    daemon.stop();
}

#[test]
fn a_board_with_no_record_of_its_repository_is_located_with_a_note_that_the_check_could_not_run() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let moved = root.join("moved");
    fs::rename(&repo, &moved).unwrap();
    let moved = collide_host::os::fs::canonicalize(moved).unwrap();
    // The board was opened by a build before records were kept, and its folder is gone before the daemon sees it.
    let id = old_board(&root, &repo);
    let daemon = start(&root);
    let mut client = connect(&daemon);
    assert!(listed(&mut client, &id).missing);

    let located = locate(&mut client, &id, &moved);

    let note = located.note.expect("a note says the check could not run");
    assert!(note.contains("no record"), "{note}");
    assert_eq!(located.board.root, moved.to_str().unwrap());
    // The new folder's commits are recorded now, so the next locate is checked.
    assert!(stored(&root)[0].root_commits.is_some());
    daemon.stop();
}

#[test]
fn a_board_whose_folder_is_there_gets_its_record_when_it_is_listed() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let id = old_board(&root, &repo);
    let daemon = start(&root);
    let mut client = connect(&daemon);

    assert!(!listed(&mut client, &id).missing);

    let expected = git(&root, &repo, &["rev-list", "--max-parents=0", "HEAD"]);
    assert_eq!(stored(&root)[0].root_commits, Some(vec![expected]));
    daemon.stop();
}

#[test]
fn the_record_of_a_repository_with_two_root_commits_is_both_and_sharing_one_is_the_same_repository()
{
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    // Merged histories: a second root commit joined in.
    git(&root, &repo, &["checkout", "-q", "--orphan", "other"]);
    fs::write(repo.join("other.txt"), "other\n").unwrap();
    git(&root, &repo, &["add", "."]);
    git(&root, &repo, &["commit", "-q", "-m", "second root"]);
    git(&root, &repo, &["checkout", "-q", "main"]);
    git(
        &root,
        &repo,
        &[
            "merge",
            "-q",
            "--allow-unrelated-histories",
            "-m",
            "join",
            "other",
        ],
    );
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);
    assert_eq!(
        stored(&root)[0].root_commits.as_ref().map(Vec::len),
        Some(2)
    );
    // The moved checkout is on the branch that has only the second root commit: it shares one, so it is the same.
    let moved = root.join("moved");
    fs::rename(&repo, &moved).unwrap();
    let moved = collide_host::os::fs::canonicalize(moved).unwrap();
    git(&root, &moved, &["checkout", "-q", "other"]);

    let located = locate(&mut client, &board.id, &moved);

    assert_eq!(located.note, None);
    daemon.stop();
}

#[test]
fn a_repository_with_no_commit_records_nothing_and_is_not_taken_as_the_same_repository() {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let empty = root.join("empty");
    fs::create_dir_all(&empty).unwrap();
    git(&root, &empty, &["init", "-q", "-b", "main"]);
    let empty = collide_host::os::fs::canonicalize(empty).unwrap();
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo);

    let (error, message) = refused(
        &mut client,
        "board.locate",
        &locate_params(&board.id, &empty),
    );
    let nothing = board_of(&mut client, &empty);

    assert_eq!(error, code::CONFLICT);
    assert!(message.contains("no commit yet"), "{message}");
    assert!(nothing.lines.is_empty());
    let records: Vec<_> = stored(&root)
        .into_iter()
        .map(|b| b.root_commits.is_some())
        .collect();
    assert_eq!(records, [true, false]);
    daemon.stop();
}

// ---- the board last opened or picked (ts-0218-sc) -----------------------------------------------------------------

fn pick(client: &mut OwnerClient, board: &str) {
    let _: Value = call(client, "board.pick", &json!({ "board": board }));
}

/// The listed boards' times, in the order `board.list` gives them.
fn times(client: &mut OwnerClient) -> Vec<(String, Option<u64>)> {
    list(client)
        .into_iter()
        .map(|b| (b.id, b.last_opened_ms))
        .collect()
}

/// The id of the board with the greatest time, or `None` when no listed board has one.
fn last_opened(client: &mut OwnerClient) -> Option<String> {
    times(client)
        .into_iter()
        .filter(|(_, ms)| ms.is_some())
        .max_by_key(|(_, ms)| *ms)
        .map(|(id, _)| id)
}

#[test]
fn opening_a_board_marks_nothing_and_a_pick_marks_it_and_the_list_keeps_its_order() {
    let root = TempRoot::new();
    let first = checkout(&root, "first", "one\n");
    let second = checkout(&root, "second", "two\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);

    let one = board_of(&mut client, &first).id;
    let two = board_of(&mut client, &second).id;
    let after_opens = times(&mut client);
    let ids: Vec<&str> = after_opens.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, [one.as_str(), two.as_str()], "listed as first opened");
    assert!(
        after_opens.iter().all(|(_, ms)| ms.is_none()),
        "an open marks nothing: {after_opens:?}"
    );

    pick(&mut client, &two);
    assert_eq!(last_opened(&mut client), Some(two.clone()));
    pick(&mut client, &one);
    assert_eq!(last_opened(&mut client), Some(one.clone()), "picked again");
    let ids: Vec<String> = times(&mut client).into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, [one, two], "the order is unchanged");
    daemon.stop();
}

#[test]
fn a_board_open_with_no_pick_leaves_the_latest_board_as_it_was() {
    let root = TempRoot::new();
    let first = checkout(&root, "first", "one\n");
    let second = checkout(&root, "second", "two\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let one = board_of(&mut client, &first).id;
    pick(&mut client, &one);
    let before = times(&mut client);

    // What the command line does in a repository: a plain `board.open`, never a pick.
    let two = board_of(&mut client, &second);
    let again = board_of(&mut client, &first);
    daemon_has_no_new_time(&mut client, &before);

    assert_eq!(last_opened(&mut client), Some(one.clone()));
    assert_eq!(
        two.last_opened_ms, None,
        "a board opened only here has none"
    );
    assert_eq!(
        again.last_opened_ms,
        listed(&mut client, &one).last_opened_ms,
        "an open result carries the time the list does"
    );
    daemon.stop();
}

/// The listed times are those of `before`, plus no time on the boards opened since.
fn daemon_has_no_new_time(client: &mut OwnerClient, before: &[(String, Option<u64>)]) {
    let now = times(client);
    for (id, ms) in before {
        assert!(
            now.contains(&(id.clone(), *ms)),
            "{id} kept {ms:?}: {now:?}"
        );
    }
    let known: Vec<&String> = before.iter().map(|(id, _)| id).collect();
    for (id, ms) in &now {
        assert!(known.contains(&id) || ms.is_none(), "{id} got {ms:?}");
    }
}

#[test]
fn a_pick_marks_the_board_and_a_restarted_daemon_still_has_it() {
    let root = TempRoot::new();
    let first = checkout(&root, "first", "one\n");
    let second = checkout(&root, "second", "two\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let one = board_of(&mut client, &first).id;
    let two = board_of(&mut client, &second).id;
    pick(&mut client, &two);
    assert_eq!(last_opened(&mut client), Some(two.clone()));

    pick(&mut client, &one);

    assert_eq!(last_opened(&mut client), Some(one.clone()));
    daemon.stop();
    let daemon = start(&root);
    let mut client = connect(&daemon);
    assert_eq!(last_opened(&mut client), Some(one), "after a restart");
    daemon.stop();
}

#[test]
fn a_pick_of_a_board_the_daemon_does_not_have_is_refused_and_marks_nothing() {
    let root = TempRoot::new();
    let first = checkout(&root, "first", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let one = board_of(&mut client, &first).id;
    let before = times(&mut client);

    let (error, message) = refused(&mut client, "board.pick", &json!({ "board": "board-nope" }));

    assert_eq!(error, code::NOT_FOUND);
    assert!(message.contains("board-nope"), "{message}");
    assert_eq!(times(&mut client), before, "{one} is as it was");
    daemon.stop();
}

#[test]
fn a_store_from_before_lists_no_times_and_the_first_pick_marks_one() {
    let root = TempRoot::new();
    let first = checkout(&root, "first", "one\n");
    let second = checkout(&root, "second", "two\n");
    let one = old_board(&root, &first);
    let two = old_board(&root, &second);
    let daemon = start(&root);
    let mut client = connect(&daemon);

    assert_eq!(
        times(&mut client),
        [(one.clone(), None), (two.clone(), None)]
    );
    assert_eq!(last_opened(&mut client), None);
    board_of(&mut client, &first);
    assert_eq!(last_opened(&mut client), None, "an open marks none");
    pick(&mut client, &two);
    assert_eq!(last_opened(&mut client), Some(two), "a pick marks one");
    daemon.stop();
}

#[test]
fn a_board_whose_folder_is_gone_keeps_its_time_in_the_list() {
    let root = TempRoot::new();
    let first = checkout(&root, "first", "one\n");
    let second = checkout(&root, "second", "two\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let one = board_of(&mut client, &first).id;
    board_of(&mut client, &second);
    fs::rename(&first, root.join("moved")).unwrap();

    pick(&mut client, &one);

    assert!(listed(&mut client, &one).missing);
    assert_eq!(last_opened(&mut client), Some(one));
    daemon.stop();
}
