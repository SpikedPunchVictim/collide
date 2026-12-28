//! `board.ecosystems` and `board.set_ecosystems` (ts-0623-ec): what a repo shows, the caches offered for it, and the
//! person's choice. A daemon runs in the test's own process over a fixture repository in a temp root, which is also the
//! home.

mod common;

use collide_core::owner::{
    BoardEcosystemsParams, BoardEcosystemsResult, BoardOpenParams, BoardOpenResult,
    BoardSetEcosystemsParams,
};
use collide_host::base_env::CaptureOptions;
use collide_host::daemon::{Daemon, DaemonOptions, DaemonPaths};
use collide_host::owner_client::OwnerClient;
use common::TempRoot;
use std::collections::BTreeMap;
use std::fs;
use std::process::Command;
use std::time::Duration;

#[test]
fn a_go_repo_is_offered_its_cache_and_the_choice_is_kept_for_the_board() {
    let root = TempRoot::new();
    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    fs::write(repo.join("go.mod"), "module x\n").unwrap();
    fs::write(repo.join("CMakeLists.txt"), "").unwrap();
    let status = Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(&repo)
        .env_clear()
        .env("PATH", common::SYSTEM_PATH)
        .env("HOME", root.path())
        .status()
        .expect("git runs");
    assert!(status.success());

    let shell = root
        .script("fake-shell", "#!/bin/sh\neval \"$4\"\n")
        .to_str()
        .unwrap()
        .to_string();
    let mut options = DaemonOptions::new(
        DaemonPaths::under(root.path()),
        shell,
        Box::new(std::io::sink()),
    );
    options.process_tree = common::test_process_tree();
    // No ccache on this PATH, whatever the machine has.
    options.capture = CaptureOptions {
        timeout: Duration::from_secs(10),
        cap_bytes: 1024 * 1024,
        fallback: BTreeMap::from([("PATH".to_string(), "/nowhere".to_string())]),
    };
    options.home = Some(root.path().to_str().unwrap().to_string());
    options.load_context = Some(common::config_fixture::plain_factory(root.path()));
    let daemon = Daemon::start(options).expect("the daemon starts");
    let mut client = OwnerClient::connect(daemon.paths(), "eco-test").expect("connects");
    let timeout = Some(Duration::from_secs(10));

    let opened: BoardOpenResult = client
        .call(
            "board.open",
            &BoardOpenParams {
                root: repo.to_str().unwrap().to_string(),
                init_git: false,
            },
            timeout,
        )
        .unwrap();
    let board = opened.board.expect("a board").id;
    let params = BoardEcosystemsParams {
        board: board.clone(),
    };

    let first: BoardEcosystemsResult = client.call("board.ecosystems", &params, timeout).unwrap();
    assert_eq!(first.ecosystems, ["Go", "C/C++"]);
    assert_eq!(first.enabled, None);
    assert_eq!(first.caches[0].id, "go");
    assert_eq!(first.caches[0].unavailable, None);
    assert_eq!(first.caches[1].id, "ccache");
    assert!(first.caches[1].unavailable.is_some());

    let set: BoardEcosystemsResult = client
        .call(
            "board.set_ecosystems",
            &BoardSetEcosystemsParams {
                board,
                enabled: vec!["go".to_string()],
            },
            timeout,
        )
        .unwrap();
    assert_eq!(set.enabled, Some(vec!["go".to_string()]));
    let again: BoardEcosystemsResult = client.call("board.ecosystems", &params, timeout).unwrap();
    assert_eq!(again, set);
}
