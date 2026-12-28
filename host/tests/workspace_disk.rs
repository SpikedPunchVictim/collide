//! `workspace.disk` and `workspace.clear` (ts-0560-cc): a board's toolchain cache and the folders of its runs that are
//! over, listed with their sizes and cleared. A live run and a run whose work is neither merged nor discarded are
//! refused, and nothing of theirs is deleted. A daemon runs in the test's own process over a fixture repository in a
//! temp root, which is also the home. Nothing here touches the user's home, a real daemon or `launchd`.

mod common;

use collide_core::change::{Actor, ActorKind};
use collide_core::events::{EventBody, StepKind, StepResult};
use collide_core::non_empty::NonEmpty;
use collide_core::owner::{
    BoardOpenParams, BoardOpenResult, BoardSummary, WorkspaceClearResult, WorkspaceDiskResult,
};
use collide_core::state::RunState;
use collide_host::base_env::CaptureOptions;
use collide_host::daemon::{Daemon, DaemonOptions, DaemonPaths};
use collide_host::disk::{DiskGuard, Floor, SystemFreeSpace};
use collide_host::owner_client::OwnerClient;
use collide_host::run_store::RunLaunch;
use collide_host::toolchain_cache;
use common::TempRoot;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn start(root: &TempRoot) -> Daemon {
    let shell = root
        .script("fake-shell", "#!/bin/sh\neval \"$4\"\n")
        .to_str()
        .unwrap()
        .to_string();
    let mut options = DaemonOptions::new(
        DaemonPaths::under(root.path()),
        shell,
        Box::new(std::io::sink()),
    );
    options.process_tree = common::test_process_tree();
    options.capture = CaptureOptions {
        timeout: Duration::from_secs(10),
        cap_bytes: 1024 * 1024,
        fallback: BTreeMap::from([("PATH".to_string(), common::SYSTEM_PATH.to_string())]),
    };
    options.home = Some(root.path().to_str().unwrap().to_string());
    options.git_env = vec![
        (
            "HOME".to_string(),
            root.path().to_str().unwrap().to_string(),
        ),
        ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
        ("GIT_CONFIG_SYSTEM".to_string(), "/dev/null".to_string()),
        ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
    ];
    options.load_context = Some(common::config_fixture::plain_factory(root.path()));
    Daemon::start(options).expect("the daemon starts")
}

fn git(root: &TempRoot, dir: &Path, args: &[&str]) {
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
}

/// A checkout named `name` below the root, on `main`, with one commit that holds `content`.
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
    OwnerClient::connect(daemon.paths(), "disk-test").expect("the client connects")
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

fn board_of(client: &mut OwnerClient, folder: &Path) -> BoardSummary {
    let opened: BoardOpenResult = call(
        client,
        "board.open",
        &BoardOpenParams {
            root: folder.to_str().unwrap().to_string(),
            init_git: false,
        },
    );
    opened.board.expect("the folder opens as a board")
}

/// Records one `run.transition` through the daemon's door for events, and links the run to a board.
fn run_on(daemon: &Daemon, run: &str, board: &str, to: RunState) {
    let actor = Actor {
        kind: ActorKind::Workflow,
        run: Some(run.to_string()),
        phase: None,
    };
    daemon
        .phases()
        .append_event(
            actor,
            EventBody::RunTransition {
                run: run.to_string(),
                from: None,
                to,
            },
        )
        .unwrap();
    let launch = RunLaunch {
        board: Some(board.to_string()),
        tasks: Vec::new(),
        line: "main".to_string(),
        workflow: "collide/quick".to_string(),
    };
    assert!(daemon.store().set_run_launch(run, &launch).unwrap());
}

fn ended() -> RunState {
    RunState::Ended {
        outcome: NonEmpty::new("done").unwrap(),
    }
}

