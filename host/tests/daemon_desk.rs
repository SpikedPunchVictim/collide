//! `desk.sync` and `desk.focus` through the daemon (ts-0498-hb).

mod common;

use collide_core::owner::{
    Ack, DeskFocus, DeskFocusEntry, DeskFocusParams, DeskScreen, DeskSyncParams, DeskSyncResult,
};
use common::config_fixture::Fixture;
use std::time::Duration;

const ANSWER: Option<Duration> = Some(Duration::from_secs(10));

#[test]
fn a_screen_of_a_large_board_is_shared_and_a_focus_is_handed_over() {
    let fixture = Fixture::new();
    let board = fixture.board();
    let mut client = fixture.client();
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
    let _: DeskSyncResult = client.call("desk.sync", &sync, ANSWER).expect("accepted");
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
    let _: Ack = client.call("desk.focus", &asked, ANSWER).expect("kept");
    let got: DeskSyncResult = client.call("desk.sync", &sync, ANSWER).expect("accepted");
    assert_eq!(got.focus, Some(focus));
}
