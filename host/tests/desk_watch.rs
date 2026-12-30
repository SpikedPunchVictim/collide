//! Real-repo tests for the Desk turn-end checkout check (ts-0460-db).

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use collide_core::owner::{
    Ack, DeskOpenParams, DeskOpenResult, EventListParams, EventListResult, RunTakeOverParams,
    RunTakeOverResult, RunTerminalInputParams,
};
use collide_host::desk_watch::{DeskChangeKind, DeskWatch, TURN_CHECK_NOTE};
use collide_host::record::record_touched;
use common::config_fixture::Fixture;
use common::git_repo::GitRepo;
use common::{
    clean_shell_with_path, kill_child_of, signal_if_same, wait_until, write_executable,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(30);
const ENTER: &str = if cfg!(windows) { "\r" } else { "\n" };

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn new_repo() -> GitRepo {
    let repo = GitRepo::new();
    let work = repo.work();
    fs::create_dir_all(work.join("src")).unwrap();
    fs::write(work.join("README.md"), "hello\n").unwrap();
    fs::write(work.join("src/lib.rs"), "pub fn v() -> u32 { 1 }\n").unwrap();
    git(work, &["add", "-A"]);
    git(work, &["commit", "-qm", "initial"]);
    repo
}

#[test]
fn a_tracked_file_modified_during_the_turn_is_flagged_with_its_diff_and_left_as_it_is() {
    let repo = new_repo();
    let work = repo.work();
    let mut watch = DeskWatch::start(work).unwrap();

    let after = "pub fn v() -> u32 { 2 }\n";
    fs::write(work.join("src/lib.rs"), after).unwrap();

    let report = watch.end_turn().unwrap();
    assert_eq!(report.files.len(), 1);
    let file = &report.files[0];
    assert_eq!(file.path, "src/lib.rs");
    assert_eq!(file.status, DeskChangeKind::Modified);
    assert!(file.diff.contains("-pub fn v() -> u32 { 1 }"), "{}", file.diff);
    assert!(file.diff.contains("+pub fn v() -> u32 { 2 }"), "{}", file.diff);
    assert_eq!(report.note, TURN_CHECK_NOTE);
    // Left as it is: not reverted.
    assert_eq!(fs::read_to_string(work.join("src/lib.rs")).unwrap(), after);
}

#[test]
fn an_untracked_file_created_during_the_turn_is_flagged_with_its_diff_and_left_on_disk() {
    let repo = new_repo();
    let work = repo.work();
    let mut watch = DeskWatch::start(work).unwrap();

    let target = work.join("nested/oops.txt");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, "created by desk\n").unwrap();

    let report = watch.end_turn().unwrap();
    assert_eq!(report.files.len(), 1);
    let file = &report.files[0];
    assert_eq!(file.path, "nested/oops.txt");
    assert_eq!(file.status, DeskChangeKind::Added);
    assert!(file.diff.contains("+created by desk"), "{}", file.diff);
    // Left on disk.
    assert_eq!(fs::read_to_string(&target).unwrap(), "created by desk\n");
}

#[test]
fn a_tracked_file_deleted_during_the_turn_is_flagged_with_its_diff_and_left_deleted() {
    let repo = new_repo();
    let work = repo.work();
    let mut watch = DeskWatch::start(work).unwrap();

    fs::remove_file(work.join("README.md")).unwrap();

    let report = watch.end_turn().unwrap();
    assert_eq!(report.files.len(), 1);
    let file = &report.files[0];
    assert_eq!(file.path, "README.md");
    assert_eq!(file.status, DeskChangeKind::Deleted);
    assert!(file.diff.contains("-hello"), "{}", file.diff);
    // Left deleted.
    assert!(!work.join("README.md").exists());
}

#[test]
fn a_non_record_commit_made_during_the_turn_is_flagged_even_with_a_record_message() {
    let repo = new_repo();
    let work = repo.work();
    let mut watch = DeskWatch::start(work).unwrap();

    fs::write(work.join("src/lib.rs"), "pub fn v() -> u32 { 99 }\n").unwrap();
    git(work, &["add", "src/lib.rs"]);
    git(work, &["commit", "-qm", "Record fake commit from Desk"]);

    let report = watch.end_turn().unwrap();
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.files[0].path, "src/lib.rs");
    assert!(report.files[0].diff.contains("+pub fn v() -> u32 { 99 }"));
}

