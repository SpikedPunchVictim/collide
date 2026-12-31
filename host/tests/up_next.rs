//! End-to-end daemon tests for Up next lists (0.11, Up next; revision 21; ts-0469-gy).

mod common;

use collide_core::owner::{
    AnswerKind, QueueAnswer, QueueAnswerParams, QueueAnswerResult, QueueKind, QueueListParams,
    QueueListResult, UpNextAddParams, UpNextAddedBy, UpNextAdvanceParams, UpNextEntryResult,
    UpNextListParams, UpNextListResult, UpNextMoveParams, UpNextRemoveParams, UpNextResumeParams,
    UpNextSetOptionsParams, UpNextSkipParams, UpNextStatus, code,
};
use collide_host::auth::ProcessTree;
use collide_host::owner_client::ClientError;
use common::StopsAtThisTest;
use common::config_fixture::Fixture;
use std::process::Command;
use std::sync::{Arc, Mutex};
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
