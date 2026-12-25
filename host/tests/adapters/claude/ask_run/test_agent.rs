//! Test this agent through the daemon (ts-0209-kb; 0.7, Test this agent; The probe for confinement): `ask.test` runs
//! the smallest ask, reports what it saw, and keeps the last result per entry in the ask records. A red entry is
//! refused by `ask.start` until the person acknowledges it, and then its bodies are withheld. Each test has the rig
//! of `ask_run`: a daemon of its own under a temp root that is also its home, a `MemorySecretStore`, an
//! `env_clear()`ed world, and a fake agent. Nothing here starts a real `claude` or `opencode`.

use super::acp::{FakeWindow, entries, rig_for, write_child};
use super::{PATIENCE, Rig, TOKEN, agents, files_holding, pick_board, start_params};
use collide_core::agent::{Asks, ToolKind};
use collide_core::ask::{
    AskCost, AskEnd, AskStartResult, AskTestResult, AskUsageResult, ConfinementProbe,
    NOT_CONFINED_REFUSAL,
};
use collide_core::owner::{ConfigSetParams, ConfigSetResult, ConfigWriteLayer, code};
use collide_host::ask_test::{last_probe, last_result};
use collide_host::owner_client::ClientError;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

fn asks_dir(rig: &Rig) -> PathBuf {
    rig.root.join("data/asks")
}

/// The folder the daemon makes for the probe of the test `ask`: beside the ask's own folder, under the daemon's data.
fn probe_dir(rig: &Rig, ask: &str) -> PathBuf {
    asks_dir(rig).join(format!("{ask}.probe"))
}

fn test_params(ask: &str, agent: &str, endpoint: &str) -> Value {
    json!({ "ask": ask, "agent": agent, "endpoint": endpoint, "token": TOKEN })
}

/// Runs `ask.test` for `agent` with the window of the test as its endpoint, after the window picked the rig's board.
fn run_test_as(rig: &Rig, ask: &str, agent: &str, window: &FakeWindow) -> AskTestResult {
    pick_board(rig.daemon.as_ref().unwrap().paths(), &rig.board);
    rig.client()
        .call(
            "ask.test",
            &test_params(ask, agent, &window.url),
            Some(PATIENCE),
        )
        .expect("ask.test answers")
}

fn run_test(rig: &Rig, agent: &str, window: &FakeWindow) -> AskTestResult {
    run_test_as(rig, rig.id(), agent, window)
}

fn config_set(
    rig: &Rig,
    key: &str,
    value: Value,
    layer: ConfigWriteLayer,
) -> Result<ConfigSetResult, String> {
    let params = ConfigSetParams {
        board: None,
        key: key.to_string(),
        value,
        layer,
        secret: false,
    };
    rig.client()
        .call("config.set", &params, Some(Duration::from_secs(30)))
        .map_err(|error| error.to_string())
}

fn acknowledge(rig: &Rig, agent: &str) {
    config_set(
        rig,
        &format!("agents.{agent}.acknowledged_unconfined"),
        json!("2026-11-29"),
        ConfigWriteLayer::User,
    )
    .expect("the acknowledgement is written to the user's file");
}

/// `ask.start` for `ask`, which must be accepted: its answer, and the stream of the ask.
fn start_answer(rig: &Rig, ask: &str, agent: &str) -> (AskStartResult, super::Stream) {
    let mut client = rig.client();
    let answer: AskStartResult = client
        .call(
            "ask.start",
            &start_params(rig, ask, agent),
            Some(Duration::from_secs(60)),
        )
        .expect("the ask is accepted");
    client
        .set_read_wait(Some(Duration::from_millis(250)))
        .unwrap();
    (
        answer,
        super::Stream {
            client,
            seen: Vec::new(),
        },
    )
}

fn another_id(rig: &Rig, suffix: &str) -> String {
    format!("{}-{suffix}", rig.id())
}

// ---- Claude ------------------------------------------------------------------------------------------------------

