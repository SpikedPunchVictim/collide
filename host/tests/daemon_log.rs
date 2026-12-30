//! Integration test for `daemon.log` (ts-0431-nc): tails lines, follows appends, and redacts secret-shaped values.

mod common;

use collide_core::owner::{DaemonLogParams, DaemonLogResult};
use common::config_fixture::Fixture;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

#[test]
fn daemon_log_tails_follows_and_redacts_secrets() {
    let fixture = Fixture::new();
    let log_path = fixture.log_file().to_path_buf();
    fs::create_dir_all(log_path.parent().unwrap()).unwrap();
    let secret = "ghp_superSecretTokenValue1234567890";
    fs::write(
        &log_path,
        format!("10 first line\n11 GITHUB_TOKEN={secret}\n12 third line\n"),
    )
    .unwrap();

    let mut client = fixture.client();
    let tail: DaemonLogResult = client
        .call(
            "daemon.log",
            &DaemonLogParams {
                max_lines: Some(2),
                after: None,
                generation: None,
            },
            Some(ANSWER),
        )
        .unwrap();

    assert_eq!(tail.lines.len(), 2);
    assert_eq!(tail.lines[0], "11 GITHUB_TOKEN=[redacted]");
    assert_eq!(tail.lines[1], "12 third line");
    assert!(!tail.lines.join("\n").contains(secret));
    assert!(tail.generation <= (1u64 << 53) - 1);
    assert!(tail.truncated);
    assert_eq!(tail.omitted_lines, 1);
    assert_eq!(tail.redacted, 1);

    let mut f = OpenOptions::new().append(true).open(&log_path).unwrap();
    writeln!(f, "13 appended line").unwrap();
    f.flush().unwrap();

    let followed: DaemonLogResult = client
        .call(
            "daemon.log",
            &DaemonLogParams {
                max_lines: Some(50),
                after: Some(tail.cursor),
                generation: Some(tail.generation),
            },
            Some(ANSWER),
        )
        .unwrap();
    assert_eq!(followed.lines, vec!["13 appended line"]);
    assert!(!followed.reset);
}