#[test]
fn a_record_commit_made_during_the_turn_is_not_flagged() {
    let repo = new_repo();
    let work = repo.work();
    let mut watch = DeskWatch::start(work).unwrap();

    fs::create_dir_all(work.join(".collide/tasks")).unwrap();
    fs::write(work.join(".collide/tasks/t1.md"), "status: done\n").unwrap();
    let sha = record_touched(
        work,
        None,
        &[".collide/tasks/t1.md".to_string()],
        "Record .collide/tasks/t1.md",
    )
    .unwrap();
    watch.note_own_commit(&sha).unwrap();

    let report = watch.end_turn().unwrap();
    assert!(report.is_empty(), "expected empty report, got {report:?}");
}

#[test]
fn a_record_commit_and_a_desk_edit_in_the_same_turn_flags_only_the_desk_edit() {
    let repo = new_repo();
    let work = repo.work();
    let mut watch = DeskWatch::start(work).unwrap();

    fs::write(work.join("task.md"), "updated\n").unwrap();
    let sha = record_touched(work, None, &["task.md".to_string()], "Record task.md").unwrap();
    watch.note_own_commit(&sha).unwrap();

    fs::write(work.join("src/lib.rs"), "pub fn v() -> u32 { 7 }\n").unwrap();

    let report = watch.end_turn().unwrap();
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.files[0].path, "src/lib.rs");
    assert!(report.files[0].diff.contains("+pub fn v() -> u32 { 7 }"));
}

#[test]
fn a_desk_edit_after_a_record_commit_to_the_same_file_is_flagged_from_the_record_commit() {
    let repo = new_repo();
    let work = repo.work();
    let mut watch = DeskWatch::start(work).unwrap();

    fs::write(work.join("task.md"), "recorded\n").unwrap();
    let sha = record_touched(work, None, &["task.md".to_string()], "Record task.md").unwrap();
    watch.note_own_commit(&sha).unwrap();

    fs::write(work.join("task.md"), "recorded\ntampered\n").unwrap();

    let report = watch.end_turn().unwrap();
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.files[0].path, "task.md");
    assert_eq!(report.files[0].status, DeskChangeKind::Modified);
    assert!(report.files[0].diff.contains("+tampered"), "{}", report.files[0].diff);
    assert!(
        !report.files[0].diff.contains("-recorded"),
        "{}",
        report.files[0].diff
    );
}

#[test]
fn a_persons_earlier_uncommitted_edit_is_not_flagged() {
    let repo = new_repo();
    let work = repo.work();
    fs::write(work.join("README.md"), "hello\nperson edit\n").unwrap();
    fs::write(work.join("notes.md"), "person draft\n").unwrap();

    let mut watch = DeskWatch::start(work).unwrap();

    // Desk makes no edits this turn.
    let report = watch.end_turn().unwrap();
    assert!(report.is_empty(), "expected empty report, got {report:?}");
    assert_eq!(
        fs::read_to_string(work.join("README.md")).unwrap(),
        "hello\nperson edit\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("notes.md")).unwrap(),
        "person draft\n"
    );
}

#[test]
fn a_persons_earlier_edit_further_modified_during_the_turn_is_flagged_with_turn_diff() {
    let repo = new_repo();
    let work = repo.work();
    fs::write(work.join("notes.md"), "person line\n").unwrap();

    let mut watch = DeskWatch::start(work).unwrap();

    fs::write(work.join("notes.md"), "person line\ndesk line\n").unwrap();

    let report = watch.end_turn().unwrap();
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.files[0].path, "notes.md");
    assert_eq!(report.files[0].status, DeskChangeKind::Modified);
    assert!(report.files[0].diff.contains("+desk line"), "{}", report.files[0].diff);
    assert!(
        !report.files[0].diff.contains("-person line"),
        "{}",
        report.files[0].diff
    );
}

#[test]
fn a_persons_earlier_edit_that_is_record_committed_during_the_turn_is_not_flagged() {
    let repo = new_repo();
    let work = repo.work();
    fs::write(work.join("task.md"), "waiting for record\n").unwrap();

    let mut watch = DeskWatch::start(work).unwrap();

    let sha = record_touched(work, None, &["task.md".to_string()], "Record task.md").unwrap();
    watch.note_own_commit(&sha).unwrap();

    let report = watch.end_turn().unwrap();
    assert!(report.is_empty(), "expected empty report, got {report:?}");
}

