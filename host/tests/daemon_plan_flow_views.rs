//! The four task flow views of the plan pack through the daemon (ts-0277-fc; 0.10, Task flow and Views):
//! `waiting-on-me`, `reopened`, `superseded` and `done-with-carries`. Each reads one task at a time over the fields the
//! earlier items add (`waiting`, `moved_from`, `superseded_by`, `open_carries`). The provider is the real built-in
//! `collide/plan` pack from a built bundle, run by `node`, over a temporary repository. A change that ends a listing
//! is made with the provider's own ops (`setStatus`), so a wait that is gone and a reason that is gone are read back
//! from the board, not assumed.
//!
//! Every path is below the test's own root under `/tmp`, which is also the home. Nothing here touches the user's
//! home, keychain or a real daemon.

mod common;

use collide_core::owner::{
    TaskApplyParams, TaskApplyResult, TaskGetParams, TaskGetResult, TaskListResult,
    TaskViewsParams, TaskViewsResult, ViewEntry,
};
use collide_core::provider::ApplyParams;
use common::config_fixture::Fixture;
use common::plan_rig::{EPIC, Rig, list_until, rig, rpc, trust};
use common::wait_until;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;

const EPIC_DIR: &str = ".collide/planning/epics/ep-001-aa-alpha";
const DEADLINE: Duration = Duration::from_secs(30);
const NAMES: [&str; 4] = [
    "collide/plan/waiting-on-me",
    "collide/plan/reopened",
    "collide/plan/superseded",
    "collide/plan/done-with-carries",
];

fn doc(kind: &str, id: &str, status: &str, extra: &str) -> String {
    format!(
        "---\nid: {id}\nkind: {kind}\nstatus: {status}\ntitle: \"Made-up {kind}\"\nowners: []\n{extra}---\n\n## Goal\n"
    )
}

fn links(pairs: &[(&str, &str)]) -> String {
    if pairs.is_empty() {
        return "links: []\n".to_string();
    }
    let lines: String = pairs
        .iter()
        .map(|(kind, to)| format!("  - {{ type: {kind}, to: {to} }}\n"))
        .collect();
    format!("links:\n{lines}")
}

fn waits(who: &str) -> String {
    format!("waiting: \"{who}\"\nclears: \"Merge the pull request\"\nwaiting_by: \"person\"\n")
}

/// The board: ten tasks and two proposals, and what each view lists of them.
///
/// - Wait: `ts-0001-aa` in review waits on a person; `ts-0002-bb` in review on an agent, `ts-0003-cc` in review on an
///   outside thing, `ts-0004-dd` in active on a person, and `ts-0005-ee` in review on nothing.
/// - Carries: `ts-0006-ff` is done and carries `ts-0007-gg` (ready) and `ts-0008-hh` (dropped); `ts-0009-ii` is done
///   and carries `ts-0010-jj`, which is done; `ts-0011-kk` is done and carries nothing.
/// - Reopened: `ts-0012-ll` is in ready, moved out of done with a reason.
/// - Superseded: `ts-0013-mm` (a task) and `pr-0002-bb` (a proposal) each have an incoming `supersedes` link, from
///   `ts-0014-nn` and from `pr-0001-aa`.
fn items() -> Vec<(String, String)> {
    let task = |id: &str, status: &str, extra: &str| {
        (
            format!("{EPIC_DIR}/tasks/{id}-work.md"),
            doc("task", id, status, extra),
        )
    };
    let proposal = |id: &str, status: &str, extra: &str| {
        (
            format!("{EPIC_DIR}/proposals/{id}-idea.md"),
            doc("proposal", id, status, extra),
        )
    };
    let none = links(&[]);
    let with = |pairs: &[(&str, &str)], more: &str| format!("{}{more}", links(pairs));
    vec![
        task("ts-0001-aa", "review", &with(&[], &waits("person"))),
        task("ts-0002-bb", "review", &with(&[], &waits("agent"))),
        task("ts-0003-cc", "review", &with(&[], &waits("external"))),
        task("ts-0004-dd", "active", &with(&[], &waits("person"))),
        task("ts-0005-ee", "review", &none),
        task(
            "ts-0006-ff",
            "done",
            &links(&[("carries", "ts-0007-gg"), ("carries", "ts-0008-hh")]),
        ),
        task("ts-0007-gg", "ready", &none),
        task("ts-0008-hh", "dropped", &none),
        task("ts-0009-ii", "done", &links(&[("carries", "ts-0010-jj")])),
        task("ts-0010-jj", "done", &none),
        task("ts-0011-kk", "done", &none),
        task(
            "ts-0012-ll",
            "ready",
            &with(
                &[],
                "reason: \"The fix did not hold\"\nmoved_from: \"done\"\nmoved_by: \"person\"\n",
            ),
        ),
        task("ts-0013-mm", "dropped", &none),
        task(
            "ts-0014-nn",
            "ready",
            &links(&[("supersedes", "ts-0013-mm")]),
        ),
        proposal(
            "pr-0001-aa",
            "accepted",
            &links(&[("supersedes", "pr-0002-bb")]),
        ),
        proposal("pr-0002-bb", "superseded", &none),
    ]
}

