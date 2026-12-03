//! The wire of a host the run wants (ts-0253-et; 0.3, Allow for this run is per host; 0.11, the "network host"
//! row): the Queue item kind with its host, the two answers and the lack of a third, `run.revoke_host`, how a request
//! names its host, and which hosts serve git.

use collide_core::agent::{PermissionRequest, ToolKind};
use collide_core::owner::{
    AnswerKind, HostAsk, HostReply, Method, QueueAnswer, QueueAnswerParams, QueueItem, QueueKind,
    RunRevokeHostParams, RunRevokeHostResult,
};
use collide_core::run_hosts::{GIT_HOSTS, resolve_run_hosts, serves_git};
use serde_json::{Value, json};

fn request(tool: &str, input: Value) -> PermissionRequest {
    PermissionRequest {
        id: "req-01".into(),
        tool_call_id: "toolu_01".into(),
        tool: Some(tool.into()),
        kind: ToolKind::Other,
        input: Some(input),
        reason: None,
        reason_type: None,
        paths: Vec::new(),
        options: Vec::new(),
    }
}

fn host_request(input: Value) -> PermissionRequest {
    request("SandboxNetworkAccess", input)
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| name.to_string()).collect()
}

// ---- the request -------------------------------------------------------------------------------------------------

#[test]
fn a_sandbox_network_request_names_its_host() {
    let asked = host_request(json!({ "host": "registry.example.com" }));
    assert_eq!(
        asked.network_host().as_deref(),
        Some("registry.example.com")
    );
}

#[test]
fn a_host_is_read_in_lower_case() {
    let asked = host_request(json!({ "host": "Registry.Example.COM" }));
    assert_eq!(
        asked.network_host().as_deref(),
        Some("registry.example.com")
    );
}

#[test]
fn another_tool_has_no_network_host_even_with_a_host_in_its_input() {
    let asked = request("Bash", json!({ "host": "registry.example.com" }));
    assert_eq!(asked.network_host(), None);
}

#[test]
fn a_network_request_with_no_host_or_a_host_that_is_not_a_name_has_none() {
    for input in [
        json!({}),
        json!({ "host": 7 }),
        json!({ "host": "" }),
        json!({ "host": "example.com:443" }),
        json!({ "host": "*.example.com" }),
        json!({ "host": "example.com/path" }),
        json!({ "host": "https://example.com" }),
    ] {
        assert_eq!(host_request(input.clone()).network_host(), None, "{input}");
    }
}

// ---- the item and its answers ------------------------------------------------------------------------------------

fn item() -> Value {
    json!({
        "id": "run-1-task-perm-req-01",
        "kind": "network_host",
        "run": "run-1",
        "phase": "task",
        "since_ms": 1_700_000_003_000u64,
        "title": "The agent asks to reach registry.example.com",
        "permission": {
            "id": "req-01", "tool_call_id": "toolu_01", "tool": "SandboxNetworkAccess", "kind": "other",
            "input": { "host": "registry.example.com" }, "reason": "registry.example.com", "reason_type": "host",
            "options": []
        },
        "host": { "host": "registry.example.com", "role": "collide/builder", "git": false },
        "answers": ["host"]
    })
}

#[test]
fn a_network_host_item_round_trips_with_its_host_role_and_git_flag() {
    let parsed: QueueItem = serde_json::from_value(item()).expect("the item reads");
    assert_eq!(parsed.kind, QueueKind::NetworkHost);
    assert_eq!(parsed.answers, [AnswerKind::Host]);
    assert_eq!(
        parsed.host,
        Some(HostAsk {
            host: "registry.example.com".into(),
            role: "collide/builder".into(),
            git: false,
        })
    );
    assert_eq!(serde_json::to_value(&parsed).unwrap(), {
        let mut wire = item();
        wire["untrusted_input"] = json!(false);
        wire["show"] = json!([]);
        wire
    });
}

#[test]
fn an_item_of_another_kind_writes_no_host() {
    let mut wire = item();
    wire["kind"] = json!("permission");
    wire.as_object_mut().unwrap().remove("host");
    let parsed: QueueItem = serde_json::from_value(wire).unwrap();
    assert_eq!(parsed.host, None);
    assert!(serde_json::to_value(&parsed).unwrap().get("host").is_none());
}