/// Records that the work of `run` was merged or thrown away.
fn settle(daemon: &Daemon, run: &str, kind: StepKind) {
    let actor = Actor {
        kind: ActorKind::Workflow,
        run: Some(run.to_string()),
        phase: None,
    };
    daemon
        .phases()
        .append_event(
            actor,
            EventBody::StepOutcome {
                step: "collide/step".to_string(),
                kind,
                result: StepResult::Succeeded,
                detail: String::new(),
            },
        )
        .unwrap();
}

/// A file below the daemon's data folder, with its folders. Returns the folder `top` of them.
fn data_file(root: &TempRoot, top: &str, file: &str) -> PathBuf {
    let top = root.join("data").join(top);
    let path = top.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "x".repeat(10_000)).unwrap();
    top
}

struct Rig {
    root: TempRoot,
    daemon: Daemon,
    client: OwnerClient,
    board: String,
    repo: PathBuf,
}

fn rig() -> Rig {
    let root = TempRoot::new();
    let repo = checkout(&root, "repo", "one\n");
    let daemon = start(&root);
    let mut client = connect(&daemon);
    let board = board_of(&mut client, &repo).id;
    Rig {
        root,
        daemon,
        client,
        board,
        repo,
    }
}

impl Rig {
    fn disk(&mut self) -> WorkspaceDiskResult {
        call(
            &mut self.client,
            "workspace.disk",
            &json!({ "board": self.board }),
        )
    }

    fn clear(&mut self, run: Option<&str>) -> WorkspaceClearResult {
        let mut params = json!({ "board": self.board });
        if let Some(run) = run {
            params["run"] = json!(run);
        }
        call(&mut self.client, "workspace.clear", &params)
    }

    fn refusal(&mut self, run: Option<&str>) -> String {
        match self.clear(run) {
            WorkspaceClearResult::Refused { message } => message,
            other => panic!("the clear should be refused, and gave {other:?}"),
        }
    }
}

#[test]
fn the_cache_is_listed_with_its_size_cleared_and_due_to_be_made_again() {
    let mut rig = rig();
    assert_eq!(rig.disk().cache, None);
    let cache = data_file(
        &rig.root,
        &format!("toolchains/{}", rig.board),
        "cargo/entry",
    );

    let listed = rig.disk().cache.expect("the cache is listed");
    assert!(listed.bytes >= 10_000, "{listed:?}");
    assert_eq!(listed.blocked, None);
    assert_eq!(rig.clear(None), WorkspaceClearResult::Cleared {});

    assert!(!cache.exists());
    assert_eq!(rig.disk().cache, None);
    let guard = DiskGuard::new(&SystemFreeSpace, Floor::from_gib(0));
    let due = toolchain_cache::pending(&rig.root.join("data"), &rig.board, &guard).unwrap();
    assert!(due, "the next run makes the cache");
    rig.daemon.stop();
}

#[test]
fn a_live_run_refuses_the_cache_and_its_own_folder() {
    let mut rig = rig();
    let cache = data_file(
        &rig.root,
        &format!("toolchains/{}", rig.board),
        "cargo/entry",
    );
    let folder = data_file(&rig.root, "runs/r-live", "work/log");
    run_on(&rig.daemon, "r-live", &rig.board, RunState::Running {});

    let listed = rig.disk();
    let blocked = listed
        .cache
        .clone()
        .unwrap()
        .blocked
        .expect("the cache is blocked");
    assert!(blocked.contains("r-live"), "{blocked}");
    assert!(
        listed.runs.is_empty(),
        "a live run is not listed: {listed:?}"
    );
    assert!(rig.refusal(None).contains("in progress"));
    assert!(rig.refusal(Some("r-live")).contains("in progress"));

    assert!(cache.join("cargo/entry").is_file());
    assert!(folder.join("work/log").is_file());
    rig.daemon.stop();
}

