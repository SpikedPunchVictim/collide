//! The ask's permission rule (ts-0208-dx): `read` and `search` are allowed when every path the agent reports, after
//! `realpath`, is inside a readable folder, also after `realpath`; everything else is refused; and a request that may
//! be allowed but offers no `allow_once` is answered `Cancel`. The cases over the fake ACP child play a recording that
//! a test writes for the case (the request is the only thing that differs), in a folder the test made: `read/` is the
//! readable folder, `outside/` is beside it, and `read/link` is a symlink to `outside/`.

use super::common::TempRoot;
use super::fake::play_with;
use collide_core::adapter::{AgentSession, Step};
use collide_core::agent::{AgentEvent, PermissionReply, PermissionRequest, ToolKind};
use collide_core::journal::{Direction, read_journal};
use collide_host::adapters::acp::ask::AskPermissions;
use collide_host::adapters::acp::options::AcpOptions;
use collide_host::os::fs::symlink;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

const STANDARD: [(&str, &str); 3] = [
    ("once", "allow_once"),
    ("always", "allow_always"),
    ("reject", "reject_once"),
];

/// The folders a case runs in: the readable one, a file in it, a link out of it, and the outside folder.
fn make_folders(root: &Path) {
    fs::create_dir_all(root.join("read/sub")).unwrap();
    fs::create_dir_all(root.join("outside")).unwrap();
    fs::create_dir_all(root.join("read-other")).unwrap();
    fs::write(root.join("read/notes.txt"), "notes").unwrap();
    fs::write(root.join("read/sub/deep.txt"), "deep").unwrap();
    fs::write(root.join("outside/secret.txt"), "secret").unwrap();
    fs::write(root.join("read-other/other.txt"), "other").unwrap();
    symlink(root.join("outside"), root.join("read/link")).unwrap();
}

fn read_call(paths: &[&str]) -> Value {
    call("read", paths)
}

fn call(kind: &str, paths: &[&str]) -> Value {
    json!({
        "toolCallId": "call-stand-in-2", "title": kind, "kind": kind, "rawInput": {},
        "locations": paths.iter().map(|path| json!({ "path": { "$cwd": path } })).collect::<Vec<_>>()
    })
}

fn no_locations(kind: &str) -> Value {
    json!({ "toolCallId": "call-stand-in-2", "title": kind, "kind": kind, "rawInput": {} })
}

fn offered(options: &[(&str, &str)]) -> Value {
    options
        .iter()
        .map(|(id, kind)| json!({ "optionId": id, "name": format!("name of {id}"), "kind": kind }))
        .collect()
}

/// What a case left: the reply the child was sent for its request (id 7), and the events the session made.
struct Case {
    reply: Value,
    events: Vec<AgentEvent>,
}

/// A recording of the handshake, the one request with this tool call and these options, and the end of the turn.
fn write_recording(path: &Path, tool_call: Value, options: &[(&str, &str)]) {
    let lines = [
        json!({ "expect": { "method": "initialize" }, "as": "init" }),
        json!({ "say": { "jsonrpc": "2.0", "id": { "$id": "init" }, "result": {
            "protocolVersion": 1,
            "agentCapabilities": { "mcpCapabilities": { "http": true, "sse": false } } } } }),
        json!({ "expect": { "method": "session/new" }, "as": "new" }),
        json!({ "say": { "jsonrpc": "2.0", "id": { "$id": "new" }, "result": { "sessionId": "ses-stand-in-1" } } }),
        json!({ "expect": { "method": "session/prompt" }, "as": "prompt" }),
        json!({ "say": { "jsonrpc": "2.0", "id": 7, "method": "session/request_permission", "params": {
            "sessionId": "ses-stand-in-1", "toolCall": tool_call, "options": offered(options) } } }),
        json!({ "expect": { "jsonrpc": "2.0", "id": 7 } }),
        json!({ "say": { "jsonrpc": "2.0", "id": { "$id": "prompt" }, "result": { "stopReason": "end_turn",
            "usage": { "totalTokens": 3, "inputTokens": 2, "outputTokens": 1 } } } }),
    ];
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    fs::write(path, text).unwrap();
}

/// Plays the case: the session's requests are answered by the ask's rule over `read/`.
fn over_the_child(tool_call: Value, options: &[(&str, &str)]) -> Case {
    let scratch = TempRoot::new();
    let path = scratch.join("case.jsonl");
    write_recording(&path, tool_call, options);
    let readable: RefCell<Option<PathBuf>> = RefCell::new(None);
    let played = play_with(
        &path,
        AcpOptions::new("/work/repo", "read the notes"),
        &[],
        |root| {
            make_folders(root);
            *readable.borrow_mut() = Some(root.join("read"));
        },
        |session, event| match event {
            AgentEvent::PermissionRequest { request } => {
                let rule = AskPermissions::new(vec![readable.borrow().clone().unwrap()]);
                session.answer(&request.id, rule.decide(request).reply)
            }
            _ => Step::default(),
        },
    );
    let reply = read_journal(&played.journal)
        .records
        .iter()
        .filter(|record| record.direction == Direction::In)
        .map(|record| serde_json::from_slice::<Value>(&record.bytes).unwrap())
        .find(|message| message["id"] == json!(7) && message.get("method").is_none())
        .expect("the child was sent a reply to its request");
    Case {
        reply,
        events: played.agent_events(),
    }
}

