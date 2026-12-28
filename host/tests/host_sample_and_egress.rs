//! Integration tests for `daemon.host_sample` (ts-0564-sb) and `collide guide plan` (ts-0434-fh).

mod common;

use collide_core::owner::{DaemonHostSampleParams, DaemonHostSampleResult};
use common::config_fixture::Fixture;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

#[test]
fn daemon_host_sample_returns_real_memory_on_macos_or_linux() {
    let fixture = Fixture::new();
    let mut client = fixture.client();
    let sample: DaemonHostSampleResult = client
        .call(
            "daemon.host_sample",
            &DaemonHostSampleParams { slow: true },
            Some(ANSWER),
        )
        .unwrap();
    if cfg!(any(target_os = "macos", target_os = "linux")) {
        assert!(sample.ram_total_bytes.unwrap_or(0) > 0);
        assert!(sample.ram_used_bytes.unwrap_or(0) > 0);
    }
}

#[test]
fn guide_plan_prints_every_planning_command() {
    let guide = collide_host::plan_session::guide_plan_text();
    for (cmd, _) in collide_host::plan_session::PLAN_CLI_COMMANDS {
        assert!(guide.contains(cmd), "missing {cmd}");
    }
}