#[test]
fn the_host_answers_round_trip() {
    for (reply, wire) in [
        (HostReply::AllowRun {}, json!({ "type": "allow_run" })),
        (HostReply::AllowPhase {}, json!({ "type": "allow_phase" })),
        (HostReply::Deny { message: None }, json!({ "type": "deny" })),
        (
            HostReply::Deny {
                message: Some("Not that one.".into()),
            },
            json!({ "type": "deny", "message": "Not that one." }),
        ),
    ] {
        let answer = QueueAnswer::Host { reply };
        let params = QueueAnswerParams {
            item: "q-1".into(),
            answer,
        };
        let doc = json!({ "item": "q-1", "answer": { "type": "host", "reply": wire } });
        assert_eq!(serde_json::to_value(&params).unwrap(), doc);
        assert_eq!(
            serde_json::from_value::<QueueAnswerParams>(doc).unwrap(),
            params
        );
    }
}

#[test]
fn a_host_has_no_allow_once_and_no_always() {
    for word in [
        "allow",
        "allow_once",
        "allow_always",
        "always",
        "once",
        "allow_session",
    ] {
        let doc = json!({ "item": "q-1", "answer": { "type": "host", "reply": { "type": word } } });
        assert!(
            serde_json::from_value::<QueueAnswerParams>(doc).is_err(),
            "`{word}` is a host answer"
        );
    }
}

#[test]
fn a_host_answer_carries_nothing_for_claude_to_keep() {
    let doc = json!({ "item": "q-1", "answer": { "type": "host", "reply": {
        "type": "allow_run", "updatedPermissions": [{ "type": "addRules" }] } } });
    assert!(serde_json::from_value::<QueueAnswerParams>(doc).is_err());
}

// ---- Revoke ------------------------------------------------------------------------------------------------------

#[test]
fn revoke_is_a_method_of_the_run_family_that_names_a_run_and_a_host() {
    let method = Method::from_name("run.revoke_host").expect("the method exists");
    assert_eq!(method, Method::RunRevokeHost);
    assert_eq!(method.family().name(), "run");
    let params: RunRevokeHostParams =
        serde_json::from_value(json!({ "run": "run-1", "host": "registry.example.com" })).unwrap();
    assert_eq!(params.run, "run-1");
    assert!(
        serde_json::from_value::<RunRevokeHostParams>(
            json!({ "run": "run-1", "host": "registry.example.com", "role": "x" })
        )
        .is_err()
    );
}

#[test]
fn revoke_answers_revoked_or_refused_with_a_message() {
    let ok: RunRevokeHostResult = serde_json::from_value(json!({ "outcome": "revoked" })).unwrap();
    assert_eq!(ok, RunRevokeHostResult::Revoked {});
    let refused: RunRevokeHostResult =
        serde_json::from_value(json!({ "outcome": "refused", "message": "The run has ended." }))
            .unwrap();
    assert_eq!(
        refused,
        RunRevokeHostResult::Refused {
            message: "The run has ended.".into()
        }
    );
}

// ---- which hosts serve git ---------------------------------------------------------------------------------------

#[test]
fn the_git_hosts_of_a_run_are_the_fixed_ones_and_the_callers_and_each_is_in_the_result() {
    let resolved = resolve_run_hosts(&[], &[], &names(&["Git.Example.com"]));
    assert_eq!(
        resolved.git_hosts,
        ["git.example.com", "github.com", "gitlab.com"]
    );
    assert_eq!(GIT_HOSTS, ["github.com", "gitlab.com"]);
}

#[test]
fn a_name_under_a_git_host_serves_git_and_a_look_alike_does_not() {
    let git = names(&["github.com", "git.example.com"]);
    for host in [
        "github.com",
        "gist.github.com",
        "a.b.git.example.com",
        "GitHub.com",
    ] {
        assert!(serves_git(host, &git), "{host}");
    }
    for host in [
        "notgithub.com",
        "github.com.evil.example",
        "example.com",
        "registry.npmjs.org",
    ] {
        assert!(!serves_git(host, &git), "{host}");
    }
}