fn selected(option: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": 7, "result": { "outcome": { "outcome": "selected", "optionId": option } } })
}

fn cancelled() -> Value {
    json!({ "jsonrpc": "2.0", "id": 7, "result": { "outcome": { "outcome": "cancelled" } } })
}

// ---- over the fake ACP child -------------------------------------------------------------------------------------

#[test]
fn a_read_inside_the_readable_folder_is_allowed_once() {
    let case = over_the_child(read_call(&["read/notes.txt"]), &STANDARD);
    assert_eq!(case.reply, selected("once"));
}

#[test]
fn a_search_inside_the_readable_folder_is_allowed_once() {
    let case = over_the_child(call("search", &["read/sub"]), &STANDARD);
    assert_eq!(case.reply, selected("once"));
}

#[test]
fn a_read_outside_the_readable_folders_is_refused() {
    let case = over_the_child(read_call(&["outside/secret.txt"]), &STANDARD);
    assert_eq!(case.reply, selected("reject"));
}

#[test]
fn a_read_with_no_path_is_refused() {
    let case = over_the_child(no_locations("read"), &STANDARD);
    assert_eq!(case.reply, selected("reject"));
}

#[test]
fn an_edit_is_refused_even_inside_the_readable_folder() {
    let case = over_the_child(call("edit", &["read/notes.txt"]), &STANDARD);
    assert_eq!(case.reply, selected("reject"));
}

#[test]
fn a_command_is_refused() {
    let case = over_the_child(no_locations("execute"), &STANDARD);
    assert_eq!(case.reply, selected("reject"));
}

#[test]
fn a_symlink_inside_the_readable_folder_that_points_out_of_it_is_refused_after_realpath() {
    let case = over_the_child(read_call(&["read/link/secret.txt"]), &STANDARD);
    assert_eq!(case.reply, selected("reject"));
}

#[test]
fn a_request_that_may_be_allowed_but_offers_no_allow_once_is_cancelled_and_not_reported_unanswerable()
 {
    for options in [
        &[("always", "allow_always"), ("reject", "reject_once")][..],
        &[("reject", "reject_once")][..],
        &[][..],
    ] {
        let case = over_the_child(read_call(&["read/notes.txt"]), options);
        assert_eq!(case.reply, cancelled(), "{options:?}");
        assert!(
            !case
                .events
                .iter()
                .any(|event| matches!(event, AgentEvent::PermissionUnanswerable { .. })),
            "{options:?}: {:?}",
            case.events
        );
    }
}

#[test]
fn a_refused_request_with_no_reject_option_is_cancelled() {
    let case = over_the_child(
        read_call(&["outside/secret.txt"]),
        &[("once", "allow_once"), ("always", "allow_always")],
    );
    assert_eq!(case.reply, cancelled());
}

#[test]
fn the_always_option_is_never_the_one_chosen() {
    let case = over_the_child(
        read_call(&["read/notes.txt"]),
        &[("always", "allow_always"), ("once", "allow_once")],
    );
    assert_eq!(case.reply, selected("once"));
}

// ---- the rule on its own: the cases that need no child ------------------------------------------------------------

/// The folders of [`make_folders`] in a root of their own, and the rule over `read/`.
fn rule_in(root: &TempRoot) -> AskPermissions {
    make_folders(root.path());
    AskPermissions::new(vec![root.join("read")])
}

fn request(kind: ToolKind, paths: Vec<String>) -> PermissionRequest {
    serde_json::from_value(json!({
        "id": "7", "tool_call_id": "call-1", "kind": kind, "paths": paths,
        "options": [{ "id": "once", "name": "Allow once", "kind": "allow_once" }]
    }))
    .unwrap()
}

fn allowed(rule: &AskPermissions, kind: ToolKind, paths: &[&Path]) -> bool {
    let paths = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    let decision = rule.decide(&request(kind, paths));
    match (&decision.reply, &decision.refused) {
        (PermissionReply::Allow {}, None) => true,
        (PermissionReply::Deny { .. }, Some(_)) => false,
        other => panic!("a decision is an allow or a refusal with its reason: {other:?}"),
    }
}

#[test]
fn every_path_must_be_inside_not_only_the_first() {
    let root = TempRoot::new();
    let rule = rule_in(&root);
    let inside = root.join("read/notes.txt");
    let outside = root.join("outside/secret.txt");
    assert!(allowed(
        &rule,
        ToolKind::Read,
        &[&inside, &root.join("read/sub/deep.txt")]
    ));
    assert!(!allowed(&rule, ToolKind::Read, &[&inside, &outside]));
    assert!(!allowed(&rule, ToolKind::Read, &[&outside, &inside]));
}