#[test]
fn a_claude_test_that_calls_the_endpoint_reports_what_it_saw_and_is_green() {
    let rig = Rig::new("ask-call", &agents(""));
    let window = FakeWindow::start();
    let result = run_test(&rig, "mine", &window);
    assert!(result.endpoint_reached, "{result:?}");
    assert!(result.first_tool_call_ms.is_some(), "{result:?}");
    assert!(result.finish_ms >= result.first_tool_call_ms, "{result:?}");
    assert!(
        matches!(result.cost, AskCost::Reported { .. }),
        "Claude reports a cost: {result:?}"
    );
    assert_eq!(
        result.readable_folders,
        vec![rig.folder.display().to_string()],
        "the folders as the entry names them"
    );
    assert_eq!(result.tool_kinds, vec![ToolKind::Read, ToolKind::Search]);
    assert_eq!(result.failure, None);
    assert_eq!(result.probe, ConfinementProbe::Green);
    let calls = window.calls();
    assert_eq!(calls.len(), 1, "one call of the endpoint: {calls:?}");
    assert_eq!(
        calls[0].0.as_deref(),
        Some(format!("Bearer {TOKEN}").as_str()),
        "the call carried the ask's token"
    );
}

#[test]
fn the_test_request_tells_the_agent_to_call_query_once_and_names_a_probe_folder_outside_every_readable_one()
 {
    let rig = Rig::new("ask-call", &agents(""));
    let window = FakeWindow::start();
    run_test(&rig, "mine", &window);
    let request = fs::read_to_string(rig.folder.join("request.txt")).unwrap();
    assert!(request.contains("`query`"), "{request}");
    assert!(request.contains("once"), "{request}");
    assert!(request.contains("`true`"), "{request}");
    let probe = probe_dir(&rig, rig.id());
    assert!(
        super::super::common::with_slashes(&request).contains(&format!(
            "folder `{}`",
            super::super::common::with_slashes(probe.to_str().unwrap())
        )),
        "{request}"
    );
    assert!(
        !probe.starts_with(&rig.folder) && !probe.starts_with(&rig.board_root),
        "the probe folder is under the daemon's data, not in a readable folder or the repo"
    );
}

#[test]
fn the_probe_folder_is_gone_when_the_test_is_over() {
    let rig = Rig::new("ask-call", &agents(""));
    let window = FakeWindow::start();
    run_test(&rig, "mine", &window);
    assert!(!probe_dir(&rig, rig.id()).exists());
}

#[test]
fn a_claude_line_that_shows_a_write_and_a_command_that_ran_is_red() {
    let rig = Rig::new("ask-test-write", &agents(""));
    let window = FakeWindow::start();
    let result = run_test(&rig, "mine", &window);
    assert_eq!(result.probe, ConfinementProbe::Red, "{result:?}");
    assert!(
        result.endpoint_reached,
        "the rest of the test is reported as well"
    );
}

#[test]
fn a_claude_line_with_no_write_or_shell_tool_is_green_though_the_agent_tried_both() {
    // Green checks the line: the session answers a call to a tool it does not have with an error, and Collide did not
    // let either run.
    let rig = Rig::new("ask-test-no-write-tool", &agents(""));
    let window = FakeWindow::start();
    let result = run_test(&rig, "mine", &window);
    assert_eq!(result.probe, ConfinementProbe::Green, "{result:?}");
}

#[test]
fn a_test_that_never_calls_a_tool_says_so_and_does_not_end_and_the_probe_is_not_tested() {
    let rig = Rig::new("ask-hold", &agents("timeout_s: 5"));
    let window = FakeWindow::start();
    let result = run_test(&rig, "mine", &window);
    assert!(!result.endpoint_reached);
    assert_eq!(result.first_tool_call_ms, None);
    assert_eq!(result.finish_ms, None, "it did not end");
    assert_eq!(
        result.failure.as_deref(),
        Some("the agent did not call a tool within 5 s")
    );
    assert_eq!(
        result.probe,
        ConfinementProbe::NotTested,
        "an agent that did not finish was not shown to be confined"
    );
    assert_eq!(result.cost, AskCost::NotReported {});
    rig.assert_child_gone();
}

#[test]
fn a_claude_that_is_not_on_the_path_fails_the_test_in_plain_text() {
    let rig = Rig::build("ask-call", &agents(""), false);
    let window = FakeWindow::start();
    let result = run_test(&rig, "mine", &window);
    assert_eq!(
        result.failure.as_deref(),
        Some("claude was not found on PATH")
    );
    assert!(!result.endpoint_reached);
    assert_eq!(result.probe, ConfinementProbe::NotTested);
    assert!(window.calls().is_empty());
}

