//! Real-repo tests for the Desk turn-end checkout check (ts-0460-db).

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use collide_core::owner::{
    Ack, BoardPromoteRulingParams, BoardPromoteRulingResult, DeskOpenParams, DeskOpenResult,
    EventListParams, EventListResult, QueueAnswer, QueueAnswerParams, QueueAnswerResult,
    QueueKind, QueueListParams, QueueListResult, RunMode, RunStartParams, RunStartResult,
    RunStopParams, RunTakeOverParams, RunTakeOverResult, RunTerminalInputParams, TaskApplyParams,
    TaskApplyResult, TaskUnrecordedParams, TaskUnrecordedResult,
};
use collide_core::provider::ApplyParams;
use collide_host::auth::{Desks, ProcessTree};
use collide_host::daemon::DaemonOptions;
use collide_host::desk_watch::{
    DeskChangeKind, DeskFileDiff, DeskMutationGate, DeskTurnReport, DeskWatch, TURN_CHECK_NOTE,
};
use collide_host::events_feed;
use collide_host::record::record_touched;
use collide_host::run_diff::MAX_PATCH_BYTES;
use common::config_fixture::Fixture;
use common::git_repo::GitRepo;
use common::StopsAtThisTest;
use common::{
    clean_shell_with_path, kill_child_of, signal_if_same, wait_until, write_executable,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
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
    elif line == b"bigedit":
        with open("big.txt", "w", encoding="utf-8") as f:
            for i in range(2500):
                f.write(f"line-{i:04d} éééééééééééééééééééééééééé\n")
        with open(transcript, "a") as f:
            f.write(json.dumps({"type": "assistant", "message": {"stop_reason": "end_turn"}}) + "\n")
        os.write(1, b"bigdone;")
    elif line == b"noop":
        with open(transcript, "a") as f:
            f.write(json.dumps({"type": "assistant", "message": {"stop_reason": "end_turn"}}) + "\n")
        os.write(1, b"noopdone;")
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

struct DeskTree {
    inner: StopsAtThisTest,
    as_desk: Arc<AtomicBool>,
}

impl ProcessTree for DeskTree {
    fn parent(&self, pid: u32) -> Option<u32> {
        self.inner.parent(pid)
    }
    fn run_marker(&self, pid: u32) -> Option<String> {
        self.inner.run_marker(pid)
    }
    fn is_desk(&self, pid: u32) -> bool {
        pid == std::process::id() && self.as_desk.load(Ordering::SeqCst)
    }
    fn is_app(&self, pid: u32) -> bool {
        self.inner.is_app(pid)
    }
}

struct CleanupGuard(Vec<(u32, u64, PathBuf)>);

impl CleanupGuard {
    fn push(&mut self, pid: u32, dir: PathBuf) {
        if let Some(started) = collide_host::sysproc::start_time_us(pid) {
            self.0.push((pid, started, dir));
        }
    }
}

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        for (pid, started, dir) in &self.0 {
            signal_if_same(*pid, *started, collide_host::os::process::SIGKILL);
            kill_child_of(dir);
        }
    }
}

fn configure_fake_desk(
    desks: Arc<Desks>,
    as_desk: Arc<AtomicBool>,
    extra: impl FnOnce(&mut DaemonOptions) + 'static,
) -> impl FnOnce(&mut DaemonOptions) + 'static {
    move |options| {
        let root = PathBuf::from(options.home.clone().expect("fixture sets home"));
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        write_executable(&bin.join("claude"), FAKE_CLAUDE);
        options.shell = clean_shell_with_path(&root, &bin);
        options.shim_exe = Some(PathBuf::from(env!("CARGO_BIN_EXE_collide")));
        options.desks = desks;
        options.process_tree = Some(Arc::new(DeskTree {
            inner: StopsAtThisTest::new(),
            as_desk,
        }));
        extra(options);
    }
}

fn connect_desk_terminal(
    fixture: &Fixture,
    desk: &DeskOpenResult,
) -> (collide_host::owner_client::OwnerClient, String, String) {
    let mut client = fixture.client();
    let take_over: RunTakeOverResult = client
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
    client
        .set_read_wait(Some(Duration::from_millis(200)))
        .unwrap();
    let shown = String::from_utf8(BASE64.decode(&take_over.replay).unwrap()).unwrap();
    (client, take_over.terminal, shown)
}

fn send_and_wait(
    client: &mut collide_host::owner_client::OwnerClient,
    terminal: &str,
    shown: &mut String,
    cmd: &str,
    marker: &str,
) {
    let _: Ack = client
        .call(
            "run.terminal_input",
            &RunTerminalInputParams {
                terminal: terminal.to_string(),
                data: BASE64.encode(format!("{cmd}{ENTER}")),
            },
            Some(ANSWER),
        )
        .unwrap();
    let limit = std::time::Instant::now() + ANSWER;
    while !shown.contains(marker) {
        assert!(std::time::Instant::now() < limit, "no {marker:?} in {shown:?}");
        if let collide_host::owner_client::Incoming::Notice(notice) =
            client.next_notice().unwrap()
            && notice.method == "run.terminal_output"
        {
            shown.push_str(
                &String::from_utf8(BASE64.decode(notice.params["data"].as_str().unwrap()).unwrap())
                    .unwrap(),
            );
        }
    }
}

fn wait_for_ready(
    client: &mut collide_host::owner_client::OwnerClient,
    shown: &mut String,
) {
    let limit = std::time::Instant::now() + ANSWER;
    while !shown.contains("ready;") {
        assert!(std::time::Instant::now() < limit, "no ready; in {shown:?}");
        if let collide_host::owner_client::Incoming::Notice(notice) =
            client.next_notice().unwrap()
            && notice.method == "run.terminal_output"
        {
            shown.push_str(
                &String::from_utf8(BASE64.decode(notice.params["data"].as_str().unwrap()).unwrap())
                    .unwrap(),
            );
        }
    }
}

fn checkout_events(fixture: &Fixture, board: &str) -> Vec<collide_core::owner::BoardEventWire> {
    let list: EventListResult = fixture
        .client()
        .call(
            "event.list",
            &EventListParams {
                board: Some(board.to_string()),
            },
            Some(ANSWER),
        )
        .unwrap();
    list.events
        .into_iter()
        .filter(|ev| ev.label.as_deref() == Some("checkout"))
        .collect()
}