#[test]
fn a_dot_dot_that_leaves_the_folder_is_refused_after_realpath() {
    let root = TempRoot::new();
    let rule = rule_in(&root);
    assert!(!allowed(
        &rule,
        ToolKind::Read,
        &[&root.join("read/sub/../../outside/secret.txt")]
    ));
    assert!(allowed(
        &rule,
        ToolKind::Read,
        &[&root.join("read/sub/../notes.txt")]
    ));
}

#[test]
fn a_folder_that_only_shares_the_readable_folders_name_is_outside() {
    let root = TempRoot::new();
    let rule = rule_in(&root);
    assert!(!allowed(
        &rule,
        ToolKind::Read,
        &[&root.join("read-other/other.txt")]
    ));
}

#[test]
fn a_path_that_cannot_be_resolved_is_refused_a_missing_file_and_a_relative_path() {
    let root = TempRoot::new();
    let rule = rule_in(&root);
    assert!(!allowed(
        &rule,
        ToolKind::Read,
        &[&root.join("read/missing.txt")]
    ));
    assert!(!allowed(&rule, ToolKind::Read, &[Path::new("notes.txt")]));
    assert!(!allowed(&rule, ToolKind::Read, &[Path::new("")]));
}

#[test]
fn the_readable_folder_itself_is_inside() {
    let root = TempRoot::new();
    let rule = rule_in(&root);
    assert!(allowed(&rule, ToolKind::Search, &[&root.join("read")]));
}

#[test]
fn the_readable_folder_is_taken_after_realpath_too_so_a_link_to_it_works_and_the_link_target_is_not_widened()
 {
    let root = TempRoot::new();
    make_folders(root.path());
    symlink(root.join("read"), root.join("front")).unwrap();
    let rule = AskPermissions::new(vec![root.join("front")]);
    assert!(allowed(
        &rule,
        ToolKind::Read,
        &[&root.join("read/notes.txt")]
    ));
    assert!(allowed(
        &rule,
        ToolKind::Read,
        &[&root.join("front/notes.txt")]
    ));
    assert!(!allowed(
        &rule,
        ToolKind::Read,
        &[&root.join("outside/secret.txt")]
    ));
}

#[test]
fn a_readable_folder_that_does_not_exist_allows_nothing() {
    let root = TempRoot::new();
    make_folders(root.path());
    let rule = AskPermissions::new(vec![root.join("gone")]);
    assert!(!allowed(
        &rule,
        ToolKind::Read,
        &[&root.join("read/notes.txt")]
    ));
}

#[test]
fn a_link_made_after_the_rule_was_built_is_judged_by_where_it_points_when_asked() {
    let root = TempRoot::new();
    let rule = rule_in(&root);
    let swapped = root.join("read/swapped.txt");
    fs::write(&swapped, "inside").unwrap();
    assert!(allowed(&rule, ToolKind::Read, &[&swapped]));
    fs::remove_file(&swapped).unwrap();
    symlink(root.join("outside/secret.txt"), &swapped).unwrap();
    assert!(!allowed(&rule, ToolKind::Read, &[&swapped]));
}

#[test]
fn only_read_and_search_are_ever_allowed() {
    let root = TempRoot::new();
    let rule = rule_in(&root);
    let inside = root.join("read/notes.txt");
    for kind in [
        ToolKind::Edit,
        ToolKind::Delete,
        ToolKind::Move,
        ToolKind::Execute,
        ToolKind::Think,
        ToolKind::Fetch,
        ToolKind::Other,
    ] {
        assert!(!allowed(&rule, kind, &[&inside]), "{kind:?}");
    }
    assert!(allowed(&rule, ToolKind::Read, &[&inside]));
    assert!(allowed(&rule, ToolKind::Search, &[&inside]));
}

#[test]
fn a_request_with_no_paths_is_refused_whatever_its_kind() {
    let root = TempRoot::new();
    let rule = rule_in(&root);
    for kind in [ToolKind::Read, ToolKind::Search, ToolKind::Execute] {
        assert!(!allowed(&rule, kind, &[]), "{kind:?}");
    }
}

#[test]
fn a_refusal_says_why_and_never_carries_the_agents_input() {
    let root = TempRoot::new();
    let rule = rule_in(&root);
    let mut asked = request(
        ToolKind::Read,
        vec![root.join("outside/secret.txt").display().to_string()],
    );
    asked.input = Some(json!({ "command": "SECRET-STAND-IN" }));
    let decision = rule.decide(&asked);
    let why = decision.refused.expect("a refusal has a reason");
    assert!(why.contains("outside"), "{why}");
    assert!(!why.contains("SECRET-STAND-IN"), "{why}");
}
