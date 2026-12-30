//! The size of each tool result (ts-0064-hw; 0.13, Token and context metrics: tool-result bytes). The event holds the
//! size and the call's id, never the content, which is untrusted and may be large.

use super::fake::{assigned, play};
use super::session::{allow_all, events, line, named, session};
use collide_core::adapter::AgentSession;
use collide_core::agent::AgentEvent;
use serde_json::{Value, json};

fn result_of(id: &str, content: Value) -> Vec<u8> {
    line(
        json!({"type": "user", "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": id, "is_error": false, "content": content}]}}),
    )
}

fn sizes(events: &[AgentEvent]) -> Vec<(String, u64)> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::ToolResultSize {
                tool_call_id,
                bytes,
                ..
            } => Some((tool_call_id.clone(), *bytes)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_text_result_is_its_length_in_bytes_not_in_characters() {
    let mut session = session();
    let step = session.feed(&result_of("toolu_1", json!("héllo")), 1);
    assert_eq!(sizes(&events(&step)), [("toolu_1".to_string(), 6)]);
}

#[test]
fn a_result_of_content_blocks_is_the_text_of_its_text_blocks_and_the_json_of_any_other() {
    let mut session = session();
    let image = json!({"type": "image", "source": {"type": "base64", "data": "AAAA"}});
    let expected = 3 + 2 + serde_json::to_string(&image).unwrap().len() as u64;
    let content = json!([{"type": "text", "text": "abc"}, {"type": "text", "text": "de"}, image]);
    let step = session.feed(&result_of("toolu_1", content), 1);
    assert_eq!(sizes(&events(&step)), [("toolu_1".to_string(), expected)]);
}

#[test]
fn an_empty_result_is_zero_bytes_and_a_result_with_no_content_has_no_size() {
    let mut session = session();
    let empty = session.feed(&result_of("toolu_1", json!("")), 1);
    assert_eq!(sizes(&events(&empty)), [("toolu_1".to_string(), 0)]);
    let none = line(json!({"type": "user", "message": {"content": [
        {"type": "tool_result", "tool_use_id": "toolu_2", "is_error": false}]}}));
    assert!(sizes(&events(&session.feed(&none, 1))).is_empty());
}

#[test]
fn several_results_in_one_line_each_have_a_size_in_order() {
    let mut session = session();
    let user = line(json!({"type": "user", "message": {"content": [
        {"type": "tool_result", "tool_use_id": "a", "content": "xx"},
        {"type": "tool_result", "tool_use_id": "b", "content": "yyyy"}]}}));
    assert_eq!(
        sizes(&events(&session.feed(&user, 1))),
        [("a".to_string(), 2), ("b".to_string(), 4)]
    );
}

#[test]
fn a_refused_calls_result_has_a_size_too_before_the_refusal() {
    let mut session = session();
    let user = line(json!({"type": "user", "message": {"content": [
        {"type": "tool_result", "tool_use_id": "a", "is_error": true, "content": "Refused."}]},
        "tool_result_meta": [{"id": "a", "non_execution_kind": "permission_denied",
            "permission_decision": {"decision": "reject", "source": "hook"}}]}));
    let all = events(&session.feed(&user, 1));
    assert!(matches!(
        &all[..],
        [
            AgentEvent::ToolResultSize {
                bytes: 8,
                failed: true,
                ..
            },
            AgentEvent::ToolRefused { .. }
        ]
    ));
}

#[test]
fn a_line_with_no_tool_result_has_no_size() {
    let mut session = session();
    let user =
        line(json!({"type": "user", "message": {"content": [{"type": "text", "text": "hi"}]}}));
    assert!(sizes(&events(&session.feed(&user, 1))).is_empty());
}

#[test]
fn the_event_has_no_place_for_the_content() {
    let mut session = session();
    let step = session.feed(&result_of("toolu_1", json!("SECRET-CONTENT-MARKER")), 1);
    let written = serde_json::to_string(&events(&step)).unwrap();
    assert!(!written.contains("SECRET"), "{written}");
}

#[test]
fn the_report_recording_gives_the_size_of_each_of_its_two_results() {
    let played = play("report", assigned(), &["go"], allow_all);
    let all = named(&played);
    assert_eq!(
        sizes(&all).len(),
        played
            .agent_events()
            .iter()
            .filter(|e| matches!(e, AgentEvent::ToolCall { .. }))
            .count()
    );
    assert!(!sizes(&all).is_empty());
}

fn call_of(id: &str, name: &str) -> Vec<u8> {
    line(json!({
        "type": "assistant",
        "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": id, "name": name, "input": {}}
        ]}
    }))
}