/// A trusted board over the items, once the plan source has listed all of them (and the epic).
fn board() -> (Rig, String) {
    let rig = rig("daemon-plan-flow-views");
    rig.write(&format!("{EPIC_DIR}/epic.md"), EPIC);
    let all = items();
    for (path, text) in &all {
        rig.write(path, text);
    }
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);
    let count = all.len() + 1;
    list_until(&rig, &board, "the plan source lists", |list| {
        !list.refreshing && list.tasks.len() == count
    });
    (rig, board)
}

fn listed(rig: &Fixture, board: &str, name: &str) -> TaskListResult {
    rpc(
        rig,
        "task.list",
        &json!({ "board": board, "view": { "type": "named", "name": name } }),
    )
    .unwrap()
}

fn ids(list: &TaskListResult) -> Vec<String> {
    let mut ids: Vec<String> = list
        .tasks
        .iter()
        .map(|task| task.key.strip_prefix("plan:").unwrap().to_string())
        .collect();
    ids.sort();
    ids
}

/// The ids a view lists now.
fn members(rig: &Fixture, board: &str, name: &str) -> Vec<String> {
    ids(&listed(rig, board, name))
}

/// Waits until the view lists exactly `want`.
fn wait_for(rig: &Fixture, board: &str, name: &str, want: &[&str]) {
    wait_until(&format!("{name} lists {want:?}"), DEADLINE, || {
        members(rig, board, name) == want
    });
}

fn views(rig: &Fixture, board: &str) -> Vec<ViewEntry> {
    let result: TaskViewsResult = rpc(
        rig,
        "task.views",
        &TaskViewsParams {
            board: board.to_string(),
        },
    )
    .unwrap();
    result.views
}

fn text(rig: &Rig, id: &str) -> String {
    let path = format!("{EPIC_DIR}/tasks/{id}-work.md");
    fs::read_to_string(rig.repo.work().join(path)).unwrap()
}

fn version_of(rig: &Fixture, board: &str, key: &str) -> String {
    let got: TaskGetResult = rpc(
        rig,
        "task.get",
        &TaskGetParams {
            board: board.to_string(),
            id: key.to_string(),
            checkout: None,
        },
    )
    .unwrap();
    got.task.expect("the item is listed").version
}

/// One `task.apply` of the plan source against the item's current version.
fn apply(rig: &Fixture, board: &str, op: &str, id: &str, with: Value) {
    let args: BTreeMap<String, Value> = serde_json::from_value(with).unwrap();
    let result: TaskApplyResult = rpc(
        rig,
        "task.apply",
        &TaskApplyParams {
            board: board.to_string(),
            source: Some("plan".to_string()),
            apply: ApplyParams {
                actor: None,
                op: op.to_string(),
                id: Some(id.to_string()),
                args,
                version: Some(version_of(rig, board, &format!("plan:{id}"))),
                checkout: None,
            },
            commit: false,
        },
    )
    .unwrap();
    assert!(result.result.is_some(), "the write was applied: {result:?}");
}

fn set_status(rig: &Fixture, board: &str, id: &str, status: &str) {
    apply(rig, board, "setStatus", id, json!({ "status": status }));
}

// ---- the four views list what the goal says ------------------------------------------------------------------------

#[test]
fn task_views_lists_the_four_with_their_where_text_and_none_feeds_a_queue_yet() {
    let (rig, board) = board();

    let found = views(&rig, &board);

    for name in NAMES {
        let entry = found
            .iter()
            .find(|entry| entry.view.name == name)
            .unwrap_or_else(|| panic!("no view {name}: {found:?}"));
        assert_eq!(entry.error, None, "{name}");
        assert_eq!(entry.error_count, 0, "{name}");
        assert!(!entry.view.queue, "{name}: no lane reads `queue` yet");
        assert!(entry.view.where_.is_some(), "{name} has a where");
    }
    let where_of = |name: &str| {
        found
            .iter()
            .find(|entry| entry.view.name == name)
            .and_then(|entry| entry.view.where_.clone())
            .unwrap()
    };
    assert!(where_of(NAMES[0]).contains("fields.waiting == 'person'"));
    assert!(where_of(NAMES[1]).contains("fields.moved_from == 'done'"));
    assert!(where_of(NAMES[2]).contains("'superseded_by' in fields"));
    assert!(where_of(NAMES[3]).contains("fields.open_carries > 0"));
}

#[test]
fn waiting_on_me_lists_only_review_items_that_wait_on_a_person() {
    let (rig, board) = board();

    let list = listed(&rig, &board, "collide/plan/waiting-on-me");

    assert_eq!(ids(&list), ["ts-0001-aa"]);
    assert_eq!(list.view.unwrap().errors, BTreeMap::new());
}

