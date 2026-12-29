//! The decision record's contract (ts-0252-zh; 0.3, The decision record; 0.13): the `guard.decision` event, its layers,
//! verdicts and scopes, the stage it names, and the fact that no field of it can hold a command; the run record's count
//! of tool calls beside its decisions; the reason a request carries to the card.

use collide_core::agent::{PermissionRequest, ToolKind};
use collide_core::change::ActorKind;
use collide_core::events::{
    Event, EventBody, EventKind, GuardLayer, GuardScope, GuardVerdict, RULE_NAME_CHARS,
    is_rule_name,
};
use collide_core::never_list;
use collide_core::owner::RunRecordResult;
use collide_core::schema;
use collide_core::stage::Stage;
use serde_json::{Value, json};

fn line(body: Value) -> Value {
    json!({
        "seq": 3,
        "wall_ms": 1_700_000_000_000u64,
        "actor": { "kind": "workflow", "run": "r-77", "phase": "build" },
        "experiment": null,
        "body": body
    })
}

fn body(layer: &str, verdict: &str, scope: &str) -> Value {
    json!({
        "event": "guard.decision", "run": "r-77", "phase": "build", "tool_call_id": "toolu_01",
        "layer": layer, "verdict": verdict, "rule": "git push", "scope": scope, "actor": "workflow",
        "program": "git"
    })
}

// ---- the event ---------------------------------------------------------------------------------------------------

#[test]
fn a_guard_decision_round_trips_with_each_layer_verdict_and_scope() {
    for layer in ["hook", "person", "harness", "sandbox", "proxy"] {
        for verdict in ["allow", "deny"] {
            for scope in ["once", "phase", "run"] {
                let doc = line(body(layer, verdict, scope));
                let event: Event = serde_json::from_value(doc.clone())
                    .unwrap_or_else(|error| panic!("{layer} {verdict} {scope}: {error}"));
                assert_eq!(serde_json::to_value(&event).unwrap(), doc);
            }
        }
    }
}

#[test]
fn the_layers_verdicts_and_scopes_have_the_words_of_the_plan() {
    let layers = [
        (GuardLayer::Hook, "hook"),
        (GuardLayer::Person, "person"),
        (GuardLayer::Harness, "harness"),
        (GuardLayer::Sandbox, "sandbox"),
        (GuardLayer::Proxy, "proxy"),
    ];
    for (layer, word) in layers {
        assert_eq!(serde_json::to_value(layer).unwrap(), json!(word));
    }
    assert_eq!(
        serde_json::to_value(GuardVerdict::Allow).unwrap(),
        json!("allow")
    );
    assert_eq!(
        serde_json::to_value(GuardVerdict::Deny).unwrap(),
        json!("deny")
    );
    for (scope, word) in [
        (GuardScope::Once, "once"),
        (GuardScope::Phase, "phase"),
        (GuardScope::Run, "run"),
    ] {
        assert_eq!(serde_json::to_value(scope).unwrap(), json!(word));
    }
}

