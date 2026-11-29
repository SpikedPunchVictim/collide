//! `task.bodies` through the daemon (ts-0230-yq): the window's `query` reads the bodies of up to twenty tasks in one
//! call, the board's line loaded once for all of them. The provider is the real built-in `collide/plan` pack from a
//! built bundle, run by `node`, over a temporary repository.
//!
//! Every path is below the test's own root under `/tmp`, which is also the home. Nothing here touches the user's
//! home, keychain or a real daemon.

mod common;

use collide_core::owner::{
    TASK_BODIES_MAX, TaskBodiesParams, TaskBodiesResult, TaskGetParams, TaskGetResult, code,
};
use common::plan_rig::{EPIC, Rig, list_until, rig, rpc, trust};

const PLANNING: &str = ".collide/planning/epics/ep-001-aa-alpha";

fn doc(id: &str, body: &str) -> String {
    format!(
        "---\nid: {id}\nkind: task\nstatus: ready\ntitle: \"Made-up task\"\nowners: []\nlinks: []\n---\n\n{body}\n"
    )
}

/// A trusted board of two tasks, each with a body of its own.
fn board() -> (Rig, String) {
    let rig = rig("daemon-plan-task-bodies");
    rig.write(&format!("{PLANNING}/epic.md"), EPIC);
    rig.write(
        &format!("{PLANNING}/tasks/ts-0001-aa-work.md"),
        &doc("ts-0001-aa", "## Goal\n\nLay the keel"),
    );
    rig.write(
        &format!("{PLANNING}/tasks/ts-0002-bb-work.md"),
        &doc("ts-0002-bb", "## Goal\n\nRaise the mast"),
    );
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);
    list_until(&rig, &board, "the plan source lists", |list| {
        !list.refreshing && list.tasks.len() == 3
    });
    (rig, board)
}

fn bodies(rig: &Rig, board: &str, ids: &[&str]) -> TaskBodiesResult {
    rpc(
        rig,
        "task.bodies",
        &TaskBodiesParams {
            board: board.to_string(),
            ids: ids.iter().map(ToString::to_string).collect(),
        },
    )
    .unwrap()
}

fn body_of_get(rig: &Rig, board: &str, id: &str) -> Option<String> {
    let got: TaskGetResult = rpc(
        rig,
        "task.get",
        &TaskGetParams {
            board: board.to_string(),
            id: id.to_string(),
            checkout: None,
        },
    )
    .unwrap();
    got.task.and_then(|task| task.body)
}

#[test]
fn the_bodies_come_back_in_the_order_asked_and_an_id_that_names_nothing_has_none() {
    let (rig, board) = board();

    let got = bodies(
        &rig,
        &board,
        &["plan:ts-0002-bb", "plan:ts-9999-zz", "plan:ts-0001-aa"],
    );

    let seen: Vec<(&str, Option<&str>)> = got
        .bodies
        .iter()
        .map(|each| (each.id.as_str(), each.body.as_deref()))
        .collect();
    assert_eq!(seen.len(), 3, "{seen:?}");
    assert_eq!(seen[0].0, "plan:ts-0002-bb");
    assert!(
        seen[0]
            .1
            .is_some_and(|body| body.contains("Raise the mast")),
        "{seen:?}"
    );
    assert_eq!(seen[1], ("plan:ts-9999-zz", None));
    assert_eq!(seen[2].0, "plan:ts-0001-aa");
    assert!(
        seen[2].1.is_some_and(|body| body.contains("Lay the keel")),
        "{seen:?}"
    );
}

#[test]
fn each_body_is_the_one_task_get_gives_for_the_same_id() {
    let (rig, board) = board();
    // A key, and an id with no source in front of it, which is a scratch id and names no task here.
    let ids = ["plan:ts-0001-aa", "ts-0002-bb"];

    let got = bodies(&rig, &board, &ids);

    for (each, id) in got.bodies.iter().zip(ids) {
        assert_eq!(each.id, id);
        assert_eq!(each.body, body_of_get(&rig, &board, id), "{id}");
    }
    assert!(got.bodies[0].body.is_some(), "the key has a body");
}

#[test]
fn a_body_edited_between_two_calls_comes_back_edited() {
    let (rig, board) = board();
    let first = bodies(&rig, &board, &["plan:ts-0001-aa"]);
    assert!(
        first.bodies[0]
            .body
            .as_deref()
            .is_some_and(|body| body.contains("Lay the keel"))
    );

    rig.write(
        &format!("{PLANNING}/tasks/ts-0001-aa-work.md"),
        &doc("ts-0001-aa", "## Goal\n\nLay the keel again"),
    );

    let second = bodies(&rig, &board, &["plan:ts-0001-aa"]);
    assert!(
        second.bodies[0]
            .body
            .as_deref()
            .is_some_and(|body| body.contains("Lay the keel again")),
        "{second:?}"
    );
}

#[test]
fn no_ids_is_an_empty_answer_and_too_many_are_refused() {
    let (rig, board) = board();

    assert!(bodies(&rig, &board, &[]).bodies.is_empty());

    let many: Vec<String> = (0..=TASK_BODIES_MAX)
        .map(|n| format!("plan:ts-{n:04}-aa"))
        .collect();
    let refused = rpc::<TaskBodiesResult>(
        &rig,
        "task.bodies",
        &TaskBodiesParams {
            board: board.clone(),
            ids: many,
        },
    )
    .unwrap_err();
    assert_eq!(refused.code, code::INVALID_PARAMS, "{}", refused.message);
    assert!(
        refused.message.contains(&TASK_BODIES_MAX.to_string()),
        "{}",
        refused.message
    );
}

#[test]
fn a_board_the_daemon_does_not_have_is_not_found() {
    let (rig, _board) = board();

    let missing = rpc::<TaskBodiesResult>(
        &rig,
        "task.bodies",
        &TaskBodiesParams {
            board: "bd-none".to_string(),
            ids: vec!["plan:ts-0001-aa".to_string()],
        },
    )
    .unwrap_err();

    assert_eq!(missing.code, code::NOT_FOUND, "{}", missing.message);
}
