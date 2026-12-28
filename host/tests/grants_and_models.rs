//! Integration tests for phase model preferences (ts-0563-sp). Launch grants are tested in `adapters/claude`.

mod common;

use collide_core::owner::{PhaseModelGetParams, PhaseModelPrefsResult, PhaseModelSetParams};
use common::config_fixture::Fixture;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

#[test]
fn phase_model_preferences_persist_and_reject_unmapped_aliases() {
    let fixture = Fixture::with_options(|options| {
        let home = std::path::PathBuf::from(options.home.as_ref().unwrap());
        let cfg = home.join(".config/collide");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(
            cfg.join("models.yaml"),
            "tools:\n  claude:\n    model-fast:\n      name: Fast\n      id: claude-sonnet-4\n",
        )
        .unwrap();
    });
    let mut client = fixture.client();

    let bad: Result<PhaseModelPrefsResult, _> = client.call(
        "workflow.set_phase_model",
        &PhaseModelSetParams {
            phase: "Build".into(),
            model: "raw-unmapped-model-id".into(),
        },
        Some(ANSWER),
    );
    assert!(bad.is_err(), "unmapped alias must be refused");

    let updated: PhaseModelPrefsResult = client
        .call(
            "workflow.set_phase_model",
            &PhaseModelSetParams {
                phase: "Build".into(),
                model: "model-fast".into(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        updated.models.get("build").map(String::as_str),
        Some("model-fast")
    );

    let fetched: PhaseModelPrefsResult = client
        .call(
            "workflow.get_phase_models",
            &PhaseModelGetParams {},
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(
        fetched.models.get("build").map(String::as_str),
        Some("model-fast")
    );
}