#[test]
fn bash_persisted_output_and_mcp_max_tokens_mark_oversized_without_keeping_content() {
    let mut session = session();
    session.feed(&call_of("b1", "Bash"), 1);
    let bash = line(json!({
        "type": "user",
        "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "b1", "is_error": false, "content": "<persisted-output>SECRET</persisted-output>"}
        ]},
        "tool_use_result": {"persistedOutputPath": "/tmp/tool-results/b1.txt", "persistedOutputSize": 43893}
    }));
    let bash_events = events(&session.feed(&bash, 2));
    assert!(matches!(
        &bash_events[..],
        [AgentEvent::ToolResultSize { tool_call_id, oversized: true, failed: false, .. }] if tool_call_id == "b1"
    ));

    let template = "Error: result (150,000 characters across 1 line) exceeds maximum allowed tokens. Output has been saved to /tmp/m1.txt";

    // MCP tool with is_error: null matching the fixed template is oversized.
    session.feed(&call_of("m1", "mcp__big__fetch"), 3);
    let mcp_null = line(json!({
        "type": "user",
        "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "m1", "is_error": null, "content": template}
        ]}
    }));
    let mcp_null_events = events(&session.feed(&mcp_null, 4));
    assert!(matches!(
        &mcp_null_events[..],
        [AgentEvent::ToolResultSize { tool_call_id, oversized: true, failed: false, .. }] if tool_call_id == "m1"
    ));

    // MCP tool with is_error omitted matching the fixed template is oversized.
    session.feed(&call_of("m2", "mcp__big__fetch"), 5);
    let mcp_omitted = line(json!({
        "type": "user",
        "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "m2", "content": template}
        ]}
    }));
    let mcp_omitted_events = events(&session.feed(&mcp_omitted, 6));
    assert!(matches!(
        &mcp_omitted_events[..],
        [AgentEvent::ToolResultSize { tool_call_id, oversized: true, failed: false, .. }] if tool_call_id == "m2"
    ));

    let normal = events(&session.feed(&result_of("n1", json!("ok")), 7));
    assert!(matches!(
        &normal[..],
        [AgentEvent::ToolResultSize { tool_call_id, oversized: false, .. }] if tool_call_id == "n1"
    ));
}

#[test]
fn non_mcp_tools_and_explicit_is_error_flags_do_not_trigger_mcp_oversized() {
    let mut session = session();
    let template = "Error: result (150,000 characters across 1 line) exceeds maximum allowed tokens. Output has been saved to /tmp/x.txt";

    for (id, tool) in [("r1", "Read"), ("g1", "Grep"), ("b1", "Bash")] {
        session.feed(&call_of(id, tool), 1);
        let msg = line(json!({
            "type": "user",
            "message": {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": id, "is_error": null, "content": template}
            ]}
        }));
        let out = events(&session.feed(&msg, 2));
        assert!(
            matches!(&out[..], [AgentEvent::ToolResultSize { tool_call_id, oversized: false, .. }] if tool_call_id == id),
            "expected {tool} not to be marked oversized, got {out:?}"
        );
    }

    // MCP result with explicit is_error: false or true is not the over-limit error shape.
    for (id, is_error) in [("m_false", false), ("m_true", true)] {
        session.feed(&call_of(id, "mcp__big__fetch"), 3);
        let msg = line(json!({
            "type": "user",
            "message": {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": id, "is_error": is_error, "content": template}
            ]}
        }));
        let out = events(&session.feed(&msg, 4));
        assert!(
            matches!(&out[..], [AgentEvent::ToolResultSize { tool_call_id, oversized: false, .. }, ..] if tool_call_id == id),
            "expected is_error={is_error} not to be marked oversized, got {out:?}"
        );
    }

    // MCP result with is_error: null containing bare substring (not fixed template) is not oversized.
    session.feed(&call_of("m_sub", "mcp__big__fetch"), 5);
    let sub = line(json!({
        "type": "user",
        "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "m_sub", "is_error": null,
             "content": "docs mention exceeds maximum allowed tokens in prose"}
        ]}
    }));
    let out = events(&session.feed(&sub, 6));
    assert!(matches!(
        &out[..],
        [AgentEvent::ToolResultSize { tool_call_id, oversized: false, .. }] if tool_call_id == "m_sub"
    ));
}