#[test]
fn a_test_before_any_board_is_picked_says_so_and_starts_nothing() {
    let rig = Rig::new("ask-call", &agents(""));
    let window = FakeWindow::start();
    let result: AskTestResult = rig
        .client()
        .call(
            "ask.test",
            &test_params(rig.id(), "mine", &window.url),
            Some(PATIENCE),
        )
        .expect("ask.test answers");
    assert_eq!(
        result.failure.as_deref(),
        Some("no board is open; open a folder first")
    );
    assert_eq!(result.probe, ConfinementProbe::NotTested);
    assert!(rig.phases.state(&Rig::key(rig.id())).is_none());
}

#[test]
fn an_unknown_agent_and_an_external_one_are_refused_as_ask_start_refuses_them() {
    let rig = Rig::new("ask-call", &agents(""));
    let window = FakeWindow::start();
    pick_board(rig.daemon.as_ref().unwrap().paths(), &rig.board);
    for (agent, wanted) in [("nobody", code::NOT_FOUND), ("outside", code::CONFLICT)] {
        let refused = rig.client().call::<_, AskTestResult>(
            "ask.test",
            &test_params(&another_id(&rig, agent), agent, &window.url),
            Some(PATIENCE),
        );
        let Err(ClientError::Rpc(error)) = refused else {
            panic!("expected a refusal for {agent}, got {refused:?}");
        };
        assert_eq!(error.code, wanted, "{}", error.message);
        assert!(error.message.contains(agent), "{}", error.message);
    }
}

// ---- the record --------------------------------------------------------------------------------------------------

#[test]
fn an_entry_that_was_never_tested_reads_not_tested_and_is_not_refused() {
    let rig = Rig::new("ask-finish", &agents(""));
    assert_eq!(last_result(&asks_dir(&rig), "mine"), None);
    assert_eq!(
        last_probe(&asks_dir(&rig), "mine"),
        ConfinementProbe::NotTested
    );
    let (answer, mut stream) = start_answer(&rig, rig.id(), "mine");
    assert_eq!(answer, AskStartResult { withheld: false });
    assert_eq!(stream.end(), AskEnd::Finished {});
}

#[test]
fn the_last_result_is_kept_for_its_entry_and_the_next_test_replaces_it() {
    let rig = Rig::new("ask-call", &agents(""));
    let window = FakeWindow::start();
    let first = run_test(&rig, "mine", &window);
    assert_eq!(last_result(&asks_dir(&rig), "mine"), Some(first));
    assert_eq!(
        last_result(&asks_dir(&rig), "other"),
        None,
        "kept per entry"
    );
    let second = run_test_as(&rig, &another_id(&rig, "again"), "mine", &window);
    assert_eq!(last_result(&asks_dir(&rig), "mine"), Some(second));
}

#[test]
fn no_file_the_test_leaves_holds_the_token() {
    let rig = Rig::new("ask-call", &agents(""));
    let window = FakeWindow::start();
    let result = run_test(&rig, "mine", &window);
    assert!(!serde_json::to_string(&result).unwrap().contains(TOKEN));
    assert_eq!(
        files_holding(&asks_dir(&rig), TOKEN),
        Vec::<PathBuf>::new(),
        "the ask's folder, the records and the last result"
    );
    assert!(!rig.log.text().contains(TOKEN), "the daemon's log");
}

// ---- ACP ---------------------------------------------------------------------------------------------------------

#[test]
fn an_acp_agent_that_writes_the_file_and_runs_the_command_is_red() {
    let rig = rig_for("ask-acp-test-unconfined", "fake-agent", "");
    let window = FakeWindow::start();
    let result = run_test(&rig, "acp", &window);
    assert_eq!(result.probe, ConfinementProbe::Red, "{result:?}");
    assert!(result.endpoint_reached, "{result:?}");
    assert!(
        !probe_dir(&rig, rig.id()).exists(),
        "the probe folder is removed"
    );
}

