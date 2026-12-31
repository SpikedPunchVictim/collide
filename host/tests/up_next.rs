//! End-to-end daemon tests for Up next lists (0.11, Up next; revision 21; ts-0469-gy).

mod common;

use collide_core::change::{Actor, ActorKind};
use collide_core::events::{EventBody, StepKind, StepResult};
use collide_core::non_empty::NonEmpty;
use collide_core::owner::{
    AnswerKind, GroupItemStateWire, GroupListParams, GroupListResult, Notice, QueueAnswer,
    QueueAnswerParams, QueueAnswerResult, QueueChanged, QueueKind, QueueListParams,
    QueueListResult, RunStopParams, TaskApplyParams, TaskApplyResult, UpNextAddParams,
    UpNextAddedBy, UpNextAdvanceParams, UpNextEntryResult, UpNextKind, UpNextListParams,
    UpNextListResult, UpNextMoveParams, UpNextRemoveParams, UpNextResumeParams,
    UpNextSetOptionsParams, UpNextSkipParams, UpNextStatus, code,
};
use collide_core::provider::{ApplyParams, ApplyResult};
use collide_core::state::RunState;
use collide_host::auth::ProcessTree;
use collide_host::group_run::{GroupItemState, GroupState, GroupTask};
use collide_host::owner_client::ClientError;
use collide_host::up_next::UpNext;
use common::config_fixture::Fixture;
use common::subscriber::{Next, Stream};
use common::{StopsAtThisTest, clean_shell_with_path, write_executable};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

#[derive(Default, Clone)]
struct Spoof {
    run: Option<String>,
    desk: bool,
}

struct SpoofTree {
    inner: StopsAtThisTest,
    spoof: Arc<Mutex<Spoof>>,
}

impl ProcessTree for SpoofTree {
    fn parent(&self, pid: u32) -> Option<u32> {
        self.inner.parent(pid)
    }

    fn run_marker(&self, pid: u32) -> Option<String> {
        if pid == std::process::id() {
            return self.spoof.lock().unwrap().run.clone();
        }
        self.inner.run_marker(pid)
    }

    fn is_desk(&self, pid: u32) -> bool {
        if pid == std::process::id() && self.spoof.lock().unwrap().desk {
            return true;
        }
        self.inner.is_desk(pid)
    }

    fn is_app(&self, pid: u32) -> bool {
        self.inner.is_app(pid)
    }
}

fn setup() -> (Fixture, Arc<Mutex<Spoof>>) {
    let spoof = Arc::new(Mutex::new(Spoof::default()));
    let spoof_for_tree = spoof.clone();
    let fixture = Fixture::with_options(move |opts| {
        opts.process_tree = Some(Arc::new(SpoofTree {
            inner: StopsAtThisTest::new(),
            spoof: spoof_for_tree,
        }));
    });
    (fixture, spoof)
}