#[test]
fn a_run_with_unmerged_work_is_refused_and_keeps_its_folders() {
    let mut rig = rig();
    let folder = data_file(&rig.root, "runs/r-kept", "work/log");
    let worktree = data_file(&rig.root, "workspaces/r-kept", "file.txt");
    run_on(&rig.daemon, "r-kept", &rig.board, ended());

    let listed = rig.disk().runs;
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(listed[0].bytes >= 20_000, "both folders count: {listed:?}");
    let blocked = listed[0].blocked.clone().expect("it is kept");
    assert!(blocked.contains("not merged or discarded"), "{blocked}");
    assert_eq!(rig.refusal(Some("r-kept")), blocked);

    assert!(folder.join("work/log").is_file());
    assert!(worktree.join("file.txt").is_file());
    rig.daemon.stop();
}

#[test]
fn a_merged_or_discarded_run_and_one_with_no_worktree_are_cleared() {
    let mut rig = rig();
    let runs = [
        ("r-merged", Some(StepKind::Integrate)),
        ("r-discarded", Some(StepKind::Discard)),
        ("r-none", None),
    ];
    for (run, kind) in runs {
        data_file(&rig.root, &format!("runs/{run}"), "work/log");
        run_on(&rig.daemon, run, &rig.board, ended());
        if let Some(kind) = kind {
            settle(&rig.daemon, run, kind);
        }
    }
    assert_eq!(rig.disk().runs.len(), 3);

    for (run, _) in runs {
        assert_eq!(
            rig.clear(Some(run)),
            WorkspaceClearResult::Cleared {},
            "{run}"
        );
        assert!(!rig.root.join("data/runs").join(run).exists(), "{run}");
    }

    assert!(rig.disk().runs.is_empty());
    rig.daemon.stop();
}

#[test]
fn the_command_lists_asks_and_clears() {
    let rig = rig();
    let cache = data_file(
        &rig.root,
        &format!("toolchains/{}", rig.board),
        "cargo/entry",
    );
    let paths = DaemonPaths::under(rig.root.path());
    let disk = |args: &[&str], terminal: bool, answer: &str| {
        let args: Vec<String> = args.iter().map(ToString::to_string).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = collide_host::disk_cli::run_with(
            &paths,
            &args,
            &rig.repo,
            terminal,
            &mut answer.as_bytes(),
            &mut out,
            &mut err,
        );
        (
            code,
            String::from_utf8(out).unwrap() + &String::from_utf8(err).unwrap(),
        )
    };

    let (code, listed) = disk(&[], false, "");
    assert_eq!(code, 0, "{listed}");
    assert!(listed.starts_with("cache  "), "{listed}");

    let (code, text) = disk(&["clear", "cache"], false, "");
    assert_eq!(code, 5, "no terminal and no --yes: {text}");
    let (code, text) = disk(&["clear", "cache"], true, "n\n");
    assert_eq!(code, 0, "{text}");
    assert!(cache.exists(), "a no clears nothing");

    let (code, text) = disk(&["clear", "cache"], true, "y\n");
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("The next run makes it again"), "{text}");
    assert!(!cache.exists());
    rig.daemon.stop();
}

#[test]
fn a_cache_that_is_being_cleared_is_not_cleared_twice() {
    let mut rig = rig();
    let mut client = connect(&rig.daemon);
    let held = rig.daemon.hold_cache(&rig.board).unwrap();
    let refused: WorkspaceClearResult = call(
        &mut client,
        "workspace.clear",
        &json!({ "board": rig.board }),
    );
    assert!(
        format!("{refused:?}").contains("already being cleared"),
        "{refused:?}"
    );
    drop(held);
    assert_eq!(rig.clear(None), WorkspaceClearResult::Cleared {});
    rig.daemon.stop();
}

#[test]
fn a_daemon_that_starts_deletes_what_a_clear_left_aside() {
    let root = TempRoot::new();
    let left = data_file(&root, "toolchains/.clearing", "b-1/entry").join("b-1");
    let daemon = start(&root);
    let limit = Instant::now() + Duration::from_secs(10);
    while left.exists() && Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!left.exists());
    daemon.stop();
}
