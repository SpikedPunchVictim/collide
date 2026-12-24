//! The order of a hook's and a phase's environment (ts-0356-kf, 0.5 Env): the adapter's variables are stripped from
//! the base first, then `COLLIDE_*`, the role's templates and the phase's are added.

use collide_core::adapter::EnvStrip;
use collide_core::env_template::{TemplateValues, layered_env};
use collide_host::base_env::{BaseEnvironment, EnvSource};
use collide_host::clock::{Clock, Reading};
use std::collections::BTreeMap;

fn map(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn stripped_first_then_collide_then_the_role_then_the_phase() {
    let base = BaseEnvironment {
        vars: map(&[
            ("AGENT_MARK", "base"),
            ("AGENT_ID", "base"),
            ("KEPT", "base"),
        ]),
        source: EnvSource::LoginShell {
            shell: "/bin/zsh".into(),
        },
        captured_at: Reading {
            clock: Clock::Wall,
            nanos: 0,
        },
    };
    let strip = EnvStrip {
        names: vec!["AGENT_MARK".into(), "AGENT_ID".into()],
        ..Default::default()
    };
    let extra = layered_env(
        &map(&[("COLLIDE_A", "collide"), ("COLLIDE_B", "collide")]),
        &map(&[("AGENT_MARK", "role"), ("COLLIDE_B", "role"), ("C", "role")]),
        &map(&[("C", "phase")]),
        &TemplateValues::default(),
    )
    .unwrap();
    assert_eq!(
        base.for_child(&strip, &extra),
        map(&[
            ("KEPT", "base"),
            // A template's value arrives, because the strip came before it.
            ("AGENT_MARK", "role"),
            ("COLLIDE_A", "collide"),
            ("COLLIDE_B", "role"),
            ("C", "phase"),
        ])
    );
}