#[test]
fn person_manages_list_and_agents_are_refused_every_up_next_method() {
    let (fixture, spoof) = setup();
    let board = fixture.board();
    let mut client = fixture.client();

    // Person adds two entries; each records `added_by = person`.
    let e1: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:a".into()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(e1.entry.added_by, UpNextAddedBy::Person);
    assert_eq!(e1.entry.status, UpNextStatus::Pending);

    let e2: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:b".into()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();

    // Separate board has its own empty list.
    let other: UpNextListResult = client
        .call(
            "up_next.list",
            &UpNextListParams {
                board: "other-board".into(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(other.list.entries.is_empty());

    // Reorder e2 before e1.
    let moved: UpNextListResult = client
        .call(
            "up_next.move",
            &UpNextMoveParams {
                board: board.clone(),
                id: e2.entry.id.clone(),
                position: 0,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        moved
            .list
            .entries
            .iter()
            .map(|e| e.id.as_str())
            .collect::<Vec<_>>(),
        vec![e2.entry.id.as_str(), e1.entry.id.as_str()]
    );

    // Toggle overlap and cap.
    let opted: UpNextListResult = client
        .call(
            "up_next.set_options",
            &UpNextSetOptionsParams {
                board: board.clone(),
                overlap: Some(true),
                cap: Some(3),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(opted.list.overlap);
    assert_eq!(opted.list.cap, 3);

    // Both a run agent and the Desk are refused every up_next method with NOT_PERMITTED.
    for as_agent in [
        Spoof {
            run: Some("run-99".into()),
            desk: false,
        },
        Spoof {
            run: None,
            desk: true,
        },
    ] {
        *spoof.lock().unwrap() = as_agent;
        let mut agent_client = fixture.client();
        macro_rules! assert_refused {
            ($method:expr, $params:expr) => {
                let err = agent_client.call::<_, serde_json::Value>($method, &$params, Some(ANSWER));
                assert!(
                    matches!(err, Err(ClientError::Rpc(ref e)) if e.code == code::NOT_PERMITTED),
                    "{} should be refused to agent, got {err:?}",
                    $method
                );
            };
        }
        assert_refused!(
            "up_next.add",
            UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:c".into()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            }
        );
        assert_refused!(
            "up_next.list",
            UpNextListParams {
                board: board.clone(),
            }
        );
        assert_refused!(
            "up_next.move",
            UpNextMoveParams {
                board: board.clone(),
                id: e1.entry.id.clone(),
                position: 0,
            }
        );
        assert_refused!(
            "up_next.remove",
            UpNextRemoveParams {
                board: board.clone(),
                id: e1.entry.id.clone(),
            }
        );
        assert_refused!(
            "up_next.set_options",
            UpNextSetOptionsParams {
                board: board.clone(),
                overlap: Some(false),
                cap: None,
            }
        );
        assert_refused!(
            "up_next.resume",
            UpNextResumeParams {
                board: board.clone(),
                id: None,
            }
        );
        assert_refused!(
            "up_next.skip",
            UpNextSkipParams {
                board: board.clone(),
                id: None,
            }
        );
        assert_refused!(
            "up_next.advance",
            UpNextAdvanceParams {
                board: board.clone(),
            }
        );
    }
    *spoof.lock().unwrap() = Spoof::default();

    // Person removes e1.
    let removed: UpNextListResult = client
        .call(
            "up_next.remove",
            &UpNextRemoveParams {
                board: board.clone(),
                id: e1.entry.id.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(removed.list.entries.len(), 1);
    assert_eq!(removed.list.entries[0].id, e2.entry.id);
}

#[test]
fn refused_start_pauses_list_with_queue_item_survives_restart_and_answers_clear_it() {
    let (fixture, _) = setup();
    let board = fixture.board();
    let mut client = fixture.client();

    // Add two nonexistent tasks so advancing refuses the first one.
    let e1: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:missing-1".into()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let e2: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:missing-2".into()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();

    let advanced: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(advanced.list.paused);
    assert_eq!(advanced.list.paused_entry.as_deref(), Some(e1.entry.id.as_str()));
    assert_eq!(advanced.list.entries[0].status, UpNextStatus::Paused);
    assert_eq!(advanced.list.entries[1].status, UpNextStatus::Pending);

    // Queue exposes the UpNextPaused item with Resume, Proceed (skip), Discard (remove).
    let q: QueueListResult = client
        .call(
            "queue.list",
            &QueueListParams {
                board: Some(board.clone()),
                run: None,
                kinds: vec![QueueKind::UpNextPaused],
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(q.items.len(), 1);
    let q_id = q.items[0].id.clone();
    assert_eq!(q.items[0].kind, QueueKind::UpNextPaused);
    assert_eq!(
        q.items[0].answers,
        vec![AnswerKind::Resume, AnswerKind::Proceed, AnswerKind::Discard]
    );

    // Restart the daemon: both the paused list and the Queue item survive intact.
    drop(client);
    let restarted = fixture.restart(|_| {});
    let mut client = restarted.client();

    let after_restart: UpNextListResult = client
        .call(
            "up_next.list",
            &UpNextListParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(after_restart.list.paused);
    assert_eq!(after_restart.list.entries.len(), 2);
    assert_eq!(after_restart.list.entries[0].status, UpNextStatus::Paused);
    assert_eq!(after_restart.list.entries[1].status, UpNextStatus::Pending);

    let q_after: QueueListResult = client
        .call(
            "queue.list",
            &QueueListParams {
                board: Some(board.clone()),
                run: None,
                kinds: vec![QueueKind::UpNextPaused],
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(q_after.items.len(), 1);
    assert_eq!(q_after.items[0].id, q_id);

    // Answer Resume via queue.answer -> clears pause and resets e1 to pending.
    let ans: QueueAnswerResult = client
        .call(
            "queue.answer",
            &QueueAnswerParams {
                item: q_id.clone(),
                answer: QueueAnswer::Resume {},
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(ans, QueueAnswerResult::Done {});

    let resumed: UpNextListResult = client
        .call(
            "up_next.list",
            &UpNextListParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(!resumed.list.paused);
    assert_eq!(resumed.list.entries[0].status, UpNextStatus::Pending);

    // Advance pauses e1 again; answer Proceed (skip) -> marks e1 skipped and clears pause.
    let _: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    let _: QueueAnswerResult = client
        .call(
            "queue.answer",
            &QueueAnswerParams {
                item: q_id.clone(),
                answer: QueueAnswer::Proceed {},
            },
            Some(ANSWER),
        )
        .unwrap();
    let skipped: UpNextListResult = client
        .call(
            "up_next.list",
            &UpNextListParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(!skipped.list.paused);
    assert_eq!(skipped.list.entries[0].status, UpNextStatus::Skipped);

    // Advance pauses e2; answer Discard (remove) -> removes e2 and clears pause.
    let _: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    let _: QueueAnswerResult = client
        .call(
            "queue.answer",
            &QueueAnswerParams {
                item: q_id,
                answer: QueueAnswer::Discard {},
            },
            Some(ANSWER),
        )
        .unwrap();
    let removed: UpNextListResult = client
        .call(
            "up_next.list",
            &UpNextListParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(!removed.list.paused);
    assert_eq!(removed.list.entries.len(), 1);
    assert_ne!(removed.list.entries[0].id, e2.entry.id);
}

#[test]
fn collide_next_cli_works_for_person() {
    let (fixture, _) = setup();
    let board = fixture.board();
    let daemon_root = fixture
        .log_file()
        .parent()
        .and_then(|p| p.parent())
        .expect("daemon root above data/daemon.log");
    let bin = env!("CARGO_BIN_EXE_collide");

    let run_cli = |args: &[&str]| {
        Command::new(bin)
            .args(args)
            .env_clear()
            .env("PATH", common::SYSTEM_PATH)
            .env("HOME", fixture.home())
            .env("COLLIDE_DAEMON_ROOT", daemon_root)
            .output()
            .expect("run collide next")
    };

    let add1 = run_cli(&["next", "add", "scratch:one", "--board", &board, "--json"]);
    assert!(
        add1.status.success(),
        "add1 failed: {}",
        String::from_utf8_lossy(&add1.stderr)
    );
    let e1: UpNextEntryResult = serde_json::from_slice(&add1.stdout).unwrap();
    assert_eq!(e1.entry.added_by, UpNextAddedBy::Person);

    let add2 = run_cli(&["next", "add", "scratch:two", "--board", &board, "--json"]);
    assert!(add2.status.success());
    let e2: UpNextEntryResult = serde_json::from_slice(&add2.stdout).unwrap();

    let mv = run_cli(&["next", "move", &e2.entry.id, "0", "--board", &board, "--json"]);
    assert!(mv.status.success());
    let moved: UpNextListResult = serde_json::from_slice(&mv.stdout).unwrap();
    assert_eq!(moved.list.entries[0].id, e2.entry.id);

    let ls = run_cli(&["next", "list", "--board", &board]);
    assert!(ls.status.success());
    let stdout = String::from_utf8_lossy(&ls.stdout);
    assert!(stdout.contains("scratch:two") && stdout.contains("by person"), "{stdout}");

    let rm = run_cli(&["next", "remove", &e1.entry.id, "--board", &board, "--json"]);
    assert!(rm.status.success());
    let after: UpNextListResult = serde_json::from_slice(&rm.stdout).unwrap();
    assert_eq!(after.list.entries.len(), 1);
    assert_eq!(after.list.entries[0].id, e2.entry.id);
}

fn record_run_transition(fixture: &Fixture, run: &str, from: Option<RunState>, to: RunState) {
    fixture
        .daemon
        .phases()
        .append_event(
            Actor {
                kind: ActorKind::Workflow,
                run: Some(run.to_string()),
                phase: None,
            },
            EventBody::RunTransition {
                run: run.to_string(),
                from,
                to,
            },
        )
        .unwrap();
}

fn record_step_outcome(fixture: &Fixture, run: &str, kind: StepKind, detail: &str) {
    fixture
        .daemon
        .phases()
        .append_event(
            Actor {
                kind: ActorKind::Workflow,
                run: Some(run.to_string()),
                phase: None,
            },
            EventBody::StepOutcome {
                step: format!("step-{run}"),
                kind,
                result: StepResult::Succeeded,
                detail: detail.to_string(),
            },
        )
        .unwrap();
}

fn ended_state() -> RunState {
    RunState::Ended {
        outcome: NonEmpty::new("done").unwrap(),
    }
}

fn head_sha(fixture: &Fixture) -> String {
    fixture.repo.git(&["rev-parse", "HEAD"]).trim().to_string()
}

fn groups_file(fixture: &Fixture) -> std::path::PathBuf {
    fixture.daemon.paths().runs_dir.with_file_name("groups.json")
}

fn write_groups(fixture: &Fixture, groups: &[serde_json::Value]) {
    let path = groups_file(fixture);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, serde_json::to_vec_pretty(groups).unwrap()).unwrap();
}

fn read_groups(fixture: &Fixture) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(groups_file(fixture)).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn next_queue_changed(stream: &mut Stream) -> QueueChanged {
    loop {
        match stream.next(Duration::from_secs(5)) {
            Next::Notice(Notice::QueueChanged(changed)) => return changed,
            Next::Notice(_) => continue,
            other => panic!("expected queue.changed notice, got {other:?}"),
        }
    }
}

#[test]
fn last_merge_commit_and_landed_single_task_advances_to_next() {
    let (fixture, _) = setup();
    let board = fixture.board();
    let mut client = fixture.client();
    let head = head_sha(&fixture);

    let e1: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:landed-1".into()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let e2: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:missing-next".into()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();

    let svc = UpNext::new(fixture.daemon.store());
    svc.mark_running(&board, &e1.entry.id, Some("run-landed-1"), None, 10)
        .unwrap();
    record_run_transition(&fixture, "run-landed-1", None, RunState::Running {});
    record_run_transition(
        &fixture,
        "run-landed-1",
        Some(RunState::Running {}),
        ended_state(),
    );
    // No integrate outcome yet -> None.
    assert_eq!(
        fixture
            .daemon
            .store()
            .last_merge_commit("run-landed-1")
            .unwrap(),
        None
    );

    record_step_outcome(&fixture, "run-landed-1", StepKind::Integrate, &head);
    assert_eq!(
        fixture
            .daemon
            .store()
            .last_merge_commit("run-landed-1")
            .unwrap(),
        Some(head.clone())
    );

    let advanced: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(advanced.list.entries[0].id, e1.entry.id);
    assert_eq!(advanced.list.entries[0].status, UpNextStatus::Landed);
    assert_eq!(
        advanced.list.entries[0].merge_commit.as_deref(),
        Some(head.as_str())
    );
    // Advancing moved on to e2 (which pauses on refusal because it does not exist).
    assert!(advanced.list.paused);
    assert_eq!(advanced.list.paused_entry.as_deref(), Some(e2.entry.id.as_str()));
    assert_eq!(advanced.list.entries[1].status, UpNextStatus::Paused);
}

#[test]
fn discarded_single_task_run_pauses_list_with_queue_item() {
    let (fixture, _) = setup();
    let board = fixture.board();
    let mut client = fixture.client();

    let e1: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:disc".into()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let svc = UpNext::new(fixture.daemon.store());
    svc.mark_running(&board, &e1.entry.id, Some("run-disc-1"), None, 10)
        .unwrap();
    record_run_transition(&fixture, "run-disc-1", None, RunState::Running {});
    record_run_transition(
        &fixture,
        "run-disc-1",
        Some(RunState::Running {}),
        ended_state(),
    );
    record_step_outcome(&fixture, "run-disc-1", StepKind::Discard, "discarded");

    let advanced: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(advanced.list.paused);
    assert_eq!(advanced.list.paused_entry.as_deref(), Some(e1.entry.id.as_str()));
    assert_eq!(advanced.list.paused_reason.as_deref(), Some("run discarded"));

    let q: QueueListResult = client
        .call(
            "queue.list",
            &QueueListParams {
                board: Some(board.clone()),
                run: None,
                kinds: vec![QueueKind::UpNextPaused],
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(q.items.len(), 1);
    assert_eq!(q.items[0].id, format!("up-next:{board}"));
    assert_eq!(q.items[0].detail.as_deref(), Some("run discarded"));
}

#[test]
fn group_entry_reconciles_merges_advances_past_cap_interacts_with_group_advance_and_pauses_on_stop() {
    let (fixture, _) = setup();
    let board = fixture.board();
    let mut client = fixture.client();
    let head = head_sha(&fixture);
    let svc = UpNext::new(fixture.daemon.store());

    // Case A: Ended run waiting for review is NOT falsely marked unmerged by group.advance or up_next.advance;
    // once merged onto HEAD, group.advance records Merged and up_next.advance lands the entry.
    let e_land: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:gl1".into()],
                kind: Some(UpNextKind::Group),
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let mut land_state = GroupState::plan(
        vec![GroupTask {
            key: "scratch:gl1".into(),
            status: "ready".into(),
            blocked_by: vec![],
        }],
        1,
    )
    .unwrap();
    land_state.mark_running("scratch:gl1", "run-gl1".into());
    write_groups(
        &fixture,
        &[serde_json::json!({
            "id": "grp-land",
            "board": board,
            "state": land_state,
        })],
    );
    svc.mark_running(&board, &e_land.entry.id, None, Some("grp-land"), 10)
        .unwrap();
    record_run_transition(&fixture, "run-gl1", None, RunState::Running {});
    record_run_transition(
        &fixture,
        "run-gl1",
        Some(RunState::Running {}),
        ended_state(),
    );

    let g_wait: GroupListResult = client
        .call("group.advance", &GroupListParams {}, Some(ANSWER))
        .unwrap();
    assert_eq!(
        g_wait.groups[0].states.get("scratch:gl1"),
        Some(&GroupItemStateWire::Running {
            run: "run-gl1".into()
        })
    );

    let u_wait: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(!u_wait.list.paused);
    assert_eq!(u_wait.list.entries[0].status, UpNextStatus::Running);

    record_step_outcome(&fixture, "run-gl1", StepKind::Integrate, &head);
    let g_merged: GroupListResult = client
        .call("group.advance", &GroupListParams {}, Some(ANSWER))
        .unwrap();
    assert_eq!(
        g_merged.groups[0].states.get("scratch:gl1"),
        Some(&GroupItemStateWire::Merged {
            commit: head.clone()
        })
    );
    let u_landed: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(u_landed.list.entries[0].status, UpNextStatus::Landed);
    assert_eq!(
        u_landed.list.entries[0].merge_commit.as_deref(),
        Some(head.as_str())
    );

    // Case B: Group with cap=1 advances past cap once member 1 merges (missing member 2 pauses on refusal
    // while leaving member 1 Merged and member 2 Pending).
    let e_cap: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:gc1".into(), "scratch:gc2".into()],
                kind: Some(UpNextKind::Group),
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let mut cap_state = GroupState::plan(
        vec![
            GroupTask {
                key: "scratch:gc1".into(),
                status: "ready".into(),
                blocked_by: vec![],
            },
            GroupTask {
                key: "scratch:gc2".into(),
                status: "ready".into(),
                blocked_by: vec![],
            },
        ],
        1,
    )
    .unwrap();
    cap_state.mark_running("scratch:gc1", "run-gc1".into());
    write_groups(
        &fixture,
        &[serde_json::json!({
            "id": "grp-cap",
            "board": board,
            "state": cap_state,
        })],
    );
    svc.mark_running(&board, &e_cap.entry.id, None, Some("grp-cap"), 20)
        .unwrap();
    record_run_transition(&fixture, "run-gc1", None, RunState::Running {});
    record_run_transition(
        &fixture,
        "run-gc1",
        Some(RunState::Running {}),
        ended_state(),
    );
    record_step_outcome(&fixture, "run-gc1", StepKind::Integrate, &head);

    let u_cap: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(u_cap.list.paused);
    assert_eq!(u_cap.list.paused_entry.as_deref(), Some(e_cap.entry.id.as_str()));
    assert!(
        u_cap
            .list
            .paused_reason
            .as_deref()
            .is_some_and(|r| r.starts_with("refused:")),
        "expected refusal for gc2, got {:?}",
        u_cap.list.paused_reason
    );
    let persisted = read_groups(&fixture);
    let restored: GroupState = serde_json::from_value(persisted[0]["state"].clone()).unwrap();
    assert_eq!(
        restored.states.get("scratch:gc1"),
        Some(&GroupItemState::Merged {
            commit: head.clone()
        })
    );
    assert_eq!(
        restored.states.get("scratch:gc2"),
        Some(&GroupItemState::Pending)
    );

    // Clear e_cap and verify Case C: stopped group member pauses the list with "run stopped".
    let _: UpNextListResult = client
        .call(
            "up_next.skip",
            &UpNextSkipParams {
                board: board.clone(),
                id: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let e_stop: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:gs1".into()],
                kind: Some(UpNextKind::Group),
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let mut stop_state = GroupState::plan(
        vec![GroupTask {
            key: "scratch:gs1".into(),
            status: "ready".into(),
            blocked_by: vec![],
        }],
        1,
    )
    .unwrap();
    stop_state.mark_running("scratch:gs1", "run-gs1".into());
    write_groups(
        &fixture,
        &[serde_json::json!({
            "id": "grp-stop",
            "board": board,
            "state": stop_state,
        })],
    );
    svc.mark_running(&board, &e_stop.entry.id, None, Some("grp-stop"), 30)
        .unwrap();
    record_run_transition(&fixture, "run-gs1", None, RunState::Running {});
    record_run_transition(
        &fixture,
        "run-gs1",
        Some(RunState::Running {}),
        RunState::Stopped {},
    );
    let u_stop: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(u_stop.list.paused);
    assert_eq!(u_stop.list.paused_reason.as_deref(), Some("run stopped"));

    // Case D: discarded group member pauses the list with "run discarded".
    let _: UpNextListResult = client
        .call(
            "up_next.skip",
            &UpNextSkipParams {
                board: board.clone(),
                id: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let e_disc: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:gd1".into()],
                kind: Some(UpNextKind::Group),
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let mut disc_state = GroupState::plan(
        vec![GroupTask {
            key: "scratch:gd1".into(),
            status: "ready".into(),
            blocked_by: vec![],
        }],
        1,
    )
    .unwrap();
    disc_state.mark_running("scratch:gd1", "run-gd1".into());
    write_groups(
        &fixture,
        &[serde_json::json!({
            "id": "grp-disc",
            "board": board,
            "state": disc_state,
        })],
    );
    svc.mark_running(&board, &e_disc.entry.id, None, Some("grp-disc"), 40)
        .unwrap();
    record_run_transition(&fixture, "run-gd1", None, RunState::Running {});
    record_run_transition(
        &fixture,
        "run-gd1",
        Some(RunState::Running {}),
        ended_state(),
    );
    record_step_outcome(&fixture, "run-gd1", StepKind::Discard, "discarded");
    let u_disc: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(u_disc.list.paused);
    assert_eq!(u_disc.list.paused_reason.as_deref(), Some("run discarded"));
}

#[test]
fn queue_changed_notices_include_up_next_paused_count_and_deltas() {
    let (fixture, _) = setup();
    let board = fixture.board();
    let q_id = format!("up-next:{board}");
    let mut client = fixture.client();
    let mut stream = Stream::connect(fixture.daemon.paths());
    stream.subscribe(None);

    let _: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:q1".into()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let e2: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:q2".into()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();

    // Pause via up_next.advance -> added + count 1.
    let _: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        next_queue_changed(&mut stream),
        QueueChanged {
            count: 1,
            added: vec![q_id.clone()],
            removed: vec![],
        }
    );

    // Clear via queue.answer Resume -> removed + count 0.
    let _: QueueAnswerResult = client
        .call(
            "queue.answer",
            &QueueAnswerParams {
                item: q_id.clone(),
                answer: QueueAnswer::Resume {},
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        next_queue_changed(&mut stream),
        QueueChanged {
            count: 0,
            added: vec![],
            removed: vec![q_id.clone()],
        }
    );

    // Pause again, clear via up_next.resume.
    let _: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(next_queue_changed(&mut stream).count, 1);
    let _: UpNextListResult = client
        .call(
            "up_next.resume",
            &UpNextResumeParams {
                board: board.clone(),
                id: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        next_queue_changed(&mut stream),
        QueueChanged {
            count: 0,
            added: vec![],
            removed: vec![q_id.clone()],
        }
    );

    // Pause again, clear via up_next.skip.
    let _: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(next_queue_changed(&mut stream).count, 1);
    let _: UpNextListResult = client
        .call(
            "up_next.skip",
            &UpNextSkipParams {
                board: board.clone(),
                id: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        next_queue_changed(&mut stream),
        QueueChanged {
            count: 0,
            added: vec![],
            removed: vec![q_id.clone()],
        }
    );

    // Pause e2, clear via up_next.remove.
    let _: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(next_queue_changed(&mut stream).count, 1);
    let _: UpNextListResult = client
        .call(
            "up_next.remove",
            &UpNextRemoveParams {
                board,
                id: e2.entry.id,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        next_queue_changed(&mut stream),
        QueueChanged {
            count: 0,
            added: vec![],
            removed: vec![q_id],
        }
    );
}

#[test]
fn resuming_partially_refused_group_preserves_group_id_and_skips_already_running_task() {
    let (fixture, _) = setup();
    let board = fixture.board();
    let mut client = fixture.client();
    let svc = UpNext::new(fixture.daemon.store());

    let e1: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec!["scratch:keep".into(), "scratch:retry".into()],
                kind: Some(UpNextKind::Group),
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();

    // Exact state left after task 1 started and task 2 was refused:
    // task 1 is Running in grp-partial, task 2 is Pending, and the entry is paused with group_id set.
    let mut state = GroupState::plan(
        vec![
            GroupTask {
                key: "scratch:keep".into(),
                status: "ready".into(),
                blocked_by: vec![],
            },
            GroupTask {
                key: "scratch:retry".into(),
                status: "ready".into(),
                blocked_by: vec![],
            },
        ],
        2,
    )
    .unwrap();
    state.mark_running("scratch:keep", "run-keep-1".into());
    write_groups(
        &fixture,
        &[serde_json::json!({
            "id": "grp-partial",
            "board": board,
            "state": state,
        })],
    );
    svc.mark_running(&board, &e1.entry.id, None, Some("grp-partial"), 10)
        .unwrap();
    let seq = collide_host::up_next::parse_entry_id(&e1.entry.id).unwrap();
    svc.pause(&board, seq, "refused: missing retry", None, 11)
        .unwrap();

    let resumed: UpNextListResult = client
        .call(
            "up_next.resume",
            &UpNextResumeParams {
                board: board.clone(),
                id: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(!resumed.list.paused);
    assert_eq!(resumed.list.entries[0].status, UpNextStatus::Pending);
    assert_eq!(
        resumed.list.entries[0].group_id.as_deref(),
        Some("grp-partial")
    );

    let advanced: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        advanced.list.entries[0].group_id.as_deref(),
        Some("grp-partial")
    );
    assert!(advanced.list.paused);
    assert!(
        advanced
            .list
            .paused_reason
            .as_deref()
            .is_some_and(|r| r.contains("retry")),
        "expected refusal for scratch:retry, got {:?}",
        advanced.list.paused_reason
    );

    // Only one group exists in groups.json, and scratch:keep kept its original run-keep-1 (not relaunched).
    let persisted = read_groups(&fixture);
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0]["id"], "grp-partial");
    let restored: GroupState = serde_json::from_value(persisted[0]["state"].clone()).unwrap();
    assert_eq!(
        restored.states.get("scratch:keep"),
        Some(&GroupItemState::Running {
            run: "run-keep-1".into()
        })
    );
    assert_eq!(
        restored.states.get("scratch:retry"),
        Some(&GroupItemState::Pending)
    );
}

const FAKE_CLAUDE: &str = r#"#!/usr/bin/python3 -u
import os, sys, time
if sys.argv[1:] == ["--version"]:
    print("2.1.325 (Claude Code)")
    sys.exit(0)
home = os.environ["HOME"]
with open(f"{home}/claude-starts", "a") as f:
    f.write("start\n")
time.sleep(30)
"#;

fn runnable_setup() -> Fixture {
    let fixture = Fixture::with_options(move |opts| {
        let root = PathBuf::from(opts.home.clone().expect("fixture sets home"));
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        write_executable(&bin.join("claude"), FAKE_CLAUDE);
        opts.shell = clean_shell_with_path(&root, &bin);
        opts.shim_exe = Some(PathBuf::from(env!("CARGO_BIN_EXE_collide")));
        opts.process_tree = Some(Arc::new(StopsAtThisTest::new()));
    });
    fixture.write_user(
        "models.yaml",
        "tools:\n  claude:\n    fast: { name: haiku }\n    strong: { name: opus }\n",
    );
    fixture.write("README.md", "hello\n");
    fixture.commit();
    fixture
}

fn create_scratch_task(fixture: &Fixture, prompt: &str) -> String {
    let mut client = fixture.client();
    let created: TaskApplyResult = client
        .call(
            "task.apply",
            &TaskApplyParams {
                board: fixture.board(),
                source: Some("scratch".to_string()),
                apply: ApplyParams {
                    actor: None,
                    op: "create".to_string(),
                    id: None,
                    args: BTreeMap::from([("prompt".to_string(), serde_json::json!(prompt))]),
                    version: None,
                    checkout: None,
                },
                commit: false,
            },
            Some(ANSWER),
        )
        .unwrap();
    match created.result.expect("scratch task applied") {
        ApplyResult::Ok { task, .. } => task.key,
        other => panic!("unexpected apply result: {other:?}"),
    }
}

#[test]
fn concurrent_up_next_advance_and_group_advance_launch_ready_task_once_without_pausing() {
    let fixture = runnable_setup();
    let board = fixture.board();
    let mut client = fixture.client();
    let svc = UpNext::new(fixture.daemon.store());
    let task_key = create_scratch_task(&fixture, "race check");

    let entry: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec![task_key.clone()],
                kind: Some(UpNextKind::Group),
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let state = GroupState::plan(
        vec![GroupTask {
            key: task_key.clone(),
            status: "ready".into(),
            blocked_by: vec![],
        }],
        1,
    )
    .unwrap();
    write_groups(
        &fixture,
        &[serde_json::json!({
            "id": "grp-race",
            "board": board,
            "state": state,
        })],
    );
    svc.mark_running(&board, &entry.entry.id, None, Some("grp-race"), 10)
        .unwrap();

    let barrier = Arc::new(Barrier::new(2));
    let mut up_client = fixture.client();
    let mut grp_client = fixture.client();
    let b1 = barrier.clone();
    let b2 = barrier;
    let board_for_up = board.clone();

    let t1 = std::thread::spawn(move || {
        b1.wait();
        up_client.call::<_, UpNextListResult>(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board_for_up,
            },
            Some(ANSWER),
        )
    });
    let t2 = std::thread::spawn(move || {
        b2.wait();
        grp_client.call::<_, GroupListResult>("group.advance", &GroupListParams {}, Some(ANSWER))
    });

    let up_res = t1.join().unwrap().expect("up_next.advance should succeed");
    let grp_res = t2.join().unwrap().expect("group.advance should succeed");
    assert!(
        !up_res.list.paused,
        "up_next.advance must not falsely pause: {:?}",
        up_res.list.paused_reason
    );
    assert_eq!(grp_res.groups.len(), 1);

    let persisted = read_groups(&fixture);
    assert_eq!(persisted.len(), 1);
    let restored: GroupState = serde_json::from_value(persisted[0]["state"].clone()).unwrap();
    let run_id = match restored.states.get(&task_key) {
        Some(GroupItemState::Running { run }) => run.clone(),
        other => panic!("expected Running state after concurrent advance, got {other:?}"),
    };

    let listed: UpNextListResult = client
        .call(
            "up_next.list",
            &UpNextListParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(!listed.list.paused);
    assert_eq!(listed.list.entries[0].status, UpNextStatus::Running);

    let starts_path = fixture.home().join("claude-starts");
    if starts_path.exists() {
        let count = fs::read_to_string(&starts_path).unwrap().lines().count();
        assert_eq!(count, 1, "expected task to launch exactly once");
    }

    let _ = client.call::<_, serde_json::Value>(
        "run.stop",
        &RunStopParams {
            run: run_id,
            grace_secs: None,
        },
        Some(ANSWER),
    );
}

#[test]
fn skipping_or_removing_paused_group_entry_prevents_group_advance_from_launching_pending_tasks() {
    let fixture = runnable_setup();
    let board = fixture.board();
    let q_id = format!("up-next:{board}");
    let mut client = fixture.client();
    let svc = UpNext::new(fixture.daemon.store());

    enum Action {
        UpNextSkip,
        UpNextRemove,
        QueueProceed,
        QueueDiscard,
    }

    let cases = [
        ("grp-skip", "skip pending", Action::UpNextSkip),
        ("grp-remove", "remove pending", Action::UpNextRemove),
        ("grp-proceed", "proceed pending", Action::QueueProceed),
        ("grp-discard", "discard pending", Action::QueueDiscard),
    ];

    for (idx, (gid, prompt, action)) in cases.iter().enumerate() {
        let task_key = create_scratch_task(&fixture, prompt);
        let entry: UpNextEntryResult = client
            .call(
                "up_next.add",
                &UpNextAddParams {
                    board: board.clone(),
                    tasks: vec![task_key.clone()],
                    kind: Some(UpNextKind::Group),
                    label: None,
                    blocked_by: vec![],
                    mode: None,
                    workflow: None,
                },
                Some(ANSWER),
            )
            .unwrap();
        let state = GroupState::plan(
            vec![GroupTask {
                key: task_key.clone(),
                status: "ready".into(),
                blocked_by: vec![],
            }],
            1,
        )
        .unwrap();
        write_groups(
            &fixture,
            &[serde_json::json!({
                "id": gid,
                "board": board,
                "state": state,
            })],
        );
        let now_ms = 100 + idx as u64 * 10;
        svc.mark_running(&board, &entry.entry.id, None, Some(gid), now_ms)
            .unwrap();
        let seq = collide_host::up_next::parse_entry_id(&entry.entry.id).unwrap();
        svc.pause(&board, seq, "refused: transient", None, now_ms + 1)
            .unwrap();

        match action {
            Action::UpNextSkip => {
                let _: UpNextListResult = client
                    .call(
                        "up_next.skip",
                        &UpNextSkipParams {
                            board: board.clone(),
                            id: None,
                        },
                        Some(ANSWER),
                    )
                    .unwrap();
            }
            Action::UpNextRemove => {
                let _: UpNextListResult = client
                    .call(
                        "up_next.remove",
                        &UpNextRemoveParams {
                            board: board.clone(),
                            id: entry.entry.id.clone(),
                        },
                        Some(ANSWER),
                    )
                    .unwrap();
            }
            Action::QueueProceed => {
                let _: QueueAnswerResult = client
                    .call(
                        "queue.answer",
                        &QueueAnswerParams {
                            item: q_id.clone(),
                            answer: QueueAnswer::Proceed {},
                        },
                        Some(ANSWER),
                    )
                    .unwrap();
            }
            Action::QueueDiscard => {
                let _: QueueAnswerResult = client
                    .call(
                        "queue.answer",
                        &QueueAnswerParams {
                            item: q_id.clone(),
                            answer: QueueAnswer::Discard {},
                        },
                        Some(ANSWER),
                    )
                    .unwrap();
            }
        }

        let listed: UpNextListResult = client
            .call(
                "up_next.list",
                &UpNextListParams {
                    board: board.clone(),
                },
                Some(ANSWER),
            )
            .unwrap();
        assert!(!listed.list.paused, "case {gid} must clear paused state");

        let advanced: GroupListResult = client
            .call("group.advance", &GroupListParams {}, Some(ANSWER))
            .unwrap();
        assert!(
            advanced.groups.iter().all(|g| g.id != *gid),
            "case {gid} must not remain launchable in groups.json after skip/remove"
        );
        assert!(
            !fixture.home().join("claude-starts").exists(),
            "case {gid} must not launch any pending task during group.advance"
        );
    }
}

#[test]
fn group_advance_skips_paused_up_next_groups_and_still_advances_standalone_groups() {
    let fixture = runnable_setup();
    let board = fixture.board();
    let mut client = fixture.client();
    let svc = UpNext::new(fixture.daemon.store());

    let task_stopped = create_scratch_task(&fixture, "paused group stopped member");
    let task_pending = create_scratch_task(&fixture, "paused group pending member");
    let task_overlap = create_scratch_task(&fixture, "same paused board overlap member");
    let task_standalone = create_scratch_task(&fixture, "standalone group member");

    let e_paused: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec![task_stopped.clone(), task_pending.clone()],
                kind: Some(UpNextKind::Group),
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let e_overlap: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec![task_overlap.clone()],
                kind: Some(UpNextKind::Group),
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();

    let mut paused_state = GroupState::plan(
        vec![
            GroupTask {
                key: task_stopped.clone(),
                status: "ready".into(),
                blocked_by: vec![],
            },
            GroupTask {
                key: task_pending.clone(),
                status: "ready".into(),
                blocked_by: vec![],
            },
        ],
        1,
    )
    .unwrap();
    paused_state.mark_running(&task_stopped, "run-paused-stop".into());
    record_run_transition(&fixture, "run-paused-stop", None, RunState::Running {});
    record_run_transition(
        &fixture,
        "run-paused-stop",
        Some(RunState::Running {}),
        RunState::Stopped {},
    );

    let overlap_state = GroupState::plan(
        vec![GroupTask {
            key: task_overlap.clone(),
            status: "ready".into(),
            blocked_by: vec![],
        }],
        1,
    )
    .unwrap();

    let standalone_state = GroupState::plan(
        vec![GroupTask {
            key: task_standalone.clone(),
            status: "ready".into(),
            blocked_by: vec![],
        }],
        1,
    )
    .unwrap();

    write_groups(
        &fixture,
        &[
            serde_json::json!({
                "id": "grp-paused",
                "board": board,
                "state": paused_state,
            }),
            serde_json::json!({
                "id": "grp-overlap",
                "board": board,
                "state": overlap_state,
            }),
            serde_json::json!({
                "id": "grp-standalone",
                "board": board,
                "state": standalone_state,
            }),
        ],
    );
    svc.mark_running(&board, &e_paused.entry.id, None, Some("grp-paused"), 10)
        .unwrap();
    svc.mark_running(&board, &e_overlap.entry.id, None, Some("grp-overlap"), 11)
        .unwrap();

    // up_next.advance pauses the board because run-paused-stop stopped, leaving task_pending and
    // task_overlap Pending in groups.json.
    let paused_list: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(paused_list.list.paused);
    assert_eq!(
        paused_list.list.paused_entry.as_deref(),
        Some(e_paused.entry.id.as_str())
    );

    // Calling group.advance while paused must not launch pending tasks from either Up next group,
    // while still advancing the unrelated standalone group.
    let advanced: GroupListResult = client
        .call("group.advance", &GroupListParams {}, Some(ANSWER))
        .unwrap();
    let by_id: BTreeMap<_, _> = advanced.groups.iter().map(|g| (g.id.as_str(), g)).collect();
    assert_eq!(
        by_id["grp-paused"].states.get(&task_pending),
        Some(&GroupItemStateWire::Pending)
    );
    assert_eq!(
        by_id["grp-overlap"].states.get(&task_overlap),
        Some(&GroupItemStateWire::Pending)
    );
    let standalone_run = match by_id["grp-standalone"].states.get(&task_standalone) {
        Some(GroupItemStateWire::Running { run }) => run.clone(),
        other => panic!("expected standalone task to launch, got {other:?}"),
    };

    // The Up next list remains paused until the person acts.
    let still_paused: UpNextListResult = client
        .call(
            "up_next.list",
            &UpNextListParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(still_paused.list.paused);
    assert_eq!(
        still_paused.list.paused_entry.as_deref(),
        Some(e_paused.entry.id.as_str())
    );

    let _ = client.call::<_, serde_json::Value>(
        "run.stop",
        &RunStopParams {
            run: standalone_run,
            grace_secs: None,
        },
        Some(ANSWER),
    );
}

#[test]
fn group_advance_skips_resumed_pending_up_next_group_until_its_turn() {
    let fixture = runnable_setup();
    let board = fixture.board();
    let mut client = fixture.client();
    let head = head_sha(&fixture);
    let svc = UpNext::new(fixture.daemon.store());

    let task_keep = create_scratch_task(&fixture, "resumed group active member");
    let task_retry = create_scratch_task(&fixture, "resumed group pending member");
    let task_other = create_scratch_task(&fixture, "moved ahead single entry");

    let e_resumed: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec![task_keep.clone(), task_retry.clone()],
                kind: Some(UpNextKind::Group),
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();

    let mut state = GroupState::plan(
        vec![
            GroupTask {
                key: task_keep.clone(),
                status: "ready".into(),
                blocked_by: vec![],
            },
            GroupTask {
                key: task_retry.clone(),
                status: "ready".into(),
                blocked_by: vec![],
            },
        ],
        2,
    )
    .unwrap();
    state.mark_running(&task_keep, "run-keep-1".into());
    state.mark_unmerged(&task_retry, "run stopped".into());
    write_groups(
        &fixture,
        &[serde_json::json!({
            "id": "grp-resumed",
            "board": board,
            "state": state,
        })],
    );
    record_run_transition(&fixture, "run-keep-1", None, RunState::Running {});
    svc.mark_running(&board, &e_resumed.entry.id, None, Some("grp-resumed"), 10)
        .unwrap();
    let seq = collide_host::up_next::parse_entry_id(&e_resumed.entry.id).unwrap();
    svc.pause(&board, seq, "run stopped", None, 11)
        .unwrap();

    // Resume clears the pause, resets task_retry to Pending, and keeps group_id = "grp-resumed".
    let resumed: UpNextListResult = client
        .call(
            "up_next.resume",
            &UpNextResumeParams {
                board: board.clone(),
                id: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(!resumed.list.paused);
    assert_eq!(resumed.list.entries[0].status, UpNextStatus::Pending);
    assert_eq!(
        resumed.list.entries[0].group_id.as_deref(),
        Some("grp-resumed")
    );

    // Calling group.advance while the resumed entry is still Pending must not launch task_retry.
    let g_before_move: GroupListResult = client
        .call("group.advance", &GroupListParams {}, Some(ANSWER))
        .unwrap();
    let grp = g_before_move
        .groups
        .iter()
        .find(|g| g.id == "grp-resumed")
        .unwrap();
    assert_eq!(
        grp.states.get(&task_keep),
        Some(&GroupItemStateWire::Running {
            run: "run-keep-1".into()
        })
    );
    assert_eq!(grp.states.get(&task_retry), Some(&GroupItemStateWire::Pending));
    let listed: UpNextListResult = client
        .call(
            "up_next.list",
            &UpNextListParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(listed.list.entries[0].status, UpNextStatus::Pending);

    // Add another entry, move it ahead of the resumed group in sequential mode (overlap = false),
    // and start it via up_next.advance.
    let e_other: UpNextEntryResult = client
        .call(
            "up_next.add",
            &UpNextAddParams {
                board: board.clone(),
                tasks: vec![task_other.clone()],
                kind: None,
                label: None,
                blocked_by: vec![],
                mode: None,
                workflow: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    let moved: UpNextListResult = client
        .call(
            "up_next.move",
            &UpNextMoveParams {
                board: board.clone(),
                id: e_other.entry.id.clone(),
                position: 0,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(!moved.list.overlap);
    assert_eq!(moved.list.entries[0].id, e_other.entry.id);
    assert_eq!(moved.list.entries[1].id, e_resumed.entry.id);

    let started_other: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(started_other.list.entries[0].status, UpNextStatus::Running);
    let other_run = started_other.list.entries[0]
        .run_id
        .clone()
        .expect("e_other should have launched a run");
    assert_eq!(started_other.list.entries[1].status, UpNextStatus::Pending);

    // Calling group.advance while e_other is running must still hold back grp-resumed.
    let g_while_behind: GroupListResult = client
        .call("group.advance", &GroupListParams {}, Some(ANSWER))
        .unwrap();
    let grp = g_while_behind
        .groups
        .iter()
        .find(|g| g.id == "grp-resumed")
        .unwrap();
    assert_eq!(
        grp.states.get(&task_keep),
        Some(&GroupItemStateWire::Running {
            run: "run-keep-1".into()
        })
    );
    assert_eq!(grp.states.get(&task_retry), Some(&GroupItemStateWire::Pending));
    let still_pending: UpNextListResult = client
        .call(
            "up_next.list",
            &UpNextListParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(still_pending.list.entries[1].status, UpNextStatus::Pending);

    // Land e_other; now up_next.advance moves on to e_resumed, keeping run-keep-1 and launching task_retry.
    record_run_transition(
        &fixture,
        &other_run,
        Some(RunState::Running {}),
        ended_state(),
    );
    record_step_outcome(&fixture, &other_run, StepKind::Integrate, &head);

    let turned: UpNextListResult = client
        .call(
            "up_next.advance",
            &UpNextAdvanceParams {
                board: board.clone(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(turned.list.entries[0].status, UpNextStatus::Landed);
    assert_eq!(turned.list.entries[1].status, UpNextStatus::Running);
    assert_eq!(
        turned.list.entries[1].group_id.as_deref(),
        Some("grp-resumed")
    );

    let persisted = read_groups(&fixture);
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0]["id"], "grp-resumed");
    let restored: GroupState = serde_json::from_value(persisted[0]["state"].clone()).unwrap();
    assert_eq!(
        restored.states.get(&task_keep),
        Some(&GroupItemState::Running {
            run: "run-keep-1".into()
        })
    );
    let retry_run = match restored.states.get(&task_retry) {
        Some(GroupItemState::Running { run }) => run.clone(),
        other => panic!("expected task_retry to launch when its turn arrived, got {other:?}"),
    };
    assert_ne!(retry_run, "run-keep-1");

    for run in [other_run, retry_run] {
        let _ = client.call::<_, serde_json::Value>(
            "run.stop",
            &RunStopParams {
                run,
                grace_secs: None,
            },
            Some(ANSWER),
        );
    }
}
