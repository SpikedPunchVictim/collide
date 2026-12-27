//! Two clients sharing one daemon for Done since you looked (revision 29; ts-0407-vs).
//!
//! Verifies that `run.seen_set` persists the seen turn, broadcasts `run.seen_changed` to every subscribed client, and
//! applies last-write-wins even when a client marks a session unread (writing a lower turn).

mod common;

use collide_core::owner::{
    DaemonSubscribeParams, DaemonSubscribeResult, Notice, RunSeenGetParams, RunSeenResult,
    RunSeenSetParams,
};
use collide_host::owner_client::Incoming;
use common::config_fixture::Fixture;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

#[test]
fn two_clients_share_seen_turn_and_last_write_wins() {
    let fixture = Fixture::new();
    let mut a = fixture.client();
    let mut b = fixture.client();

    let _: DaemonSubscribeResult = b
        .call(
            "daemon.subscribe",
            &DaemonSubscribeParams { since: Some(0) },
            Some(ANSWER),
        )
        .unwrap();

    // Before anything is written, both clients read 0.
    let initial: RunSeenResult = b
        .call(
            "run.seen_get",
            &RunSeenGetParams {
                run: "run-1".to_string(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(initial.seen_turn, 0);

    // Client A marks turn 3 seen.
    let set_a: RunSeenResult = a
        .call(
            "run.seen_set",
            &RunSeenSetParams {
                run: "run-1".to_string(),
                seen_turn: 3,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(set_a.seen_turn, 3);

    // Client B receives the notice and reads 3.
    b.set_read_wait(Some(ANSWER)).unwrap();
    let got_notice = loop {
        match b.next_notice().expect("notice arrives") {
            Incoming::Notice(notification) => {
                if let Ok(Notice::RunSeenChanged(changed)) =
                    Notice::from_notification(&notification)
                {
                    break changed;
                }
            }
            other => panic!("unexpected incoming: {other:?}"),
        }
    };
    assert_eq!(got_notice.run, "run-1");
    assert_eq!(got_notice.seen_turn, 3);

    let read_b: RunSeenResult = b
        .call(
            "run.seen_get",
            &RunSeenGetParams {
                run: "run-1".to_string(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(read_b.seen_turn, 3);

    // Client B marks unread (turn 2): last write wins.
    let set_b: RunSeenResult = b
        .call(
            "run.seen_set",
            &RunSeenSetParams {
                run: "run-1".to_string(),
                seen_turn: 2,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(set_b.seen_turn, 2);

    let read_a: RunSeenResult = a
        .call(
            "run.seen_get",
            &RunSeenGetParams {
                run: "run-1".to_string(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(read_a.seen_turn, 2);
}
