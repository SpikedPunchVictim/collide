//! Integration tests for `event.post`, `event.list`, and `event.posted` notices (ts-0506-ev).

mod common;

use collide_core::owner::{
    BoardEventPosterWire, BoardEventWire, DaemonSubscribeParams, DaemonSubscribeResult,
    EventListParams, EventListResult, EventPostParams, Notice,
};
use collide_host::owner_client::Incoming;
use common::config_fixture::Fixture;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

#[test]
fn event_post_persists_broadcasts_and_lists_newest_first() {
    let fixture = Fixture::new();
    let board = fixture.board();
    let mut writer = fixture.client();
    let mut watcher = fixture.client();

    let _: DaemonSubscribeResult = watcher
        .call(
            "daemon.subscribe",
            &DaemonSubscribeParams { since: Some(0) },
            Some(ANSWER),
        )
        .unwrap();

    let first: BoardEventWire = writer
        .call(
            "event.post",
            &EventPostParams {
                board: board.clone(),
                title: "Opened PR #42".to_string(),
                body: Some("| check | state |\n|---|---|\n| tests | ok |".to_string()),
                label: Some("pull-request".to_string()),
                icon: None,
                parent_id: None,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(first.poster, BoardEventPosterWire::Person);
    assert!(first.posted_at_ms > 0);

    watcher.set_read_wait(Some(ANSWER)).unwrap();
    let seen = loop {
        match watcher.next_notice().expect("notice arrives") {
            Incoming::Notice(notification) => {
                if let Ok(Notice::EventPosted(ev)) = Notice::from_notification(&notification) {
                    break ev;
                }
            }
            other => panic!("unexpected: {other:?}"),
        }
    };
    assert_eq!(seen.id, first.id);

    let second: BoardEventWire = writer
        .call(
            "event.post",
            &EventPostParams {
                board: board.clone(),
                title: "Merged".to_string(),
                body: None,
                label: None,
                icon: None,
                parent_id: Some(first.id.clone()),
            },
            Some(ANSWER),
        )
        .unwrap();

    let listed: EventListResult = watcher
        .call(
            "event.list",
            &EventListParams { board: Some(board) },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(listed.events.len(), 2);
    assert_eq!(listed.events[0].id, second.id);
    assert_eq!(listed.events[0].parent_id.as_deref(), Some(first.id.as_str()));
    assert_eq!(listed.events[1].id, first.id);
}
