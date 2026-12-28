//! `desk.sync` and `desk.focus` through the daemon (ts-0498-hb).

mod common;

use collide_core::owner::{
    Ack, DeskFocus, DeskFocusEntry, DeskFocusParams, DeskScreen, DeskSyncParams, DeskSyncResult,
    code,
};
use collide_host::auth::ProcessTree;
use collide_host::owner_client::ClientError;
use common::StopsAtThisTest;
use common::config_fixture::Fixture;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const ANSWER: Option<Duration> = Some(Duration::from_secs(10));

struct CallerTree {
    inner: StopsAtThisTest,
    app: Arc<AtomicBool>,
}

impl ProcessTree for CallerTree {
    fn parent(&self, pid: u32) -> Option<u32> {
        self.inner.parent(pid)
    }

    fn run_marker(&self, pid: u32) -> Option<String> {
        self.inner.run_marker(pid)
    }

    fn is_desk(&self, pid: u32) -> bool {
        self.inner.is_desk(pid)
    }

    fn is_app(&self, pid: u32) -> bool {
        (pid == std::process::id() && self.app.load(Ordering::SeqCst)) || self.inner.is_app(pid)
    }
}

#[test]
fn a_screen_of_a_large_board_is_shared_and_a_focus_is_handed_over() {
    let app = Arc::new(AtomicBool::new(false));
    let app_for_tree = app.clone();
    let fixture = Fixture::with_options(move |opts| {
        opts.process_tree = Some(Arc::new(CallerTree {
            inner: StopsAtThisTest::new(),
            app: app_for_tree,
        }));
    });
    let board = fixture.board();
    let sync = DeskSyncParams {
        board: board.clone(),
        screen: Some(DeskScreen {
            page: "tasks".to_string(),
            view: None,
            tasks: (0..3000).map(|n| format!("ts-{n}")).collect(),
            open_task: None,
            open_run: None,
        }),
    };

    // CLI callers are refused from declaring what is on screen.
    let mut cli_client = fixture.client();
    let err = cli_client
        .call::<_, DeskSyncResult>("desk.sync", &sync, ANSWER)
        .expect_err("CLI cannot call desk.sync");
    assert!(
        matches!(err, ClientError::Rpc(ref e) if e.code == code::NOT_PERMITTED),
        "unexpected error: {err:?}"
    );

    // Collide window (App caller) can share a 3000-task board and receive the focus handover.
    app.store(true, Ordering::SeqCst);
    let mut app_client = fixture.client();
    let _: DeskSyncResult = app_client
        .call("desk.sync", &sync, ANSWER)
        .expect("accepted");
    let focus = DeskFocus {
        label: "one".to_string(),
        entries: vec![DeskFocusEntry {
            key: "ts-1".to_string(),
            reason: "asked".to_string(),
        }],
    };
    let asked = DeskFocusParams {
        board,
        focus: focus.clone(),
    };
    let _: Ack = app_client.call("desk.focus", &asked, ANSWER).expect("kept");
    let got: DeskSyncResult = app_client
        .call("desk.sync", &sync, ANSWER)
        .expect("accepted");
    assert_eq!(got.focus, Some(focus));
}
