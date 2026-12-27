//! Integration tests for `workflow.save_template` and `workflow.list_templates` (ts-0499-dk, ts-0505-rw).

mod common;

use collide_core::owner::{
    WorkflowListTemplatesParams, WorkflowListTemplatesResult, WorkflowSaveTemplateParams,
    WorkflowStepWire, WorkflowTemplateWire,
};
use common::config_fixture::Fixture;
use std::collections::BTreeMap;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

#[test]
fn save_template_refuses_forbidden_keys_unknown_aliases_and_strips_grants() {
    let fixture = Fixture::new();
    let mut client = fixture.client();

    // Forbidden limit-loosening key refused.
    let mut bad_extra = BTreeMap::new();
    bad_extra.insert("sandbox".to_string(), serde_json::json!("off"));
    let bad = WorkflowSaveTemplateParams {
        name: "bad-wf".into(),
        steps: vec![WorkflowStepWire {
            name: "build".into(),
            model_alias: "fast".into(),
            instruction: "do it".into(),
            extra: bad_extra,
        }],
        params: vec![],
        last_outcome: None,
        known_aliases: vec!["fast".into()],
        grants: vec![],
    };
    let err: Result<WorkflowTemplateWire, _> =
        client.call("workflow.save_template", &bad, Some(ANSWER));
    assert!(err.is_err(), "expected sandbox override to be refused");

    // Unknown model alias refused.
    let bad_alias = WorkflowSaveTemplateParams {
        name: "bad-alias".into(),
        steps: vec![WorkflowStepWire {
            name: "build".into(),
            model_alias: "mystery".into(),
            instruction: "do it".into(),
            extra: BTreeMap::new(),
        }],
        params: vec![],
        last_outcome: None,
        known_aliases: vec!["fast".into()],
        grants: vec![],
    };
    let err2: Result<WorkflowTemplateWire, _> =
        client.call("workflow.save_template", &bad_alias, Some(ANSWER));
    assert!(err2.is_err(), "expected unknown alias to be refused");

    // Valid save persists and strips ephemeral grants.
    let good = WorkflowSaveTemplateParams {
        name: "ship-feature".into(),
        steps: vec![WorkflowStepWire {
            name: "build".into(),
            model_alias: "fast".into(),
            instruction: "Ship {{feature}}".into(),
            extra: BTreeMap::new(),
        }],
        params: vec!["feature".into()],
        last_outcome: Some("ended done ($0.40)".into()),
        known_aliases: vec!["fast".into()],
        grants: vec!["push:github.com".into()],
    };
    let saved: WorkflowTemplateWire = client
        .call("workflow.save_template", &good, Some(ANSWER))
        .unwrap();
    assert_eq!(saved.name, "ship-feature");
    assert_eq!(saved.params, vec!["feature"]);
    assert_eq!(saved.last_outcome.as_deref(), Some("ended done ($0.40)"));

    let listed: WorkflowListTemplatesResult = client
        .call(
            "workflow.list_templates",
            &WorkflowListTemplatesParams {},
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(listed.templates, vec![saved]);

    // Verify grants are not present in the persisted JSON file on disk.
    let raw = std::fs::read_to_string(
        fixture
            .daemon
            .paths()
            .runs_dir
            .with_file_name("workflow_templates.json"),
    )
    .unwrap();
    assert!(!raw.contains("push:github.com"));
}