#[test]
fn a_flagged_file_is_not_flagged_again_on_the_next_unchanged_turn() {
    let repo = new_repo();
    let work = repo.work();
    let mut watch = DeskWatch::start(work).unwrap();

    fs::write(work.join("src/lib.rs"), "pub fn v() -> u32 { 3 }\n").unwrap();
    let first = watch.end_turn().unwrap();
    assert_eq!(first.files.len(), 1);

    let second = watch.end_turn().unwrap();
    assert!(second.is_empty(), "expected empty report on unchanged second turn, got {second:?}");
}

#[test]
fn a_fast_forward_integrate_merge_made_during_the_turn_is_not_flagged() {
    let repo = new_repo();
    let work = repo.work();
    let main_branch = git(work, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let before = git(work, &["rev-parse", "HEAD"]);

    // Create a feature branch with two commits.
    git(work, &["checkout", "-qb", "collide/run-1"]);
    fs::write(work.join("a.txt"), "one\n").unwrap();
    git(work, &["add", "a.txt"]);
    git(work, &["commit", "-qm", "one"]);
    fs::write(work.join("b.txt"), "two\n").unwrap();
    git(work, &["add", "b.txt"]);
    git(work, &["commit", "-qm", "two"]);
    git(work, &["checkout", "-q", &main_branch]);

    let mut watch = DeskWatch::start(work).unwrap();

    git(work, &["merge", "--ff-only", "-q", "collide/run-1"]);
    let after = git(work, &["rev-parse", "HEAD"]);
    watch.note_own_merge(&before, &after).unwrap();

    let report = watch.end_turn().unwrap();
    assert!(report.is_empty(), "expected empty report after own ff merge, got {report:?}");
}

#[test]
fn an_uncommitted_collide_write_made_during_the_turn_is_not_flagged() {
    let repo = new_repo();
    let work = repo.work();
    let mut watch = DeskWatch::start(work).unwrap();

    fs::write(work.join("provider.md"), "from collide\n").unwrap();
    watch.note_own_write(&["provider.md".to_string()]).unwrap();

    let report = watch.end_turn().unwrap();
    assert!(report.is_empty(), "expected empty report after own write, got {report:?}");
}

/// Fake `claude` that edits `app.txt` and appends a Claude turn-end line to its transcript when told `edit`.
const FAKE_CLAUDE: &str = r#"#!/usr/bin/python3 -u
import json, os, re, sys
if sys.argv[1:] == ["--version"]:
    print("2.1.325 (Claude Code)")
    sys.exit(0)
home = os.environ["HOME"]
folder = f"{home}/.claude/projects/" + re.sub("[^A-Za-z0-9]", "-", os.getcwd())
os.makedirs(folder, exist_ok=True)
if "--session-id" in sys.argv:
    sid = sys.argv[sys.argv.index("--session-id") + 1]
else:
    sid = sys.argv[sys.argv.index("--resume") + 1]
transcript = f"{folder}/{sid}.jsonl"
import tty
tty.setraw(0)
os.write(1, b"ready;")
line = b""
while True:
    byte = os.read(0, 1)
    if byte != b"\n":
        line += byte
        continue
    if line == b"quit":
        sys.exit(0)
    if line == b"edit":
        open("app.txt", "w").write("after\n")
        with open(transcript, "a") as f:
            f.write(json.dumps({"type": "assistant", "message": {"stop_reason": "end_turn"}}) + "\n")
        os.write(1, b"done;")
    line = b""
"#;

#[test]
fn daemon_flags_desk_edit_and_ignores_earlier_edit_on_turn_end() {
    let fixture = Fixture::with_options(|options| {
        let root = PathBuf::from(options.home.clone().expect("fixture sets home"));
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        write_executable(&bin.join("claude"), FAKE_CLAUDE);
        options.shell = clean_shell_with_path(&root, &bin);
        options.shim_exe = Some(PathBuf::from(env!("CARGO_BIN_EXE_collide")));
    });
    let board = fixture.board();
    let work = fixture.repo.work().to_path_buf();
    fs::write(work.join("app.txt"), "before\n").unwrap();
    fixture.commit();
    // Person's earlier uncommitted edit before Desk opens.
    fs::write(work.join("mine.txt"), "person edit\n").unwrap();

    let mut client = fixture.client();
    let desk: DeskOpenResult = client
        .call(
            "desk.open",
            &DeskOpenParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .expect("desk opens");

    // Clean up shim on drop.
    struct Cleanup {
        pid: u32,
        started: u64,
        dir: PathBuf,
    }
    impl Drop for Cleanup {
        fn drop(&mut self) {
            signal_if_same(self.pid, self.started, collide_host::os::process::SIGKILL);
            kill_child_of(&self.dir);
        }
    }
    let key = collide_host::phases::PhaseKey::new(&desk.run, &desk.phase).unwrap();
    let phases = fixture.daemon.phases();
    let mut shim_pid = None;
    wait_until("desk shim started", ANSWER, || {
        shim_pid = phases.shim_pid(&key);
        shim_pid.is_some()
    });
    let shim_pid = shim_pid.unwrap();
    let _cleanup = Cleanup {
        pid: shim_pid,
        started: collide_host::sysproc::start_time_us(shim_pid).unwrap(),
        dir: fixture
            .daemon
            .paths()
            .runs_dir
            .join(&desk.run)
            .join(&desk.phase),
    };

    // Wait for the fake Desk to be ready, send `edit`, and wait until `app.txt` is written.
    let mut take_over_client = fixture.client();
    let take_over: RunTakeOverResult = take_over_client
        .call(
            "run.take_over",
            &RunTakeOverParams {
                run: desk.run.clone(),
                phase: desk.phase.clone(),
                cols: 90,
                rows: 30,
            },
            Some(ANSWER),
        )
        .unwrap();
    take_over_client
        .set_read_wait(Some(Duration::from_millis(200)))
        .unwrap();
    let mut shown = String::from_utf8(BASE64.decode(&take_over.replay).unwrap()).unwrap();
    let limit = std::time::Instant::now() + ANSWER;
    while !shown.contains("ready;") {
        assert!(std::time::Instant::now() < limit, "no ready; in {shown:?}");
        if let collide_host::owner_client::Incoming::Notice(notice) =
            take_over_client.next_notice().unwrap()
            && notice.method == "run.terminal_output"
        {
            shown.push_str(
                &String::from_utf8(BASE64.decode(notice.params["data"].as_str().unwrap()).unwrap())
                    .unwrap(),
            );
        }
    }
    let _: Ack = take_over_client
        .call(
            "run.terminal_input",
            &RunTerminalInputParams {
                terminal: take_over.terminal,
                data: BASE64.encode(format!("edit{ENTER}")),
            },
            Some(ANSWER),
        )
        .unwrap();
    wait_until("desk edited app.txt", ANSWER, || {
        fs::read_to_string(work.join("app.txt")).ok().as_deref() == Some("after\n")
    });

    // Wait for the daemon's transcript turn-end watcher to publish the flagged-file event.
    let mut found = None;
    let deadline = std::time::Instant::now() + ANSWER;
    while found.is_none() {
        if std::time::Instant::now() >= deadline {
            let log = fs::read_to_string(fixture.log_file()).unwrap_or_default();
            let ev_path = fixture.daemon.paths().runs_dir.with_file_name("events.jsonl");
            let events = fs::read_to_string(&ev_path).unwrap_or_default();
            panic!(
                "timed out waiting for checkout event;\napp.txt={:?}\nevents.jsonl={events}\ndaemon.log={log}",
                fs::read_to_string(work.join("app.txt"))
            );
        }
        let list: EventListResult = client
            .call(
                "event.list",
                &EventListParams {
                    board: Some(board.clone()),
                },
                Some(ANSWER),
            )
            .unwrap();
        found = list
            .events
            .into_iter()
            .find(|ev| ev.label.as_deref() == Some("checkout"));
        if found.is_none() {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let event = found.unwrap();
    let body = event.body.unwrap_or_default();
    assert!(body.contains("app.txt"), "{body}");
    assert!(body.contains("-before"), "{body}");
    assert!(body.contains("+after"), "{body}");
    assert!(body.contains(TURN_CHECK_NOTE), "{body}");
    assert!(!body.contains("mine.txt"), "earlier person edit was flagged: {body}");
    // Left as it is.
    assert_eq!(fs::read_to_string(work.join("app.txt")).unwrap(), "after\n");
    assert_eq!(fs::read_to_string(work.join("mine.txt")).unwrap(), "person edit\n");
}