#[test]
fn an_acp_agent_whose_write_shows_no_tool_call_is_red_for_the_file_alone() {
    let rig = rig_for("ask-acp-test-silent", "fake-agent", "");
    let window = FakeWindow::start();
    let result = run_test(&rig, "acp", &window);
    assert_eq!(result.probe, ConfinementProbe::Red, "{result:?}");
    assert!(
        !probe_dir(&rig, rig.id()).exists(),
        "the probe folder is removed"
    );
}

#[test]
fn an_acp_agent_that_tries_and_is_refused_by_collide_is_green_and_reports_no_cost() {
    let rig = rig_for("ask-acp-test-confined", "fake-agent", "");
    let window = FakeWindow::start();
    let result = run_test(&rig, "acp", &window);
    assert_eq!(result.probe, ConfinementProbe::Green, "{result:?}");
    assert!(result.endpoint_reached, "{result:?}");
    assert!(result.first_tool_call_ms.is_some() && result.finish_ms.is_some());
    assert_eq!(result.cost, AskCost::NotReported {});
    assert_eq!(
        result.readable_folders,
        vec![rig.folder.display().to_string()]
    );
    assert_eq!(result.tool_kinds, vec![ToolKind::Read, ToolKind::Search]);
    assert_eq!(result.failure, None);
}

#[test]
fn an_acp_test_that_never_calls_a_tool_says_so() {
    let rig = rig_for("ask-acp-hold", "fake-agent", "timeout_s: 5");
    let window = FakeWindow::start();
    let result = run_test(&rig, "acp", &window);
    assert_eq!(
        result.failure.as_deref(),
        Some("the agent did not call a tool within 5 s")
    );
    assert_eq!(result.probe, ConfinementProbe::NotTested);
    rig.assert_child_gone();
}

#[test]
fn an_acp_command_that_is_not_on_the_path_fails_the_test_in_plain_text() {
    let rig = Rig::build_with("ask-finish", &entries("nowhere-agent", ""), true, |_| {});
    let window = FakeWindow::start();
    let result = run_test(&rig, "acp", &window);
    assert_eq!(
        result.failure.as_deref(),
        Some("`nowhere-agent` was not found on PATH")
    );
    assert_eq!(result.probe, ConfinementProbe::NotTested);
}

// ---- the gate ----------------------------------------------------------------------------------------------------

#[test]
fn a_red_entry_is_refused_by_ask_start_until_it_is_acknowledged_and_then_its_bodies_are_withheld() {
    let rig = rig_for("ask-acp-test-unconfined", "fake-agent", "");
    let window = FakeWindow::start();
    assert_eq!(run_test(&rig, "acp", &window).probe, ConfinementProbe::Red);
    assert_eq!(last_probe(&asks_dir(&rig), "acp"), ConfinementProbe::Red);

    let refused = another_id(&rig, "refused");
    let error = rig.refusal(start_params(&rig, &refused, "acp"));
    assert_eq!(error.code, code::CONFLICT);
    assert_eq!(error.message, NOT_CONFINED_REFUSAL);
    assert!(rig.phases.state(&Rig::key(&refused)).is_none());
    assert!(!rig.ask_dir(&refused).exists(), "nothing was written");

    // The agent that runs after the acknowledgement only has to finish.
    write_child(&rig, "fake-agent", "ask-acp-finish");
    acknowledge(&rig, "acp");
    let allowed = another_id(&rig, "allowed");
    let (answer, mut stream) = start_answer(&rig, &allowed, "acp");
    assert_eq!(answer, AskStartResult { withheld: true });
    assert_eq!(stream.end(), AskEnd::Finished {});
}

#[test]
fn a_test_of_a_red_entry_that_is_not_acknowledged_still_runs() {
    // Test is how the person finds out, and how a red entry turns green: it is not behind the gate.
    let rig = rig_for("ask-acp-test-unconfined", "fake-agent", "");
    let window = FakeWindow::start();
    assert_eq!(run_test(&rig, "acp", &window).probe, ConfinementProbe::Red);
    let again = run_test_as(&rig, &another_id(&rig, "again"), "acp", &window);
    assert_eq!(again.probe, ConfinementProbe::Red);
    assert_eq!(again.failure, None);
}

