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
fn save_template_refuses_forbidden_keys_nested_variants_and_strips_grants() {
    let fixture = Fixture::with_options(|options| {
        let home = std::path::PathBuf::from(options.home.as_ref().unwrap());
        let cfg = home.join(".config/collide");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(
            cfg.join("models.yaml"),
            "tools:\n  claude:\n    fast:\n      name: Fast\n      id: claude-sonnet-4\n",
        )
        .unwrap();
    });
    let mut client = fixture.client();

    // Forbidden limit-loosening key (case-variant and nested) refused.
    let mut bad_extra = BTreeMap::new();
    bad_extra.insert(
        "config".to_string(),
        serde_json::json!({ "guardMode": "open", "grants": ["push:github.com"] }),
    );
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
        grants: vec![],
        replace: false,
        scope: None,
        board: None,
    };
    let err: Result<WorkflowTemplateWire, _> =
        client.call("workflow.save_template", &bad, Some(ANSWER));
    assert!(
        err.is_err(),
        "expected nested guardMode/grants override to be refused"
    );

    // Unknown model alias refused (fail-closed against server models.yaml).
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
        grants: vec![],
        replace: false,
        scope: None,
        board: None,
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
        grants: vec!["push:github.com".into()],
        replace: false,
        scope: None,
        board: None,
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

    // The pack was written beside it, without grants, and reads as a pack.
    let pack = fixture
        .daemon
        .paths()
        .runs_dir
        .with_file_name("packs")
        .join("ship-feature");
    let text = std::fs::read_to_string(pack.join("pack.yaml")).unwrap();
    assert!(!text.contains("push:github.com"));
    let manifest: collide_core::pack::PackManifest =
        collide_core::yaml::load_yaml(text.as_bytes(), "pack.yaml").unwrap();
    assert_eq!(manifest.workflows["ship-feature"].params, vec!["feature"]);
    assert_eq!(manifest.prompts.len(), 1);

    // Saving the name again is refused until the person says to replace it.
    let again = client
        .call::<_, WorkflowTemplateWire>("workflow.save_template", &good, Some(ANSWER))
        .unwrap_err();
    assert!(format!("{again:?}").contains("replace"), "{again:?}");
    let mut renamed_step = good.clone();
    renamed_step.replace = true;
    renamed_step.steps[0].name = "Other".to_string();
    let _: WorkflowTemplateWire = client
        .call("workflow.save_template", &renamed_step, Some(ANSWER))
        .unwrap();
    let prompts: Vec<_> = std::fs::read_dir(pack.join("prompts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(prompts, ["other.md"]);

    // A pack no save wrote is never replaced.
    std::fs::write(pack.join("pack.yaml"), "name: ship-feature\n").unwrap();
    let hand = client
        .call::<_, WorkflowTemplateWire>("workflow.save_template", &renamed_step, Some(ANSWER))
        .unwrap_err();
    assert!(format!("{hand:?}").contains("no save wrote"), "{hand:?}");
    assert_eq!(
        std::fs::read_to_string(pack.join("pack.yaml")).unwrap(),
        "name: ship-feature\n"
    );
}

#[test]
fn a_repo_save_stays_inside_the_repository_whatever_the_pointer_says() {
    let fixture = Fixture::with_options(|options| {
        let home = std::path::PathBuf::from(options.home.as_ref().unwrap());
        let cfg = home.join(".config/collide");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(
            cfg.join("models.yaml"),
            "tools:\n  claude:\n    fast:\n      name: Fast\n      id: claude-sonnet-4\n",
        )
        .unwrap();
    });
    let board = fixture.board();
    let mut client = fixture.client();
    let work = fixture.repo.work().to_path_buf();
    let outside = work.parent().unwrap().join("outside");
    std::fs::create_dir_all(outside.join("sub")).unwrap();
    std::os::unix::fs::symlink(&outside, work.join("link")).unwrap();
    if work.join(".collide").is_dir() {
        std::fs::remove_dir_all(work.join(".collide")).unwrap();
    }

    let save = WorkflowSaveTemplateParams {
        name: "ship".into(),
        steps: vec![WorkflowStepWire {
            name: "build".into(),
            model_alias: "fast".into(),
            instruction: "do it".into(),
            extra: BTreeMap::new(),
        }],
        params: vec![],
        last_outcome: None,
        grants: vec![],
        replace: false,
        scope: Some("repo".into()),
        board: Some(board),
    };
    let absolute = outside.to_str().unwrap();
    for dir in [
        "../outside",
        absolute,
        "link/sub",
        "config//collide",
        "./config",
    ] {
        std::fs::write(work.join(".collide"), format!("dir: '{dir}'\n")).unwrap();
        client
            .call::<_, WorkflowTemplateWire>("workflow.save_template", &save, Some(ANSWER))
            .expect_err(dir);
        assert!(!outside.join("packs").exists(), "{dir}");
        assert!(!outside.join("sub/packs").exists(), "{dir}");
        assert!(!work.join("config").exists(), "{dir}");
    }

    std::fs::write(work.join(".collide"), "dir: config/collide\n").unwrap();
    let _: WorkflowTemplateWire = client
        .call("workflow.save_template", &save, Some(ANSWER))
        .unwrap();
    assert!(work.join("config/collide/packs/ship/pack.yaml").is_file());
}