#[test]
fn a_view_is_also_found_by_its_bare_name() {
    let (rig, board) = board();

    assert_eq!(members(&rig, &board, "waiting-on-me"), ["ts-0001-aa"]);
    assert_eq!(members(&rig, &board, "reopened"), ["ts-0012-ll"]);
    assert_eq!(members(&rig, &board, "superseded").len(), 2);
    assert_eq!(members(&rig, &board, "done-with-carries"), ["ts-0006-ff"]);
}

#[test]
fn done_with_carries_lists_a_done_task_whose_carried_item_is_open_and_no_other() {
    let (rig, board) = board();

    let list = listed(&rig, &board, "collide/plan/done-with-carries");

    assert_eq!(ids(&list), ["ts-0006-ff"]);
    assert_eq!(list.view.unwrap().errors, BTreeMap::new());
}

#[test]
fn reopened_lists_an_item_moved_out_of_done_with_a_reason() {
    let (rig, board) = board();

    let list = listed(&rig, &board, "collide/plan/reopened");

    assert_eq!(ids(&list), ["ts-0012-ll"]);
    assert_eq!(list.view.unwrap().errors, BTreeMap::new());
}

#[test]
fn superseded_lists_a_task_and_a_proposal_that_an_incoming_supersedes_link_names_and_no_other() {
    let (rig, board) = board();

    let list = listed(&rig, &board, "collide/plan/superseded");

    assert_eq!(ids(&list), ["pr-0002-bb", "ts-0013-mm"]);
    assert_eq!(list.view.unwrap().errors, BTreeMap::new());
}

#[test]
fn every_view_has_no_item_error_over_the_board_though_most_items_lack_each_field() {
    let (rig, board) = board();

    let found = views(&rig, &board);

    for name in NAMES {
        let entry = found.iter().find(|entry| entry.view.name == name).unwrap();
        assert_eq!(
            (entry.error.as_deref(), entry.error_count),
            (None, 0),
            "{name}"
        );
    }
    let counts: Vec<u32> = NAMES
        .iter()
        .map(|name| {
            found
                .iter()
                .find(|entry| entry.view.name == *name)
                .unwrap()
                .task_count
        })
        .collect();
    assert_eq!(counts, [1, 1, 2, 1]);
}

// ---- what ends each listing ----------------------------------------------------------------------------------------

#[test]
fn done_with_carries_drops_a_task_once_its_open_carried_item_is_done() {
    let (rig, board) = board();

    set_status(&rig, &board, "ts-0007-gg", "done");

    wait_for(&rig, &board, "collide/plan/done-with-carries", &[]);
}

#[test]
fn done_with_carries_drops_a_task_once_its_open_carried_item_is_dropped() {
    let (rig, board) = board();

    set_status(&rig, &board, "ts-0007-gg", "dropped");

    wait_for(&rig, &board, "collide/plan/done-with-carries", &[]);
}

#[test]
fn waiting_on_me_drops_an_item_that_leaves_review_and_the_wait_does_not_come_back_with_it() {
    let (rig, board) = board();

    set_status(&rig, &board, "ts-0001-aa", "active");
    wait_for(&rig, &board, "collide/plan/waiting-on-me", &[]);
    assert!(!text(&rig, "ts-0001-aa").contains("waiting"));
    set_status(&rig, &board, "ts-0001-aa", "review");

    wait_for(&rig, &board, "collide/plan/waiting-on-me", &[]);
}

#[test]
fn waiting_on_me_lists_an_item_when_it_is_given_a_wait_on_a_person_in_review() {
    let (rig, board) = board();

    apply(
        &rig,
        &board,
        "wait",
        "ts-0005-ee",
        json!({ "waiting": "person", "clears": "Read the review" }),
    );

    wait_for(
        &rig,
        &board,
        "collide/plan/waiting-on-me",
        &["ts-0001-aa", "ts-0005-ee"],
    );
}

#[test]
fn reopened_drops_an_item_when_it_is_done_again_and_the_reason_goes_with_it() {
    let (rig, board) = board();

    set_status(&rig, &board, "ts-0012-ll", "done");

    wait_for(&rig, &board, "collide/plan/reopened", &[]);
    let after = text(&rig, "ts-0012-ll");
    assert!(!after.contains("moved_from"), "{after}");
}

#[test]
fn reopened_lists_an_item_that_is_moved_out_of_done_with_a_reason() {
    let (rig, board) = board();

    apply(
        &rig,
        &board,
        "setStatus",
        "ts-0011-kk",
        json!({ "status": "active", "reason": "It broke again" }),
    );

    wait_for(
        &rig,
        &board,
        "collide/plan/reopened",
        &["ts-0011-kk", "ts-0012-ll"],
    );
}