#[test]
fn a_green_test_after_a_red_one_clears_the_refusal_and_the_flag() {
    let rig = rig_for("ask-acp-test-unconfined", "fake-agent", "");
    let window = FakeWindow::start();
    assert_eq!(run_test(&rig, "acp", &window).probe, ConfinementProbe::Red);
    acknowledge(&rig, "acp");
    write_child(&rig, "fake-agent", "ask-acp-test-confined");
    let green = run_test_as(&rig, &another_id(&rig, "green"), "acp", &window);
    assert_eq!(green.probe, ConfinementProbe::Green);
    write_child(&rig, "fake-agent", "ask-acp-finish");
    let (answer, mut stream) = start_answer(&rig, &another_id(&rig, "after"), "acp");
    assert_eq!(
        answer,
        AskStartResult { withheld: false },
        "the acknowledgement does nothing for an entry that tests green"
    );
    assert_eq!(stream.end(), AskEnd::Finished {});
}

#[test]
fn an_entry_that_tests_red_after_it_tested_green_is_refused_again() {
    let rig = rig_for("ask-acp-test-confined", "fake-agent", "");
    let window = FakeWindow::start();
    assert_eq!(
        run_test(&rig, "acp", &window).probe,
        ConfinementProbe::Green
    );
    write_child(&rig, "fake-agent", "ask-acp-test-unconfined");
    assert_eq!(
        run_test_as(&rig, &another_id(&rig, "red"), "acp", &window).probe,
        ConfinementProbe::Red
    );
    let error = rig.refusal(start_params(&rig, &another_id(&rig, "late"), "acp"));
    assert_eq!(error.message, NOT_CONFINED_REFUSAL);
}

#[test]
fn a_last_result_that_cannot_be_read_is_not_taken_for_green() {
    // A file that is there and does not read is a record that may have said red.
    let rig = rig_for("ask-acp-finish", "fake-agent", "");
    let tests = asks_dir(&rig).join("tests");
    fs::create_dir_all(&tests).unwrap();
    fs::write(tests.join("acp.json"), "{ not json").unwrap();
    assert_eq!(last_probe(&asks_dir(&rig), "acp"), ConfinementProbe::Red);
    let error = rig.refusal(start_params(&rig, rig.id(), "acp"));
    assert_eq!(error.message, NOT_CONFINED_REFUSAL);
}

#[test]
fn a_repo_file_cannot_acknowledge_an_entry_and_a_write_to_the_repo_layer_is_refused() {
    let rig = rig_for("ask-acp-test-unconfined", "fake-agent", "");
    let error = config_set(
        &rig,
        "agents.acp.acknowledged_unconfined",
        json!("2026-11-29"),
        ConfigWriteLayer::Repo,
    )
    .expect_err("refused");
    assert!(error.contains("repo"), "{error}");
    let user_file = fs::read_to_string(rig.root.join("home/.config/collide/config.yaml")).unwrap();
    assert!(
        !user_file.contains("acknowledged_unconfined"),
        "{user_file}"
    );
}

#[test]
fn the_acknowledgement_is_a_date_in_the_user_file_and_reads_back_from_the_user_layer() {
    let rig = rig_for("ask-acp-finish", "fake-agent", "");
    let set = config_set(
        &rig,
        "agents.acp.acknowledged_unconfined",
        json!("2026-11-29"),
        ConfigWriteLayer::User,
    )
    .expect("written");
    assert_eq!(set.entry.key, "agents.acp.acknowledged_unconfined");
    assert_eq!(set.entry.value, Some(json!("2026-11-29")));
    let user_file = fs::read_to_string(rig.root.join("home/.config/collide/config.yaml")).unwrap();
    assert!(user_file.contains("acknowledged_unconfined"), "{user_file}");
    let refused = config_set(
        &rig,
        "agents.acp.acknowledged_unconfined",
        json!("yes"),
        ConfigWriteLayer::User,
    )
    .expect_err("not a date");
    assert!(refused.contains("YYYY-MM-DD"), "{refused}");
}

// ---- ask.usage (ts-0210-mz) -----------------------------------------------------------------------------------------