fn wait_for_checkout_event(
    fixture: &Fixture,
    board: &str,
) -> collide_core::owner::BoardEventWire {
    let deadline = std::time::Instant::now() + ANSWER;
    loop {
        if let Some(ev) = checkout_events(fixture, board).into_iter().next() {
            return ev;
        }
        if std::time::Instant::now() >= deadline {
            let log = fs::read_to_string(fixture.log_file()).unwrap_or_default();
            let ev_path = fixture.daemon.paths().runs_dir.with_file_name("events.jsonl");
            let events = fs::read_to_string(&ev_path).unwrap_or_default();
            panic!("timed out waiting for checkout event;\nevents.jsonl={events}\ndaemon.log={log}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

// F1
#[test]
fn format_markdown_caps_oversized_utf8_reports_within_event_body_limit() {
    let huge_diff = "é".repeat(events_feed::MAX_BODY_BYTES);
    let report = DeskTurnReport {
        files: vec![
            DeskFileDiff {
                path: "first.rs".to_string(),
                status: DeskChangeKind::Modified,
                diff: huge_diff,
                truncated: false,
            },
            DeskFileDiff {
                path: "second.rs".to_string(),
                status: DeskChangeKind::Added,
                diff: "+new\n".to_string(),
                truncated: false,
            },
        ],
        more: 3,
        note: TURN_CHECK_NOTE.to_string(),
    };
    let body = report.format_markdown();
    assert!(body.len() <= events_feed::MAX_BODY_BYTES, "len={}", body.len());
    assert!(body.contains(TURN_CHECK_NOTE), "{body}");
    assert!(body.contains("first.rs"), "{body}");
    assert!(body.contains("second.rs"), "{body}");
    assert!(body.contains("3 more changed file(s)"), "{body}");
    assert!(body.contains("truncated"), "{body}");
    assert!(
        events_feed::build_event(
            "ev-1".to_string(),
            events_feed::PostBoardEventInput {
                board: "b1".to_string(),
                title: "Desk turn changed 5 files in the main checkout".to_string(),
                body: Some(body),
                label: Some("checkout".to_string()),
                icon: None,
                parent_id: None,
            },
            events_feed::EventPoster::Desk,
            1,
            None,
        )
        .is_ok()
    );
}

// F1 (daemon-level)
#[test]
fn daemon_persists_truncated_checkout_event_when_diff_exceeds_max_body_bytes() {
    let desks: Arc<Desks> = Arc::default();
    let as_desk = Arc::new(AtomicBool::new(false));
    let fixture = Fixture::with_options(configure_fake_desk(desks, as_desk, |_| {}));
    let board = fixture.board();
    let mut cleanup = CleanupGuard(Vec::new());

    let desk: DeskOpenResult = fixture
        .client()
        .call(
            "desk.open",
            &DeskOpenParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .expect("desk opens");
    let key = collide_host::phases::PhaseKey::new(&desk.run, &desk.phase).unwrap();
    let phases = fixture.daemon.phases();
    let mut shim_pid = None;
    wait_until("desk shim started", ANSWER, || {
        shim_pid = phases.shim_pid(&key);
        shim_pid.is_some()
    });
    cleanup.push(
        shim_pid.unwrap(),
        fixture.daemon.paths().runs_dir.join(&desk.run).join(&desk.phase),
    );

    let (mut term_client, terminal, mut shown) = connect_desk_terminal(&fixture, &desk);
    wait_for_ready(&mut term_client, &mut shown);
    send_and_wait(&mut term_client, &terminal, &mut shown, "bigedit", "bigdone;");

    let event = wait_for_checkout_event(&fixture, &board);
    let body = event.body.expect("event has body");
    assert!(body.len() <= events_feed::MAX_BODY_BYTES, "len={}", body.len());
    assert!(body.contains("big.txt"), "{body}");
    assert!(body.contains(TURN_CHECK_NOTE), "{body}");
    assert!(body.contains("truncated"), "{body}");
}

// F2
#[test]
fn a_pre_turn_dirty_file_larger_than_max_patch_bytes_does_not_wedge_end_turn() {
    let repo = new_repo();
    let work = repo.work();
    let big_before = "A".repeat(MAX_PATCH_BYTES + 1024);
    fs::write(work.join("big.log"), &big_before).unwrap();

    let mut watch = DeskWatch::start(work).unwrap();

    // Modify the large dirty file AND modify another small file in the same turn.
    let big_after = "B".repeat(MAX_PATCH_BYTES + 2048);
    fs::write(work.join("big.log"), &big_after).unwrap();
    fs::write(work.join("src/lib.rs"), "pub fn v() -> u32 { 42 }\n").unwrap();

    let report = watch.end_turn().expect("end_turn should succeed");
    assert_eq!(report.files.len(), 2, "{report:?}");
    let big = report.files.iter().find(|f| f.path == "big.log").unwrap();
    assert_eq!(big.status, DeskChangeKind::Modified);
    assert!(big.truncated);
    assert!(big.diff.contains("Diff unavailable"), "{}", big.diff);
    let small = report.files.iter().find(|f| f.path == "src/lib.rs").unwrap();
    assert_eq!(small.status, DeskChangeKind::Modified);
    assert!(small.diff.contains("+pub fn v() -> u32 { 42 }"), "{}", small.diff);

    // Baseline advanced: unchanged next turn is empty.
    let second = watch.end_turn().expect("second end_turn succeeds");
    assert!(second.is_empty(), "{second:?}");

    // Delete the large dirty file on the next turn: still succeeds and advances baseline.
    fs::remove_file(work.join("big.log")).unwrap();
    let third = watch.end_turn().expect("third end_turn succeeds after delete");
    assert_eq!(third.files.len(), 1, "{third:?}");
    assert_eq!(third.files[0].path, "big.log");
    assert_eq!(third.files[0].status, DeskChangeKind::Deleted);
    assert!(third.files[0].truncated);
    assert!(watch.end_turn().unwrap().is_empty());
}

// F7
#[test]
fn a_non_fast_forward_integrate_merge_with_reverted_side_branch_edit_is_not_flagged() {
    let repo = new_repo();
    let work = repo.work();
    fs::write(work.join("x.txt"), "base\n").unwrap();
    git(work, &["add", "x.txt"]);
    git(work, &["commit", "-qm", "add x"]);
    let main_branch = git(work, &["rev-parse", "--abbrev-ref", "HEAD"]);

    // Feature branch edits x.txt then reverts it back to merge-base.
    git(work, &["checkout", "-qb", "collide/run-nff"]);
    fs::write(work.join("x.txt"), "feature\n").unwrap();
    git(work, &["add", "x.txt"]);
    git(work, &["commit", "-qm", "edit x"]);
    fs::write(work.join("x.txt"), "base\n").unwrap();
    git(work, &["add", "x.txt"]);
    git(work, &["commit", "-qm", "revert x"]);
    fs::write(work.join("feature.txt"), "added on feature\n").unwrap();
    git(work, &["add", "feature.txt"]);
    git(work, &["commit", "-qm", "add feature"]);

    // Main modifies x.txt independently.
    git(work, &["checkout", "-q", &main_branch]);
    fs::write(work.join("x.txt"), "main\n").unwrap();
    git(work, &["add", "x.txt"]);
    git(work, &["commit", "-qm", "main edits x"]);
    let before = git(work, &["rev-parse", "HEAD"]);

    let mut watch = DeskWatch::start(work).unwrap();

    git(work, &["merge", "--no-ff", "--no-edit", "-q", "collide/run-nff"]);
    let after = git(work, &["rev-parse", "HEAD"]);
    watch.note_own_merge(&before, &after).unwrap();

    let report = watch.end_turn().unwrap();
    assert!(
        report.is_empty(),
        "expected empty report after non-ff merge with reverted side-branch edit, got {report:?}"
    );
}

// F8
#[test]
fn desk_mutation_gate_delays_turn_check_until_own_commit_is_registered() {
    let repo = new_repo();
    let work = repo.work().to_path_buf();
    let watch = Arc::new(Mutex::new(DeskWatch::start(&work).unwrap()));
    let gate = Arc::new(DeskMutationGate::default());

    let (committed_tx, committed_rx) = mpsc::channel();
    let (checked_tx, checked_rx) = mpsc::channel();

    let work_a = work.clone();
    let watch_a = Arc::clone(&watch);
    let gate_a = Arc::clone(&gate);
    let writer = std::thread::spawn(move || {
        let _guard = gate_a.enter(&work_a);
        // Nested enter on the same checkout must be re-entrant and never deadlock.
        let _nested = gate_a.enter(&work_a);
        fs::write(work_a.join("record.md"), "from collide\n").unwrap();
        let sha = record_touched(
            &work_a,
            None,
            &["record.md".to_string()],
            "Record record.md",
        )
        .unwrap();
        committed_tx.send(()).unwrap();
        // Hold the mutation guard briefly so the checker thread definitely blocks on it.
        std::thread::sleep(Duration::from_millis(150));
        watch_a.lock().unwrap().note_own_commit(&sha).unwrap();
        drop(_nested);
        drop(_guard);
    });

    committed_rx.recv().unwrap();
    let work_b = work.clone();
    let watch_b = Arc::clone(&watch);
    let gate_b = Arc::clone(&gate);
    let checker = std::thread::spawn(move || {
        let _check = gate_b.begin_check(&work_b);
        let report = watch_b.lock().unwrap().end_turn().unwrap();
        checked_tx.send(report).unwrap();
    });

    // While writer still holds the guard (HEAD moved, note_own_commit not yet called), checker must wait.
    assert!(
        checked_rx.recv_timeout(Duration::from_millis(60)).is_err(),
        "turn check raced ahead of in-flight commit registration"
    );

    let report = checked_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    writer.join().unwrap();
    checker.join().unwrap();
    assert!(
        report.is_empty(),
        "expected empty report after waiting for own commit registration, got {report:?}"
    );
}

// F5
#[test]
fn board_promote_ruling_committed_and_uncommitted_are_not_flagged() {
    let desks: Arc<Desks> = Arc::default();
    let as_desk = Arc::new(AtomicBool::new(false));
    let fixture = Fixture::with_options(configure_fake_desk(desks, as_desk, |_| {}));
    let board = fixture.board();
    let work = fixture.repo.work().to_path_buf();
    let mut cleanup = CleanupGuard(Vec::new());

    let desk: DeskOpenResult = fixture
        .client()
        .call(
            "desk.open",
            &DeskOpenParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .expect("desk opens");
    let key = collide_host::phases::PhaseKey::new(&desk.run, &desk.phase).unwrap();
    let phases = fixture.daemon.phases();
    let mut shim_pid = None;
    wait_until("desk shim started", ANSWER, || {
        shim_pid = phases.shim_pid(&key);
        shim_pid.is_some()
    });
    cleanup.push(
        shim_pid.unwrap(),
        fixture.daemon.paths().runs_dir.join(&desk.run).join(&desk.phase),
    );

    let (mut term_client, terminal, mut shown) = connect_desk_terminal(&fixture, &desk);
    wait_for_ready(&mut term_client, &mut shown);

    // Promote with commit: true.
    let committed: BoardPromoteRulingResult = fixture
        .client()
        .call(
            "board.promote_ruling",
            &BoardPromoteRulingParams {
                board: board.clone(),
                file: "AGENTS.md".to_string(),
                rule: "Always verify changes.".to_string(),
                source: Some("review-1".to_string()),
                commit: true,
            },
            Some(ANSWER),
        )
        .expect("promote with commit succeeds");
    assert!(committed.added);
    assert!(committed.commit.is_some());

    send_and_wait(&mut term_client, &terminal, &mut shown, "noop", "noopdone;");
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        checkout_events(&fixture, &board).is_empty(),
        "committed promote_ruling was falsely flagged: {:?}",
        checkout_events(&fixture, &board)
    );

    // Promote with commit: false (uncommitted write).
    let uncommitted: BoardPromoteRulingResult = fixture
        .client()
        .call(
            "board.promote_ruling",
            &BoardPromoteRulingParams {
                board: board.clone(),
                file: "AGENTS.md".to_string(),
                rule: "Keep commits focused.".to_string(),
                source: Some("review-2".to_string()),
                commit: false,
            },
            Some(ANSWER),
        )
        .expect("promote without commit succeeds");
    assert!(uncommitted.added);
    assert!(uncommitted.commit.is_none());

    send_and_wait(&mut term_client, &terminal, &mut shown, "noop", "noopdone;");
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        checkout_events(&fixture, &board).is_empty(),
        "uncommitted promote_ruling was falsely flagged: {:?}",
        checkout_events(&fixture, &board)
    );
    let content = fs::read_to_string(work.join("AGENTS.md")).unwrap();
    assert!(content.contains("Always verify changes."));
    assert!(content.contains("Keep commits focused."));
}

// F6
#[test]
fn reopening_desk_after_exit_captures_a_fresh_baseline() {
    let desks: Arc<Desks> = Arc::default();
    let as_desk = Arc::new(AtomicBool::new(false));
    let fixture = Fixture::with_options(configure_fake_desk(desks, as_desk, |_| {}));
    let board = fixture.board();
    let work = fixture.repo.work().to_path_buf();
    let mut cleanup = CleanupGuard(Vec::new());

    // Open s1.
    let s1: DeskOpenResult = fixture
        .client()
        .call(
            "desk.open",
            &DeskOpenParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .expect("s1 opens");
    let k1 = collide_host::phases::PhaseKey::new(&s1.run, &s1.phase).unwrap();
    let phases = fixture.daemon.phases();
    let mut pid1 = None;
    wait_until("s1 shim started", ANSWER, || {
        pid1 = phases.shim_pid(&k1);
        pid1.is_some()
    });
    cleanup.push(
        pid1.unwrap(),
        fixture.daemon.paths().runs_dir.join(&s1.run).join(&s1.phase),
    );
    let (mut c1, t1, mut shown1) = connect_desk_terminal(&fixture, &s1);
    wait_for_ready(&mut c1, &mut shown1);

    // Exit s1 cleanly.
    let _: Ack = c1
        .call(
            "run.terminal_input",
            &RunTerminalInputParams {
                terminal: t1,
                data: BASE64.encode(format!("quit{ENTER}")),
            },
            Some(ANSWER),
        )
        .unwrap();
    wait_until("s1 exited", ANSWER, || {
        !matches!(
            phases.state(&k1),
            Some(
                collide_core::state::PhaseState::Pending {}
                    | collide_core::state::PhaseState::Running {}
            )
        )
    });

    // While no Desk is running, the person edits and commits files.
    fs::write(work.join("person-committed.txt"), "between sessions\n").unwrap();
    git(&work, &["add", "person-committed.txt"]);
    git(&work, &["commit", "-qm", "person edit between sessions"]);
    fs::write(work.join("person-dirty.txt"), "still editing\n").unwrap();

    // Reopen s2 and complete a turn without editing.
    let s2: DeskOpenResult = fixture
        .client()
        .call(
            "desk.open",
            &DeskOpenParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .expect("s2 opens");
    assert_ne!(s1.phase, s2.phase, "expected new session phase");
    let k2 = collide_host::phases::PhaseKey::new(&s2.run, &s2.phase).unwrap();
    let mut pid2 = None;
    wait_until("s2 shim started", ANSWER, || {
        pid2 = phases.shim_pid(&k2);
        pid2.is_some()
    });
    cleanup.push(
        pid2.unwrap(),
        fixture.daemon.paths().runs_dir.join(&s2.run).join(&s2.phase),
    );
    let (mut c2, t2, mut shown2) = connect_desk_terminal(&fixture, &s2);
    wait_for_ready(&mut c2, &mut shown2);
    send_and_wait(&mut c2, &t2, &mut shown2, "noop", "noopdone;");

    std::thread::sleep(Duration::from_millis(500));
    assert!(
        checkout_events(&fixture, &board).is_empty(),
        "edits made between s1 and s2 were falsely flagged: {:?}",
        checkout_events(&fixture, &board)
    );
}

// F9
#[test]
fn adopted_desk_session_after_daemon_restart_flags_edit_without_reopening() {
    let desks: Arc<Desks> = Arc::default();
    let as_desk = Arc::new(AtomicBool::new(false));
    let fixture = Fixture::with_options(configure_fake_desk(
        desks.clone(),
        as_desk.clone(),
        |_| {},
    ));
    let board = fixture.board();
    let work = fixture.repo.work().to_path_buf();
    fs::write(work.join("app.txt"), "before\n").unwrap();
    fixture.commit();
    let mut cleanup = CleanupGuard(Vec::new());

    let desk: DeskOpenResult = fixture
        .client()
        .call(
            "desk.open",
            &DeskOpenParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .expect("desk opens");
    let key = collide_host::phases::PhaseKey::new(&desk.run, &desk.phase).unwrap();
    let phases = fixture.daemon.phases();
    let mut shim_pid = None;
    wait_until("desk shim started", ANSWER, || {
        shim_pid = phases.shim_pid(&key);
        shim_pid.is_some()
    });
    cleanup.push(
        shim_pid.unwrap(),
        fixture.daemon.paths().runs_dir.join(&desk.run).join(&desk.phase),
    );
    let (mut c1, _t1, mut shown1) = connect_desk_terminal(&fixture, &desk);
    wait_for_ready(&mut c1, &mut shown1);
    drop(c1);

    // Restart the daemon WITHOUT calling desk.open again.
    let new_desks: Arc<Desks> = Arc::default();
    let restarted = fixture.restart(configure_fake_desk(new_desks, as_desk, |_| {}));

    // Wait briefly so the adopted watcher finishes capturing its baseline before the edit.
    std::thread::sleep(Duration::from_millis(300));

    // Send `edit` directly to the adopted Desk terminal.
    let (mut c2, t2, mut shown2) = connect_desk_terminal(&restarted, &desk);
    send_and_wait(&mut c2, &t2, &mut shown2, "edit", "done;");

    let event = wait_for_checkout_event(&restarted, &board);
    let body = event.body.unwrap_or_default();
    assert!(body.contains("app.txt"), "{body}");
    assert!(body.contains("-before"), "{body}");
    assert!(body.contains("+after"), "{body}");
    assert!(body.contains(TURN_CHECK_NOTE), "{body}");
}

// F3
#[test]
fn desk_task_apply_writing_to_main_checkout_is_not_flagged() {
    if let Some(message) = common::node_missing_message(&std::env::var_os("PATH").unwrap_or_default()) {
        panic!("{message}");
    }
    let desks: Arc<Desks> = Arc::default();
    let as_desk = Arc::new(AtomicBool::new(false));
    let fixture = Fixture::with_options(configure_fake_desk(
        desks.clone(),
        as_desk.clone(),
        |_| {},
    ));
    let board = fixture.board();
    let work = fixture.repo.work().to_path_buf();
    let provider_src = include_str!("fixtures/corpus_pack_provider.mjs")
        .replace("__SOURCE__", "files")
        .replace("__WATCH__", "false")
        .replace("__PAGE__", "100")
        .replace(
            "const CATEGORY = { todo: 'ready', doing: 'active', done: 'done' }",
            "const CATEGORY = { todo: 'ready', doing: 'active', review: 'review', dropped: 'dropped', done: 'done' }",
        )
        .replace(
            "    { name: 'doing', category: 'active' },\n",
            "    { name: 'doing', category: 'active' },\n    { name: 'review', category: 'review' },\n    { name: 'dropped', category: 'dropped' },\n",
        )
        .replace(
            "  data.status = params.args.status",
            "  data.status = params.args.status ?? BASE.statuses.find((s) => s.category === params.args.category)?.name",
        );
    fixture.write_user(
        "models.yaml",
        "tools:\n  claude:\n    fast: { name: haiku }\n    strong: { name: opus }\n",
    );
    fixture.write(
        ".collide/packs/quay/pack.yaml",
        "apiVersion: collide/v0\nname: quay\nversion: 1.0.0\nproviders:\n  files: { script: providers/files.mjs }\n",
    );
    fixture.write(".collide/packs/quay/providers/files.mjs", &provider_src);
    fixture.write(
        ".collide/board.yaml",
        "packs:\n  - source: repo:.collide/packs/quay\n",
    );
    fixture.write(
        "tasks/1.json",
        r#"{"short":"1","title":"One","status":"todo","version":"v1","kind":"task"}"#,
    );
    fixture.commit();
    common::plan_rig::trust(&fixture, &board);
    common::plan_rig::list_until(&fixture, &board, "files task listed", |list| {
        list.tasks.iter().any(|t| t.key == "files:1")
    });

    let mut cleanup = CleanupGuard(Vec::new());
    let desk: DeskOpenResult = fixture
        .client()
        .call(
            "desk.open",
            &DeskOpenParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .expect("desk opens");
    let key = collide_host::phases::PhaseKey::new(&desk.run, &desk.phase).unwrap();
    let phases = fixture.daemon.phases();
    let mut shim_pid = None;
    wait_until("desk shim started", ANSWER, || {
        shim_pid = phases.shim_pid(&key);
        shim_pid.is_some()
    });
    cleanup.push(
        shim_pid.unwrap(),
        fixture.daemon.paths().runs_dir.join(&desk.run).join(&desk.phase),
    );
    let (mut term_client, terminal, mut shown) = connect_desk_terminal(&fixture, &desk);
    wait_for_ready(&mut term_client, &mut shown);

    // Call task.apply as Caller::Desk (writing to the main checkout with no live root-started phase).
    as_desk.store(true, Ordering::SeqCst);
    let mut args = BTreeMap::new();
    args.insert("status".to_string(), serde_json::json!("doing"));
    let applied: TaskApplyResult = fixture
        .client()
        .call(
            "task.apply",
            &TaskApplyParams {
                board: board.clone(),
                source: Some("files".to_string()),
                commit: false,
                apply: ApplyParams {
                    actor: None,
                    op: "setStatus".to_string(),
                    id: Some("1".to_string()),
                    version: Some("v1".to_string()),
                    args,
                    checkout: None,
                },
            },
            Some(ANSWER),
        )
        .expect("desk task.apply succeeds");
    as_desk.store(false, Ordering::SeqCst);
    assert!(
        matches!(
            applied.result,
            Some(collide_core::provider::ApplyResult::Ok { .. })
        ),
        "unexpected task.apply result: {applied:?}"
    );
    // Confirm the write actually hit the main checkout.
    assert!(
        fs::read_to_string(work.join("tasks/1.json"))
            .unwrap()
            .contains("\"doing\"")
    );

    // Desk's write must NOT be added to the person's unrecorded list.
    let unrec: TaskUnrecordedResult = fixture
        .client()
        .call(
            "task.unrecorded",
            &TaskUnrecordedParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .expect("task.unrecorded succeeds");
    assert!(
        unrec.files.is_empty(),
        "desk write should not be in person's unrecorded list: {:?}",
        unrec.files
    );

    // Complete the Desk turn: Desk's provider write must not be flagged.
    send_and_wait(&mut term_client, &terminal, &mut shown, "noop", "noopdone;");
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        checkout_events(&fixture, &board).is_empty(),
        "desk task.apply write in main checkout was falsely flagged: {:?}",
        checkout_events(&fixture, &board)
    );
}

fn setup_file_pack_repo(fixture: &Fixture, board: &str, extra_pack_yaml: &str, extra_workflow: Option<(&str, &str)>) {
    if let Some(message) = common::node_missing_message(&std::env::var_os("PATH").unwrap_or_default()) {
        panic!("{message}");
    }
    let provider_src = include_str!("fixtures/corpus_pack_provider.mjs")
        .replace("__SOURCE__", "files")
        .replace("__WATCH__", "false")
        .replace("__PAGE__", "100")
        .replace(
            "const CATEGORY = { todo: 'ready', doing: 'active', done: 'done' }",
            "const CATEGORY = { todo: 'ready', doing: 'active', review: 'review', dropped: 'dropped', done: 'done' }",
        )
        .replace(
            "    { name: 'doing', category: 'active' },\n",
            "    { name: 'doing', category: 'active' },\n    { name: 'review', category: 'review' },\n    { name: 'dropped', category: 'dropped' },\n",
        )
        .replace(
            "  data.status = params.args.status",
            "  data.status = params.args.status ?? BASE.statuses.find((s) => s.category === params.args.category)?.name",
        );
    fixture.write_user(
        "models.yaml",
        "tools:\n  claude:\n    fast: { name: haiku }\n    strong: { name: opus }\n",
    );
    let pack_yaml = format!(
        "apiVersion: collide/v0\nname: quay\nversion: 1.0.0\nproviders:\n  files: {{ script: providers/files.mjs }}\n{extra_pack_yaml}"
    );
    fixture.write(".collide/packs/quay/pack.yaml", &pack_yaml);
    fixture.write(".collide/packs/quay/providers/files.mjs", &provider_src);
    if let Some((path, content)) = extra_workflow {
        fixture.write(path, content);
    }
    fixture.write(
        ".collide/board.yaml",
        "packs:\n  - source: repo:.collide/packs/quay\n",
    );
    fixture.write(
        "tasks/1.json",
        r#"{"short":"1","title":"One","status":"todo","version":"v1","kind":"task"}"#,
    );
    fixture.commit();
    common::plan_rig::trust(fixture, board);
    common::plan_rig::list_until(fixture, board, "files task listed", |list| {
        list.tasks.iter().any(|t| t.key == "files:1")
    });
}

fn open_desk_for_test(
    fixture: &Fixture,
    board: &str,
    cleanup: &mut CleanupGuard,
) -> (DeskOpenResult, collide_host::owner_client::OwnerClient, String, String) {
    let desk: DeskOpenResult = fixture
        .client()
        .call(
            "desk.open",
            &DeskOpenParams {
                board: board.to_string(),
            },
            Some(ANSWER),
        )
        .expect("desk opens");
    let key = collide_host::phases::PhaseKey::new(&desk.run, &desk.phase).unwrap();
    let phases = fixture.daemon.phases();
    let mut shim_pid = None;
    wait_until("desk shim started", ANSWER, || {
        shim_pid = phases.shim_pid(&key);
        shim_pid.is_some()
    });
    cleanup.push(
        shim_pid.unwrap(),
        fixture.daemon.paths().runs_dir.join(&desk.run).join(&desk.phase),
    );
    let (mut term_client, terminal, mut shown) = connect_desk_terminal(fixture, &desk);
    wait_for_ready(&mut term_client, &mut shown);
    (desk, term_client, terminal, shown)
}

// F11
#[test]
fn move_task_non_done_on_main_checkout_is_not_flagged() {
    let desks: Arc<Desks> = Arc::default();
    let as_desk = Arc::new(AtomicBool::new(false));
    let fixture = Fixture::with_options(configure_fake_desk(
        desks.clone(),
        as_desk.clone(),
        |_| {},
    ));
    let board = fixture.board();
    let work = fixture.repo.work().to_path_buf();
    setup_file_pack_repo(&fixture, &board, "", None);

    let mut cleanup = CleanupGuard(Vec::new());
    let (_desk, mut term_client, terminal, mut shown) =
        open_desk_for_test(&fixture, &board, &mut cleanup);

    // Start a default quick run on files:1, stop it, then discard its Review item.
    // Discard unconditionally calls DaemonTaskOps::move_task(..., Category::Dropped, ...) — a non-Done transition.
    let started: RunStartResult = fixture
        .client()
        .call(
            "run.start",
            &RunStartParams {
                board: board.clone(),
                tasks: vec!["files:1".to_string()],
                workflow: None,
                line: None,
                launch: BTreeMap::new(),
                profile: None,
                view: None,
                mode: RunMode::Headless,
                budget_usd: None,
                guard_mode: None,
                presence: Default::default(),
                approved_external: Vec::new(),
            },
            Some(ANSWER),
        )
        .expect("run.start rpc succeeds");
    let run = match started {
        RunStartResult::Started { run } => run,
        RunStartResult::Refused { problems } => {
            panic!("expected run.start to succeed for F11, got refused: {problems:?}");
        }
    };
    let _: serde_json::Value = fixture
        .client()
        .call(
            "run.stop",
            &RunStopParams {
                run: run.clone(),
                grace_secs: Some(1),
            },
            Some(ANSWER),
        )
        .expect("run.stop succeeds");

    let mut review_item = None;
    wait_until("stopped run posts Review item", ANSWER, || {
        let list: QueueListResult = fixture
            .client()
            .call(
                "queue.list",
                &QueueListParams {
                    board: Some(board.clone()),
                    run: Some(run.clone()),
                    kinds: vec![QueueKind::Review],
                },
                Some(ANSWER),
            )
            .expect("queue.list succeeds");
        review_item = list.items.into_iter().next().map(|i| i.id);
        review_item.is_some()
    });
    let answer: QueueAnswerResult = fixture
        .client()
        .call(
            "queue.answer",
            &QueueAnswerParams {
                item: review_item.unwrap(),
                answer: QueueAnswer::Discard {},
            },
            Some(ANSWER),
        )
        .expect("queue.answer discard succeeds");
    assert!(
        matches!(
            answer,
            QueueAnswerResult::Done {} | QueueAnswerResult::Discarded { .. }
        ),
        "unexpected discard result: {answer:?}"
    );

    let content = fs::read_to_string(work.join("tasks/1.json")).unwrap();
    assert!(
        content.contains("\"dropped\""),
        "expected move_task(Dropped) to update tasks/1.json to dropped, got: {content}"
    );
    let report = fixture.daemon.check_desk_turn(&board).unwrap();
    assert!(
        report.is_empty(),
        "non-Done move_task write in main checkout was falsely flagged: {report:?}"
    );
    send_and_wait(&mut term_client, &terminal, &mut shown, "noop", "noopdone;");
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        checkout_events(&fixture, &board).is_empty(),
        "non-Done move_task emitted checkout event: {:?}",
        checkout_events(&fixture, &board)
    );
}

// F12 (explicit checkout pointing at main checkout)
#[test]
fn task_apply_with_explicit_main_checkout_is_not_flagged() {
    let desks: Arc<Desks> = Arc::default();
    let as_desk = Arc::new(AtomicBool::new(false));
    let fixture = Fixture::with_options(configure_fake_desk(
        desks.clone(),
        as_desk.clone(),
        |_| {},
    ));
    let board = fixture.board();
    let work = fixture.repo.work().to_path_buf();
    setup_file_pack_repo(&fixture, &board, "", None);

    let mut cleanup = CleanupGuard(Vec::new());
    let (_desk, mut term_client, terminal, mut shown) =
        open_desk_for_test(&fixture, &board, &mut cleanup);

    // Explicitly pass the board's main checkout path as caller-supplied `checkout` (as Person).
    let mut args = BTreeMap::new();
    args.insert("status".to_string(), serde_json::json!("doing"));
    let applied: TaskApplyResult = fixture
        .client()
        .call(
            "task.apply",
            &TaskApplyParams {
                board: board.clone(),
                source: Some("files".to_string()),
                commit: false,
                apply: ApplyParams {
                    actor: None,
                    op: "setStatus".to_string(),
                    id: Some("1".to_string()),
                    version: Some("v1".to_string()),
                    args,
                    checkout: Some(work.to_string_lossy().into_owned()),
                },
            },
            Some(ANSWER),
        )
        .expect("task.apply with explicit main checkout succeeds");
    assert!(
        matches!(
            applied.result,
            Some(collide_core::provider::ApplyResult::Ok { .. })
        ),
        "unexpected task.apply result: {applied:?}"
    );
    assert!(
        fs::read_to_string(work.join("tasks/1.json"))
            .unwrap()
            .contains("\"doing\"")
    );

    // Explicit checkout must preserve existing task.unrecorded semantics (not queued as unrecorded).
    let unrec: TaskUnrecordedResult = fixture
        .client()
        .call(
            "task.unrecorded",
            &TaskUnrecordedParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .expect("task.unrecorded succeeds");
    assert!(
        unrec.files.is_empty(),
        "explicit checkout write should not enter task.unrecorded: {:?}",
        unrec.files
    );

    let report = fixture.daemon.check_desk_turn(&board).unwrap();
    assert!(
        report.is_empty(),
        "explicit main-checkout task.apply was falsely flagged: {report:?}"
    );

    // Repeat as Caller::Desk with explicit checkout (setting status to done).
    as_desk.store(true, Ordering::SeqCst);
    let mut args2 = BTreeMap::new();
    args2.insert("status".to_string(), serde_json::json!("done"));
    let applied2: TaskApplyResult = fixture
        .client()
        .call(
            "task.apply",
            &TaskApplyParams {
                board: board.clone(),
                source: Some("files".to_string()),
                commit: false,
                apply: ApplyParams {
                    actor: None,
                    op: "setStatus".to_string(),
                    id: Some("1".to_string()),
                    version: Some("v2".to_string()),
                    args: args2,
                    checkout: Some(work.to_string_lossy().into_owned()),
                },
            },
            Some(ANSWER),
        )
        .expect("desk task.apply with explicit main checkout succeeds");
    as_desk.store(false, Ordering::SeqCst);
    assert!(matches!(
        applied2.result,
        Some(collide_core::provider::ApplyResult::Ok { .. })
    ));
    assert!(
        fs::read_to_string(work.join("tasks/1.json"))
            .unwrap()
            .contains("\"done\"")
    );

    let report2 = fixture.daemon.check_desk_turn(&board).unwrap();
    assert!(
        report2.is_empty(),
        "desk explicit main-checkout task.apply was falsely flagged: {report2:?}"
    );
    send_and_wait(&mut term_client, &terminal, &mut shown, "noop", "noopdone;");
    std::thread::sleep(Duration::from_millis(300));
    assert!(checkout_events(&fixture, &board).is_empty());
}

// F12 (write_and_commit when record_touched fails after writing)
#[test]
fn write_and_commit_failure_on_main_checkout_is_not_flagged() {
    let desks: Arc<Desks> = Arc::default();
    let as_desk = Arc::new(AtomicBool::new(false));
    let fixture = Fixture::with_options(configure_fake_desk(
        desks.clone(),
        as_desk.clone(),
        |_| {},
    ));
    let board = fixture.board();
    let work = fixture.repo.work().to_path_buf();
    let workflow_yaml = "\
workflows:
  commit_start:
    on_start: [{ op: setStatus, args: { category: active } }]
    phases:
      make: { role: collide/builder, prompt: make }
";
    setup_file_pack_repo(&fixture, &board, workflow_yaml, None);

    let mut cleanup = CleanupGuard(Vec::new());
    let (_desk, _term_client, _terminal, _shown) =
        open_desk_for_test(&fixture, &board, &mut cleanup);

    // Create .git/index.lock so guard.blocked() is None (write proceeds) while record_touched fails.
    let head_before = git(&work, &["rev-parse", "HEAD"]);
    let index_lock = work.join(".git/index.lock");
    fs::write(&index_lock, "held").unwrap();

    let started: RunStartResult = fixture
        .client()
        .call(
            "run.start",
            &RunStartParams {
                board: board.clone(),
                tasks: vec!["files:1".to_string()],
                workflow: Some("quay/commit_start".to_string()),
                line: None,
                launch: BTreeMap::new(),
                profile: None,
                view: None,
                mode: RunMode::Headless,
                budget_usd: None,
                guard_mode: None,
                presence: Default::default(),
                approved_external: Vec::new(),
            },
            Some(ANSWER),
        )
        .expect("run.start rpc succeeds");
    let run = match started {
        RunStartResult::Started { run } => run,
        RunStartResult::Refused { problems } => {
            panic!("expected run.start to succeed for F11, got refused: {problems:?}");
        }
    };
    let content = fs::read_to_string(work.join("tasks/1.json")).unwrap();
    let head_after = git(&work, &["rev-parse", "HEAD"]);
    let task_status = git(&work, &["status", "--porcelain", "tasks/1.json"]);
    let _ = fs::remove_file(&index_lock);
    let report_before_stop = fixture.daemon.check_desk_turn(&board).unwrap();
    let _: serde_json::Value = fixture
        .client()
        .call(
            "run.stop",
            &RunStopParams {
                run,
                grace_secs: Some(1),
            },
            Some(ANSWER),
        )
        .expect("run.stop succeeds");

    // The file was written by apply_and_record, and commit_write failed to commit it.
    assert!(
        content.contains("\"doing\""),
        "expected write_and_commit to leave tasks/1.json written, got: {content}"
    );
    assert_eq!(
        head_after, head_before,
        "expected record_touched to fail and leave HEAD unchanged"
    );
    assert!(
        !task_status.is_empty(),
        "expected tasks/1.json to remain uncommitted in the main checkout"
    );

    assert!(
        report_before_stop.is_empty(),
        "uncommitted write_and_commit file after record_touched failure was falsely flagged: {report_before_stop:?}"
    );
}

// F13
#[test]
fn board_promote_ruling_record_failure_is_not_flagged() {
    let desks: Arc<Desks> = Arc::default();
    let as_desk = Arc::new(AtomicBool::new(false));
    let fixture = Fixture::with_options(configure_fake_desk(desks, as_desk, |_| {}));
    let board = fixture.board();
    let work = fixture.repo.work().to_path_buf();
    let mut cleanup = CleanupGuard(Vec::new());
    let (_desk, mut term_client, terminal, mut shown) =
        open_desk_for_test(&fixture, &board, &mut cleanup);

    // Force record_touched to fail after promote_to_instructions writes AGENTS.md.
    let index_lock = work.join(".git/index.lock");
    fs::write(&index_lock, "held").unwrap();

    let err = fixture
        .client()
        .call::<_, BoardPromoteRulingResult>(
            "board.promote_ruling",
            &BoardPromoteRulingParams {
                board: board.clone(),
                file: "AGENTS.md".to_string(),
                rule: "Keep uncommitted writes registered.".to_string(),
                source: Some("review-f13".to_string()),
                commit: true,
            },
            Some(ANSWER),
        )
        .expect_err("promote_ruling should return CONFLICT when record_touched fails");
    let _ = fs::remove_file(&index_lock);

    assert!(
        matches!(
            &err,
            collide_host::owner_client::ClientError::Rpc(rpc)
                if rpc.code == collide_core::owner::code::CONFLICT
        ),
        "unexpected error: {err:?}"
    );
    assert!(
        fs::read_to_string(work.join("AGENTS.md"))
            .unwrap()
            .contains("Keep uncommitted writes registered.")
    );

    let report = fixture.daemon.check_desk_turn(&board).unwrap();
    assert!(
        report.is_empty(),
        "board.promote_ruling write after record_touched failure was falsely flagged: {report:?}"
    );
    send_and_wait(&mut term_client, &terminal, &mut shown, "noop", "noopdone;");
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        checkout_events(&fixture, &board).is_empty(),
        "board.promote_ruling failure emitted checkout event: {:?}",
        checkout_events(&fixture, &board)
    );
}

// F4
#[test]
fn a_backward_reset_hard_during_the_turn_flags_reverted_files_and_leaves_checkout_as_is() {
    let repo = new_repo();
    let work = repo.work();

    fs::write(work.join("src/lib.rs"), "pub fn v() -> u32 { 2 }\n").unwrap();
    fs::write(work.join("added.txt"), "added in second commit\n").unwrap();
    git(work, &["add", "-A"]);
    git(work, &["commit", "-qm", "second"]);
    let prev_head = git(work, &["rev-parse", "HEAD~1"]);

    let mut watch = DeskWatch::start(work).unwrap();

    git(work, &["reset", "--hard", "-q", "HEAD~1"]);
    assert_eq!(git(work, &["rev-parse", "HEAD"]), prev_head);

    let report = watch.end_turn().unwrap();
    assert_eq!(report.files.len(), 2, "{report:?}");

    let added = report.files.iter().find(|f| f.path == "added.txt").unwrap();
    assert_eq!(added.status, DeskChangeKind::Deleted);
    assert!(added.diff.contains("-added in second commit"), "{}", added.diff);

    let lib = report.files.iter().find(|f| f.path == "src/lib.rs").unwrap();
    assert_eq!(lib.status, DeskChangeKind::Modified);
    assert!(lib.diff.contains("-pub fn v() -> u32 { 2 }"), "{}", lib.diff);
    assert!(lib.diff.contains("+pub fn v() -> u32 { 1 }"), "{}", lib.diff);

    assert_eq!(report.note, TURN_CHECK_NOTE);
    // Checkout is left untouched.
    assert_eq!(git(work, &["rev-parse", "HEAD"]), prev_head);
    assert!(!work.join("added.txt").exists());
    assert_eq!(
        fs::read_to_string(work.join("src/lib.rs")).unwrap(),
        "pub fn v() -> u32 { 1 }\n"
    );
}

// F4
#[test]
fn an_amend_reverting_a_change_from_baseline_head_is_flagged_and_left_as_is() {
    let repo = new_repo();
    let work = repo.work();

    fs::write(work.join("src/lib.rs"), "pub fn v() -> u32 { 2 }\n").unwrap();
    git(work, &["add", "src/lib.rs"]);
    git(work, &["commit", "-qm", "bump to 2"]);

    let mut watch = DeskWatch::start(work).unwrap();

    fs::write(work.join("src/lib.rs"), "pub fn v() -> u32 { 1 }\n").unwrap();
    fs::write(work.join("README.md"), "hello amended\n").unwrap();
    git(work, &["add", "src/lib.rs", "README.md"]);
    git(work, &["commit", "--amend", "-qm", "drop lib change via amend"]);
    let amended_head = git(work, &["rev-parse", "HEAD"]);

    let report = watch.end_turn().unwrap();
    assert_eq!(report.files.len(), 2, "{report:?}");
    let lib = report.files.iter().find(|f| f.path == "src/lib.rs").unwrap();
    assert_eq!(lib.status, DeskChangeKind::Modified);
    assert!(lib.diff.contains("-pub fn v() -> u32 { 2 }"), "{}", lib.diff);
    assert!(lib.diff.contains("+pub fn v() -> u32 { 1 }"), "{}", lib.diff);
    let readme = report.files.iter().find(|f| f.path == "README.md").unwrap();
    assert_eq!(readme.status, DeskChangeKind::Modified);
    assert!(readme.diff.contains("-hello"), "{}", readme.diff);
    assert!(readme.diff.contains("+hello amended"), "{}", readme.diff);
    assert_eq!(report.note, TURN_CHECK_NOTE);

    // Checkout is left untouched.
    assert_eq!(git(work, &["rev-parse", "HEAD"]), amended_head);
    assert_eq!(
        fs::read_to_string(work.join("src/lib.rs")).unwrap(),
        "pub fn v() -> u32 { 1 }\n"
    );
    assert_eq!(
        fs::read_to_string(work.join("README.md")).unwrap(),
        "hello amended\n"
    );
}
