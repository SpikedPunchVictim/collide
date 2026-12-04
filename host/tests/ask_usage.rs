//! What `ask.usage` reads from the ask records (ts-0210-mz; 0.3, Usage; 0.7, Test this agent): the last use of each
//! entry, its asks and spend in the last seven days with how far the spend can be trusted, and its last test result.
//! The records are files of a `TempRoot`, written here in the shape `ask_runner` writes them; nothing runs.

mod common;

use collide_core::agent::{Asks, UsageQuality};
use collide_core::ask::{AskCost, AskTestResult, ConfinementProbe};
use collide_host::ask_test::write_last;
use collide_host::ask_usage::{WEEK_MS, usage_of};
use common::TempRoot;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const NOW: u64 = 1_800_000_000_000;

fn names(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

fn cost(amount: f64) -> Value {
    json!({ "type": "reported", "cost": { "amount": amount, "currency": "USD" } })
}

fn record(asks: &Path, ask: &str, agent: &str, ended_ms: u64, cost: Value, quality: &str) {
    let dir = asks.join(ask);
    fs::create_dir_all(&dir).unwrap();
    let record = json!({
        "ask": ask, "agent": agent, "started_ms": ended_ms - 10, "ended_ms": ended_ms, "duration_ms": 10,
        "outcome": { "end": { "type": "finished" }, "cost": cost, "quality": quality },
    });
    fs::write(dir.join("record.json"), record.to_string()).unwrap();
}

fn unreported() -> Value {
    json!({ "type": "not_reported" })
}

fn result(probe: ConfinementProbe) -> AskTestResult {
    AskTestResult {
        endpoint_reached: true,
        first_tool_call_ms: Some(2400),
        finish_ms: Some(4000),
        cost: AskCost::NotReported {},
        readable_folders: vec!["/a".to_string()],
        tool_kinds: vec![],
        failure: None,
        probe,
    }
}

fn one(asks: &Path, id: &str) -> collide_core::ask::AgentUsage {
    usage_of(asks, &names(&[id]), NOW, &|_| Asks::Unknown).remove(0)
}

#[test]
fn an_entry_with_no_record_and_no_test_has_no_figure_and_is_not_tested() {
    let root = TempRoot::new();
    let row = one(root.path(), "mine");
    assert_eq!(row.agent, "mine");
    assert_eq!(row.last_used_ms, None);
    assert_eq!(row.asks_this_week, 0);
    assert_eq!(row.spend_usd, None);
    assert_eq!(row.spend_quality, UsageQuality::Unreported);
    assert_eq!(row.test.probe, ConfinementProbe::NotTested);
    assert_eq!(row.test.result, None);
    assert!(!row.test.unreadable);
}

#[test]
fn one_row_for_each_id_asked_in_the_order_asked() {
    let root = TempRoot::new();
    let rows = usage_of(root.path(), &names(&["b", "a", "c"]), NOW, &|_| {
        Asks::Unknown
    });
    let ids: Vec<&str> = rows.iter().map(|row| row.agent.as_str()).collect();
    assert_eq!(ids, ["b", "a", "c"]);
}

#[test]
fn the_last_use_is_the_newest_end_and_the_spend_adds_the_asks_of_the_week() {
    let root = TempRoot::new();
    record(root.path(), "a1", "mine", NOW - 3000, cost(0.25), "exact");
    record(root.path(), "a2", "mine", NOW - 1000, cost(0.5), "exact");
    record(root.path(), "a3", "other", NOW - 10, cost(9.0), "exact");
    let row = one(root.path(), "mine");
    assert_eq!(row.last_used_ms, Some(NOW - 1000));
    assert_eq!(row.asks_this_week, 2);
    assert_eq!(row.spend_usd, Some(0.75));
    assert_eq!(row.spend_quality, UsageQuality::Exact);
}

#[test]
fn an_ask_just_inside_seven_days_counts_and_one_just_outside_does_not_but_still_is_the_last_use() {
    let root = TempRoot::new();
    record(root.path(), "in", "mine", NOW - WEEK_MS, cost(1.0), "exact");
    record(
        root.path(),
        "out",
        "mine",
        NOW - WEEK_MS - 1,
        cost(100.0),
        "exact",
    );
    let row = one(root.path(), "mine");
    assert_eq!(row.asks_this_week, 1);
    assert_eq!(row.spend_usd, Some(1.0));
    let old = TempRoot::new();
    record(
        old.path(),
        "out",
        "mine",
        NOW - WEEK_MS - 1,
        cost(100.0),
        "exact",
    );
    let row = one(old.path(), "mine");
    assert_eq!(row.last_used_ms, Some(NOW - WEEK_MS - 1));
    assert_eq!(row.asks_this_week, 0);
    assert_eq!(row.spend_usd, None);
}

#[test]
fn asks_that_report_no_cost_make_the_spend_unreported_and_never_zero() {
    let root = TempRoot::new();
    record(
        root.path(),
        "a1",
        "acp",
        NOW - 5,
        unreported(),
        "unreported",
    );
    record(
        root.path(),
        "a2",
        "acp",
        NOW - 6,
        unreported(),
        "unreported",
    );
    let row = one(root.path(), "acp");
    assert_eq!(row.asks_this_week, 2);
    assert_eq!(row.spend_usd, None);
    assert_eq!(row.spend_quality, UsageQuality::Unreported);
}

#[test]
fn a_week_where_only_some_asks_reported_a_cost_is_partial() {
    let root = TempRoot::new();
    record(root.path(), "a1", "mine", NOW - 5, cost(0.5), "exact");
    record(
        root.path(),
        "a2",
        "mine",
        NOW - 6,
        unreported(),
        "unreported",
    );
    let row = one(root.path(), "mine");
    assert_eq!(row.spend_usd, Some(0.5));
    assert_eq!(row.spend_quality, UsageQuality::Partial);
}

#[test]
fn a_cost_whose_quality_is_partial_keeps_the_sum_partial() {
    let root = TempRoot::new();
    record(root.path(), "a1", "mine", NOW - 5, cost(0.5), "partial");
    assert_eq!(
        one(root.path(), "mine").spend_quality,
        UsageQuality::Partial
    );
}

#[test]
fn a_record_that_cannot_be_read_and_the_tests_folder_are_not_asks() {
    let root = TempRoot::new();
    fs::create_dir_all(root.join("broken")).unwrap();
    fs::write(root.join("broken/record.json"), "{ not json").unwrap();
    fs::create_dir_all(root.join("empty")).unwrap();
    record(root.path(), "a1", "mine", NOW - 5, cost(0.5), "exact");
    write_last(root.path(), "mine", &result(ConfinementProbe::Green)).unwrap();
    assert_eq!(one(root.path(), "mine").asks_this_week, 1);
}

#[test]
fn the_last_test_is_read_with_its_time_and_its_result() {
    let root = TempRoot::new();
    let kept = result(ConfinementProbe::Green);
    write_last(root.path(), "mine", &kept).unwrap();
    let row = one(root.path(), "mine");
    assert_eq!(row.test.probe, ConfinementProbe::Green);
    assert_eq!(row.test.result, Some(kept));
    assert!(row.test.at_ms.is_some_and(|at| at > 0));
    assert!(!row.test.unreadable);
}

#[test]
fn a_red_test_reads_red() {
    let root = TempRoot::new();
    write_last(root.path(), "mine", &result(ConfinementProbe::Red)).unwrap();
    assert_eq!(one(root.path(), "mine").test.probe, ConfinementProbe::Red);
}

#[test]
fn a_test_record_that_cannot_be_read_is_red_and_never_green_or_not_tested() {
    let root = TempRoot::new();
    fs::create_dir_all(root.join("tests")).unwrap();
    fs::write(root.join("tests/mine.json"), "garbage").unwrap();
    let row = one(root.path(), "mine");
    assert_eq!(row.test.probe, ConfinementProbe::Red);
    assert!(row.test.unreadable);
    assert_eq!(row.test.result, None);
}

#[test]
fn an_id_that_cannot_name_a_file_has_no_test_and_no_asks() {
    let root = TempRoot::new();
    let row = one(root.path(), "../escape");
    assert_eq!(row.test.probe, ConfinementProbe::NotTested);
    assert_eq!(row.asks_this_week, 0);
}

#[test]
fn each_row_says_what_the_lookup_says_for_its_entry() {
    let root = TempRoot::new();
    let lookup = |id: &str| if id == "a" { Asks::Always } else { Asks::Never };
    let rows = usage_of(root.path(), &names(&["a", "b"]), NOW, &lookup);
    assert_eq!(rows[0].asks, Asks::Always);
    assert_eq!(rows[1].asks, Asks::Never);
}

// ---- the ports an ACP agent opened (ts-0210-mz; 0.3, An ACP agent's listener) ---------------------------------------

/// Adds the `listeners` of an ACP ask's record (`ListenerLog::to_json`) to the record `record` wrote.
fn with_listeners(asks: &Path, ask: &str, listeners: Value) {
    let path = asks.join(ask).join("record.json");
    let mut record: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    record["listeners"] = listeners;
    fs::write(path, record.to_string()).unwrap();
}

fn port(address: &str, port: u16) -> Value {
    json!({ "address": address, "port": port })
}

fn check(when: &str, found: Vec<Value>, problem: Value) -> Value {
    json!({ "when": when, "found": found, "problem": problem })
}

fn logged(checks: Vec<Value>, found: Vec<Value>) -> Value {
    json!({ "checks": checks, "found": found })
}

fn listening(row: &collide_core::ask::AgentUsage) -> Vec<(String, u16)> {
    row.listening
        .iter()
        .map(|l| (l.address.clone(), l.port))
        .collect()
}

#[test]
fn a_port_found_on_the_latest_ask_is_named() {
    let root = TempRoot::new();
    let asks = root.path();
    record(asks, "a1", "mine", NOW - 100, unreported(), "unreported");
    with_listeners(
        asks,
        "a1",
        logged(
            vec![
                check("after_start", vec![port("127.0.0.1", 4096)], Value::Null),
                check("at_end", vec![port("127.0.0.1", 4096)], Value::Null),
            ],
            vec![port("127.0.0.1", 4096)],
        ),
    );
    assert_eq!(
        listening(&one(asks, "mine")),
        [("127.0.0.1".to_string(), 4096)]
    );
}

#[test]
fn checks_that_looked_and_found_nothing_name_no_port() {
    let root = TempRoot::new();
    let asks = root.path();
    record(asks, "a1", "mine", NOW - 100, unreported(), "unreported");
    let looked = vec![
        check("after_start", vec![], Value::Null),
        check("at_end", vec![], Value::Null),
    ];
    with_listeners(asks, "a1", logged(looked, vec![]));
    assert!(one(asks, "mine").listening.is_empty());
}

#[test]
fn checks_that_all_had_a_problem_did_not_look_and_say_nothing() {
    let root = TempRoot::new();
    let asks = root.path();
    record(asks, "a1", "mine", NOW - 100, unreported(), "unreported");
    let blind = vec![
        check("after_start", vec![], json!("lsof failed")),
        check("at_end", vec![], json!("the agent had ended")),
    ];
    with_listeners(asks, "a1", logged(blind, vec![]));
    assert!(one(asks, "mine").listening.is_empty());
}

#[test]
fn the_ports_are_those_of_the_latest_ask_that_has_a_listeners_object() {
    let root = TempRoot::new();
    let asks = root.path();
    record(asks, "old", "mine", NOW - 300, unreported(), "unreported");
    with_listeners(asks, "old", logged(vec![], vec![port("127.0.0.1", 1111)]));
    record(asks, "mid", "mine", NOW - 200, unreported(), "unreported");
    with_listeners(asks, "mid", logged(vec![], vec![port("*", 2222)]));
    // The newest record has none (a Claude ask records `listeners: null`): it is passed over.
    record(asks, "new", "mine", NOW - 100, unreported(), "unreported");
    with_listeners(asks, "new", Value::Null);
    assert_eq!(listening(&one(asks, "mine")), [("*".to_string(), 2222)]);
}

#[test]
fn a_newer_ask_that_found_nothing_is_not_told_with_an_older_ports() {
    let root = TempRoot::new();
    let asks = root.path();
    record(asks, "old", "mine", NOW - 300, unreported(), "unreported");
    with_listeners(asks, "old", logged(vec![], vec![port("127.0.0.1", 1111)]));
    record(asks, "new", "mine", NOW - 100, unreported(), "unreported");
    with_listeners(asks, "new", logged(vec![], vec![]));
    assert!(one(asks, "mine").listening.is_empty());
}

#[test]
fn another_entrys_ports_are_not_named_and_many_ports_are_all_named() {
    let root = TempRoot::new();
    let asks = root.path();
    record(asks, "a1", "other", NOW - 100, unreported(), "unreported");
    with_listeners(asks, "a1", logged(vec![], vec![port("127.0.0.1", 9)]));
    record(asks, "a2", "mine", NOW - 100, unreported(), "unreported");
    with_listeners(
        asks,
        "a2",
        logged(vec![], vec![port("*", 8080), port("127.0.0.1", 4096)]),
    );
    assert_eq!(
        listening(&one(asks, "mine")),
        [("*".to_string(), 8080), ("127.0.0.1".to_string(), 4096)]
    );
}