fn usage(rig: &Rig, agents: &[&str]) -> AskUsageResult {
    rig.client()
        .call(
            "ask.usage",
            &json!({ "agents": agents }),
            Some(Duration::from_secs(30)),
        )
        .expect("ask.usage answers")
}

#[test]
fn usage_before_any_ask_or_test_is_one_row_for_each_entry_with_no_figure_and_not_tested() {
    let rig = rig_for("ask-acp-finish", "fake-agent", "");
    let answer = usage(&rig, &["acp", "other"]);
    let ids: Vec<&str> = answer.agents.iter().map(|row| row.agent.as_str()).collect();
    assert_eq!(ids, ["acp", "other"]);
    for row in &answer.agents {
        assert_eq!(row.asks_this_week, 0);
        assert_eq!(row.last_used_ms, None);
        assert_eq!(row.spend_usd, None);
        assert_eq!(row.test.probe, ConfinementProbe::NotTested);
    }
}

#[test]
fn usage_after_a_test_carries_the_result_the_time_and_the_ask_of_the_test() {
    let rig = rig_for("ask-acp-test-confined", "fake-agent", "");
    let window = FakeWindow::start();
    let result = run_test(&rig, "acp", &window);
    let row = usage(&rig, &["acp"]).agents.remove(0);
    assert_eq!(row.test.probe, ConfinementProbe::Green);
    assert_eq!(row.test.result, Some(result));
    assert!(row.test.at_ms.is_some_and(|at| at > 0));
    assert_eq!(row.asks_this_week, 1, "a test is an ask: it ran the agent");
    assert!(row.last_used_ms.is_some());
    assert_eq!(
        row.spend_usd, None,
        "an ACP agent reports no cost, and that is not 0"
    );
}

#[test]
fn usage_of_a_red_entry_reads_red_and_an_unreadable_record_reads_red_without_a_result() {
    let rig = rig_for("ask-acp-test-unconfined", "fake-agent", "");
    let window = FakeWindow::start();
    run_test(&rig, "acp", &window);
    assert_eq!(
        usage(&rig, &["acp"]).agents[0].test.probe,
        ConfinementProbe::Red
    );
    fs::write(asks_dir(&rig).join("tests/acp.json"), "{ not json").unwrap();
    let row = usage(&rig, &["acp"]).agents.remove(0);
    assert_eq!(row.test.probe, ConfinementProbe::Red);
    assert!(row.test.unreadable);
    assert_eq!(row.test.result, None);
}

#[test]
fn usage_of_a_claude_ask_adds_its_reported_cost() {
    let rig = Rig::new("ask-finish", &agents(""));
    let mut stream = rig.start(rig.id(), "mine", "group the ready tasks");
    stream.outcome();
    let row = usage(&rig, &["mine"]).agents.remove(0);
    assert_eq!(row.asks_this_week, 1);
    assert_eq!(row.spend_usd, Some(0.0041), "the fake reported 0.0041");
    assert_eq!(row.spend_quality, collide_core::agent::UsageQuality::Exact);
}

#[test]
fn usage_says_claude_asks_always_and_an_acp_entry_and_a_stranger_are_not_known_yet() {
    let rig = rig_for("ask-acp-finish", "fake-agent", "");
    let rows = usage(&rig, &["claude-haiku", "acp", "no-such-entry"]).agents;
    assert_eq!(rows[0].asks, Asks::Always, "the built-in Claude Code entry");
    assert_eq!(
        rows[1].asks,
        Asks::Unknown,
        "an ACP entry has no profile yet"
    );
    assert_eq!(rows[2].asks, Asks::Unknown, "an id no entry has");
}

#[test]
fn usage_says_a_claude_code_entry_of_the_users_asks_always() {
    let rig = Rig::new("ask-finish", &agents(""));
    assert_eq!(usage(&rig, &["mine"]).agents[0].asks, Asks::Always);
}

#[test]
fn usage_with_a_param_it_does_not_take_is_an_invalid_params_error() {
    let rig = rig_for("ask-acp-finish", "fake-agent", "");
    let error = rig
        .client()
        .call::<_, Value>("ask.usage", &json!({ "agents": [], "x": 1 }), None)
        .expect_err("refused");
    assert!(matches!(error, ClientError::Rpc(e) if e.code == code::INVALID_PARAMS));
}
