//! Integration tests for `group.start` and `group.list` (ts-0467-ym).

mod common;

use collide_core::owner::{
    GroupListParams, GroupListResult, GroupStartParams, GroupSummaryWire, GroupTaskWire, code,
};
use collide_host::owner_client::ClientError;
use common::config_fixture::Fixture;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

#[test]
fn group_start_refuses_cycles_and_non_ready_tasks_and_persists_valid_group() {
    let fixture = Fixture::new();
    let board = fixture.board();
    let mut client = fixture.client();

    let cycle_err = client.call::<_, GroupSummaryWire>(
        "group.start",
        &GroupStartParams {
            board: board.clone(),
            tasks: vec![
                GroupTaskWire {
                    key: "scratch:a".into(),
                    status: "ready".into(),
                    blocked_by: vec!["scratch:b".into()],
                },
                GroupTaskWire {
                    key: "scratch:b".into(),
                    status: "ready".into(),
                    blocked_by: vec!["scratch:a".into()],
                },
            ],
            cap: 2,
            workflow: None,
            budget_usd: None,
            guard_mode: None,
            presence: Default::default(),
        },
        Some(ANSWER),
    );
    assert!(matches!(cycle_err, Err(ClientError::Rpc(e)) if e.code == code::INVALID_PARAMS && e.message.contains("cycle")));

    let active_err = client.call::<_, GroupSummaryWire>(
        "group.start",
        &GroupStartParams {
            board: board.clone(),
            tasks: vec![GroupTaskWire {
                key: "scratch:x".into(),
                status: "active".into(),
                blocked_by: vec![],
            }],
            cap: 1,
            workflow: None,
            budget_usd: None,
            guard_mode: None,
            presence: Default::default(),
        },
        Some(ANSWER),
    );
    assert!(matches!(active_err, Err(ClientError::Rpc(e)) if e.code == code::INVALID_PARAMS && e.message.contains("active")));

    let started: GroupSummaryWire = client
        .call(
            "group.start",
            &GroupStartParams {
                board,
                tasks: vec![
                    GroupTaskWire {
                        key: "scratch:1".into(),
                        status: "ready".into(),
                        blocked_by: vec![],
                    },
                    GroupTaskWire {
                        key: "scratch:2".into(),
                        status: "ready".into(),
                        blocked_by: vec!["scratch:1".into()],
                    },
                ],
                cap: 2,
                workflow: None,
                budget_usd: None,
                guard_mode: None,
                presence: Default::default(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(started.order, vec!["scratch:1", "scratch:2"]);

    let listed: GroupListResult = client
        .call("group.list", &GroupListParams {}, Some(ANSWER))
        .unwrap();
    assert_eq!(listed.groups.len(), 1);
    assert_eq!(listed.groups[0].id, started.id);

    let advanced: GroupListResult = client
        .call("group.advance", &GroupListParams {}, Some(ANSWER))
        .unwrap();
    assert_eq!(advanced.groups.len(), 1);
    assert_eq!(advanced.groups[0].id, started.id);
}
