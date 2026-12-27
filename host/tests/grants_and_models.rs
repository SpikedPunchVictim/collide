//! Integration tests for launch grants (ts-0504-sg) and phase model preferences (ts-0563-sp).

mod common;

use collide_core::owner::{
    Ack, ExternalEffectWire, ExternalGrantWire, GrantAuthorizeParams, GrantAuthorizeResult,
    GrantLaunchParams, GrantRecordsResult, GrantRegisterParams, PhaseModelGetParams,
    PhaseModelPrefsResult, PhaseModelSetParams,
};
use common::config_fixture::Fixture;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

#[test]
fn grants_are_immutable_scoped_refuse_force_and_expire_on_close() {
    let fixture = Fixture::new();
    let mut client = fixture.client();

    let reg = GrantRegisterParams {
        launch_id: "launch-42".into(),
        grants: vec![ExternalGrantWire {
            host: "github.com".into(),
            target: "owner/repo".into(),
            effect: ExternalEffectWire::Push,
            sign_in: "gh-default".into(),
            branches: vec!["feat/a".into()],
        }],
    };
    let _ack: Ack = client.call("grant.register", &reg, Some(ANSWER)).unwrap();

    // Re-registering to widen grants is refused.
    let widen: Result<Ack, _> = client.call("grant.register", &reg, Some(ANSWER));
    assert!(widen.is_err());

    // Allowed branch succeeds.
    let ok: GrantAuthorizeResult = client
        .call(
            "grant.authorize",
            &GrantAuthorizeParams {
                launch_id: "launch-42".into(),
                host: "github.com".into(),
                target: "owner/repo".into(),
                effect: ExternalEffectWire::Push,
                branch: Some("feat/a".into()),
                force: false,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(ok.permitted);
    assert_eq!(ok.sign_in.as_deref(), Some("gh-default"));

    // Force push is refused.
    let force: GrantAuthorizeResult = client
        .call(
            "grant.authorize",
            &GrantAuthorizeParams {
                launch_id: "launch-42".into(),
                host: "github.com".into(),
                target: "owner/repo".into(),
                effect: ExternalEffectWire::Push,
                branch: Some("feat/a".into()),
                force: true,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(!force.permitted);

    // Closing expires grants.
    let _: Ack = client
        .call(
            "grant.close",
            &GrantLaunchParams {
                launch_id: "launch-42".into(),
            },
            Some(ANSWER),
        )
        .unwrap();
    let expired: GrantAuthorizeResult = client
        .call(
            "grant.authorize",
            &GrantAuthorizeParams {
                launch_id: "launch-42".into(),
                host: "github.com".into(),
                target: "owner/repo".into(),
                effect: ExternalEffectWire::Push,
                branch: Some("feat/a".into()),
                force: false,
            },
            Some(ANSWER),
        )
        .unwrap();
    assert!(!expired.permitted);

    let rec: GrantRecordsResult = client
        .call(
            "grant.records",
            &GrantLaunchParams {
                launch_id: "launch-42".into(),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(rec.records.len(), 3);
}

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
    assert_eq!(updated.models.get("build").map(String::as_str), Some("model-fast"));

    let fetched: PhaseModelPrefsResult = client
        .call(
            "workflow.get_phase_models",
            &PhaseModelGetParams {},
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(fetched.models.get("build").map(String::as_str), Some("model-fast"));
}