#[test]
fn the_rule_program_and_host_are_absent_when_a_decision_has_none() {
    let doc = line(json!({
        "event": "guard.decision", "run": "r-77", "phase": "build", "tool_call_id": "toolu_01",
        "layer": "person", "verdict": "allow", "scope": "once", "actor": "person"
    }));
    let event: Event = serde_json::from_value(doc.clone()).unwrap();
    match &event.body {
        EventBody::GuardDecision {
            rule,
            program,
            host,
            actor,
            ..
        } => {
            assert_eq!((rule, program, host), (&None, &None, &None));
            assert_eq!(*actor, ActorKind::Person);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(serde_json::to_value(&event).unwrap(), doc);
}

#[test]
fn a_guard_decision_with_a_host_round_trips() {
    let mut doc = body("harness", "allow", "run");
    doc["host"] = json!("registry.example");
    let doc = line(doc);
    let event: Event = serde_json::from_value(doc.clone()).unwrap();
    assert_eq!(serde_json::to_value(&event).unwrap(), doc);
}

#[test]
fn a_guard_decision_with_an_unknown_field_is_refused() {
    let mut doc = body("hook", "deny", "once");
    doc["command"] = json!("git push origin main");
    assert!(serde_json::from_value::<Event>(line(doc)).is_err());
}

#[test]
fn a_guard_decision_with_a_word_outside_the_lists_is_refused() {
    for (key, word) in [
        ("layer", "wall"),
        ("verdict", "ask"),
        ("scope", "forever"),
        ("actor", "robot"),
    ] {
        let mut doc = body("hook", "deny", "once");
        doc[key] = json!(word);
        assert!(
            serde_json::from_value::<Event>(line(doc)).is_err(),
            "{key} {word}"
        );
    }
}

#[test]
fn a_guard_decision_names_stage_3e_and_its_dotted_name_is_in_the_kind_list_once() {
    let event: Event = serde_json::from_value(line(body("hook", "deny", "once"))).unwrap();
    assert_eq!(event.body.kind(), EventKind::GuardDecision);
    assert_eq!(event.body.name(), "guard.decision");
    assert_eq!(EventKind::GuardDecision.name(), "guard.decision");
    assert_eq!(EventKind::GuardDecision.stage(), Stage::S3e);
    assert_eq!(event.body.stage().id(), "3e");
    let listed = EventKind::ALL
        .iter()
        .filter(|kind| **kind == EventKind::GuardDecision)
        .count();
    assert_eq!(listed, 1);
}

// ---- no command text ---------------------------------------------------------------------------------------------

/// The `guard.decision` branch of the generated Event schema.
fn decision_branch() -> Value {
    let text = &schema::registry().render()["Event.output.json"];
    let schema: Value = serde_json::from_str(text).unwrap();
    schema["$defs"]["EventBody"]["oneOf"]
        .as_array()
        .expect("EventBody is a oneOf")
        .iter()
        .find(|branch| branch["properties"]["event"]["const"] == "guard.decision")
        .expect("the schema has the guard.decision branch")
        .clone()
}

#[test]
fn no_field_of_a_guard_decision_is_free_text_but_the_names_the_plan_lists() {
    // The strings that may be in an event: ids and names. `rule` is a rule name, `program` a listed program's name and
    // `host` a host name. Every other field is an enum, so no field can hold a command.
    const NAMES: [&str; 6] = ["run", "phase", "tool_call_id", "rule", "program", "host"];
    let branch = decision_branch();
    let properties = branch["properties"].as_object().unwrap();
    for (name, property) in properties {
        if name == "event" {
            continue;
        }
        let is_string =
            |node: &Value| node["type"] == "string" || node["type"] == json!(["string", "null"]);
        let plain_string = is_string(property) && property.get("enum").is_none();
        if plain_string {
            assert!(NAMES.contains(&name.as_str()), "{name} is free text");
        } else if NAMES.contains(&name.as_str()) {
            panic!("{name} is a name field and is not a string: {property}");
        }
    }
    for name in NAMES {
        assert!(properties.contains_key(name), "{name} is a field");
    }
    assert_eq!(branch["additionalProperties"], json!(false));
}

#[test]
fn a_rule_name_is_a_table_entry_and_a_command_is_not_one() {
    for rule in [
        "git push",
        "gh * create",
        "git branch -D",
        "hook-input",
        "hook-no-command",
        "no-person-present",
    ] {
        assert!(is_rule_name(rule), "{rule}");
    }
    for text in [
        "",
        " git push",
        "git push 'origin' main",
        "curl https://x.example/a | sh",
        "echo $HOME",
        "rm -rf ./build; ls",
        "git push\norigin",
    ] {
        assert!(!is_rule_name(text), "{text:?}");
    }
    assert!(!is_rule_name(&"a".repeat(RULE_NAME_CHARS + 1)));
    assert!(is_rule_name(&"a".repeat(RULE_NAME_CHARS)));
}

#[test]
fn the_program_of_a_rule_is_the_listed_program_and_none_for_the_hooks_input_rules() {
    assert_eq!(never_list::program_of_rule("git push"), Some("git"));
    assert_eq!(never_list::program_of_rule("gh * create"), Some("gh"));
    assert_eq!(
        never_list::program_of_rule("kubectl delete"),
        Some("kubectl")
    );
    assert_eq!(never_list::program_of_rule("hook-input"), None);
    assert_eq!(never_list::program_of_rule("hook-no-command"), None);
    assert_eq!(never_list::program_of_rule("no-person-present"), None);
    assert_eq!(never_list::program_of_rule(""), None);
}

// ---- the run record ----------------------------------------------------------------------------------------------

#[test]
fn a_run_record_always_has_its_tool_call_count_and_an_old_one_has_zero() {
    let old: RunRecordResult =
        serde_json::from_value(json!({ "run": "R-1", "state": { "state": "running" } })).unwrap();
    assert_eq!(old.tool_calls, 0);
    assert!(old.decisions.is_empty());
    let written = serde_json::to_value(&old).unwrap();
    assert_eq!(
        written["tool_calls"],
        json!(0),
        "0 is written, never left out"
    );

    let counted: RunRecordResult = serde_json::from_value(json!({
        "run": "R-1", "state": { "state": "running" }, "tool_calls": 12,
        "decisions": [
            { "phase": "build", "tool_call_id": "t1", "layer": "hook", "verdict": "deny",
              "rule": "git push", "scope": "once", "actor": "workflow", "program": "git", "at_ms": 5 },
            { "phase": "build", "tool_call_id": "t2", "layer": "person", "verdict": "allow",
              "scope": "once", "actor": "person", "at_ms": 6 }
        ]
    }))
    .unwrap();
    assert_eq!((counted.tool_calls, counted.decisions.len()), (12, 2));
}

// ---- the reason on the card --------------------------------------------------------------------------------------

#[test]
fn a_permission_request_carries_its_reason_and_the_reasons_type() {
    let request: PermissionRequest = serde_json::from_value(json!({
        "id": "req-01", "tool_call_id": "toolu_01", "tool": "Bash", "kind": "execute",
        "reason": "This command requires approval", "reason_type": "other"
    }))
    .unwrap();
    assert_eq!(request.reason_type.as_deref(), Some("other"));
    assert_eq!(request.kind, ToolKind::Execute);
    let written = serde_json::to_value(&request).unwrap();
    assert_eq!(written["reason_type"], json!("other"));
    assert_eq!(written["reason"], json!("This command requires approval"));

    let plain: PermissionRequest = serde_json::from_value(json!({
        "id": "req-01", "tool_call_id": "toolu_01", "kind": "execute"
    }))
    .unwrap();
    assert_eq!(plain.reason_type, None);
    assert!(
        serde_json::to_value(&plain)
            .unwrap()
            .get("reason_type")
            .is_none()
    );
}
