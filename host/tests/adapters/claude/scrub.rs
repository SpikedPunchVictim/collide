//! The scrub of a run's agent child through the daemon (ts-0247-vb; 0.2, The base environment): secret-shaped names
//! out, git's own sign-in off, `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB` on, the names in the run's record, the keep lists,
//! and the run's token file. Fake Claude writes what its environment is. Every daemon here has a login shell of
//! `env -i`, so the capture holds [`SEEDS`] and nothing of the test process's environment, and a temp home.

use super::common::{TempRoot, wait_until};
use super::file_run::{Fixture, Setup, recording_with};
use super::quick_run::{quick_in, record_of, report_with, started, wait_item};
use collide_core::owner::{QueueKind, RunStartResult, RunStopParams, RunStopResult, code};
use collide_core::state::PhaseState;
use collide_host::owner_client::{ClientError, OwnerClient};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The names the scrub's criterion matches, each with a value that names its variable, and one plain name, and
/// `ANTHROPIC_API_KEY`, which the Claude adapter keeps although its name is secret-shaped.
pub(super) const SEEDS: [(&str, &str); 12] = [
    ("GITHUB_TOKEN", "value-of-github-token"),
    ("GH_TOKEN", "value-of-gh-token"),
    ("AWS_PROFILE", "value-of-aws-profile"),
    ("MY_API_KEY", "value-of-my-api-key"),
    ("my_service_token", "value-of-my-service-token"),
    ("PGPASSWORD", "value-of-pgpassword"),
    ("DATABASE_URL", "value-of-database-url"),
    ("DEPLOY_PAT", "value-of-deploy-pat"),
    ("npm_config__auth", "value-of-npm-config-auth"),
    ("SSH_AUTH_SOCK", "value-of-ssh-auth-sock"),
    ("ANTHROPIC_API_KEY", "value-of-anthropic-api-key"),
    ("KEEP_ME", "kept"),
];

/// The ten of [`SEEDS`] the scrub removes, sorted as the record lists them (byte order: a lower-case name is last).
pub(super) const REMOVED: [&str; 10] = [
    "AWS_PROFILE",
    "DATABASE_URL",
    "DEPLOY_PAT",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "MY_API_KEY",
    "PGPASSWORD",
    "SSH_AUTH_SOCK",
    "my_service_token",
    "npm_config__auth",
];

/// Profile lines that make the capture exactly `SEEDS`, `PATH` and a `HOME`: the shell replaces itself with one that
/// has a cleared environment.
fn profile() -> String {
    let seeds: String = SEEDS
        .iter()
        .map(|(name, value)| format!(" '{name}={value}'"))
        .collect();
    format!("exec /usr/bin/env -i PATH=\"$PATH\" HOME=/nonexistent-home{seeds} /bin/sh -c \"$4\"")
}

fn setup() -> Setup {
    Setup {
        profile: profile(),
        ..Setup::default()
    }
}

fn user_dir(fx: &Fixture) -> PathBuf {
    fx.root.join("home/.config/collide")
}

/// A file run of a fake Claude that dumps its launch (its words, environment and folder) to `dumped`.
fn dumping(root: &TempRoot) -> (Fixture, PathBuf) {
    let dumped = root.join("launch.json");
    let path = recording_with(
        root.path(),
        "scrub.jsonl",
        &[json!({"dump_launch": dumped})],
    );
    (Fixture::new(&path, setup()), dumped)
}

fn env_of(dumped: &Path) -> serde_json::Map<String, Value> {
    let seen: Value = serde_json::from_str(&fs::read_to_string(dumped).unwrap()).unwrap();
    seen["env"]
        .as_object()
        .expect("the launch has an environment")
        .clone()
}

fn finished(fx: &mut Fixture) -> String {
    let run = fx.started();
    assert_eq!(fx.wait_final(&run), PhaseState::Ended {});
    run
}

#[test]
fn a_phase_child_has_none_of_the_ten_secret_shaped_names_and_keeps_the_rest() {
    let root = TempRoot::new();
    let (mut fx, dumped) = dumping(&root);
    finished(&mut fx);
    let env = env_of(&dumped);
    for name in REMOVED {
        assert!(!env.contains_key(name), "{name} reached the child");
    }
    assert_eq!(env.get("KEEP_ME"), Some(&json!("kept")));
    assert_eq!(
        env.get("ANTHROPIC_API_KEY"),
        Some(&json!("value-of-anthropic-api-key")),
        "the adapter keeps ANTHROPIC_*"
    );
}

#[test]
fn a_phase_child_has_git_signed_out_and_claude_told_to_scrub_its_subprocesses() {
    let root = TempRoot::new();
    let (mut fx, dumped) = dumping(&root);
    finished(&mut fx);
    let env = env_of(&dumped);
    assert_eq!(env.get("GIT_CONFIG_COUNT"), Some(&json!("1")));
    assert_eq!(
        env.get("GIT_CONFIG_KEY_0"),
        Some(&json!("credential.helper"))
    );
    assert_eq!(env.get("GIT_CONFIG_VALUE_0"), Some(&json!("")));
    assert_eq!(
        env.get("CLAUDE_CODE_SUBPROCESS_ENV_SCRUB"),
        Some(&json!("1")),
        "added after the adapter's strip of CLAUDE_*"
    );
}

#[test]
fn the_run_record_names_the_ten_removed_variables_and_holds_no_value() {
    let root = TempRoot::new();
    let (mut fx, _dumped) = dumping(&root);
    let run = finished(&mut fx);
    let record = record_of(&mut fx, &run);
    assert_eq!(record.env_removed, REMOVED);
    let text = serde_json::to_string(&record).unwrap();
    for (name, value) in SEEDS {
        assert!(
            !text.contains(value),
            "the record holds the value of {name}"
        );
    }
}

#[test]
fn a_name_in_the_users_keep_list_reaches_the_child_and_is_not_in_the_record() {
    let root = TempRoot::new();
    let (mut fx, dumped) = dumping(&root);
    fs::write(
        user_dir(&fx).join("config.yaml"),
        "run:\n  env_keep: [DEPLOY_PAT, MY_API_KEY]\n",
    )
    .unwrap();
    let run = finished(&mut fx);
    let env = env_of(&dumped);
    assert_eq!(env.get("DEPLOY_PAT"), Some(&json!("value-of-deploy-pat")));
    assert_eq!(env.get("MY_API_KEY"), Some(&json!("value-of-my-api-key")));
    assert!(
        !env.contains_key("GITHUB_TOKEN"),
        "only the names the list gives"
    );
    let record = record_of(&mut fx, &run);
    assert!(!record.env_removed.iter().any(|name| name == "DEPLOY_PAT"));
    assert_eq!(record.env_removed.len(), 8);
}

#[test]
fn a_keep_list_that_cannot_be_read_refuses_the_start_and_no_agent_runs() {
    let root = TempRoot::new();
    let (mut fx, dumped) = dumping(&root);
    fs::write(user_dir(&fx).join("config.yaml"), "run:\n  env_keep: [1]\n").unwrap();
    match fx.start(&fx.start_params()) {
        RunStartResult::Refused { problems } => {
            let text = format!("{problems:?}");
            assert!(text.contains("env_keep"), "{text}");
        }
        RunStartResult::Started { run } => panic!("the run {run} started"),
    }
    assert!(
        !dumped.exists(),
        "an agent started with a list that could not be read"
    );
}

#[test]
fn a_boards_keep_list_is_read_for_a_prompt_run_on_that_board() {
    let root = TempRoot::new();
    let dumped = root.join("launch.json");
    let recording = report_with(&root, &[json!({"dump_launch": dumped})]);
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, setup()));
    let dir = user_dir(&fx).join("boards").join(&board);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("config.yaml"), "run:\n  env_keep: [PGPASSWORD]\n").unwrap();
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);
    let env = env_of(&dumped);
    assert_eq!(env.get("PGPASSWORD"), Some(&json!("value-of-pgpassword")));
    assert!(!env.contains_key("DEPLOY_PAT"));
    let record = record_of(&mut fx, &run);
    assert!(!record.env_removed.iter().any(|name| name == "PGPASSWORD"));
    assert_eq!(record.env_removed.len(), 9);
}

/// The token file of a run that waits in its phase, and the run's folder, while the child holds on.
struct Held {
    run: String,
    folder: PathBuf,
    release: PathBuf,
}

fn held(fx: &mut Fixture, ready: &Path, release: &Path) -> Held {
    let run = fx.started();
    wait_until("the child is up", Duration::from_secs(30), || {
        ready.exists()
    });
    let folder = fx.paths().runs_dir.join(&run);
    Held {
        run,
        folder,
        release: release.to_path_buf(),
    }
}

#[test]
fn the_run_token_is_a_file_of_mode_0600_in_the_run_folder_while_the_child_runs_and_gone_after() {
    let root = TempRoot::new();
    let (ready, release, dumped) = (
        root.join("ready"),
        root.join("release"),
        root.join("launch.json"),
    );
    let path = recording_with(
        root.path(),
        "token.jsonl",
        &[
            json!({"dump_launch": dumped}),
            json!({"touch": ready}),
            json!({"wait_file": release}),
        ],
    );
    let mut fx = Fixture::new(&path, setup());
    let held = held(&mut fx, &ready, &release);
    let token_file = held.folder.join("token");
    let mode = fs::metadata(&token_file)
        .expect("the token file is there")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let token = fs::read_to_string(&token_file).unwrap();
    assert_eq!(token.len(), 64, "32 random bytes as hex");
    assert!(token.bytes().all(|b| b.is_ascii_hexdigit()));
    let seen = fs::read_to_string(&dumped).unwrap();
    assert!(
        !seen.contains(&token),
        "the token is in the file only: not in the argv or the environment"
    );
    fs::write(&held.release, "go").unwrap();
    assert_eq!(fx.wait_final(&held.run), PhaseState::Ended {});
    // The end hook that removes the file runs just after the phase is final.
    wait_until("the token file is removed", Duration::from_secs(30), || {
        !token_file.exists()
    });
}

#[test]
fn two_runs_have_two_tokens() {
    let root = TempRoot::new();
    let mut tokens = Vec::new();
    for round in 0..2 {
        let (ready, release) = (
            root.join(&format!("ready-{round}")),
            root.join(&format!("release-{round}")),
        );
        let path = recording_with(
            root.path(),
            &format!("token-{round}.jsonl"),
            &[json!({"touch": ready}), json!({"wait_file": release})],
        );
        let mut fx = Fixture::new(&path, setup());
        let held = held(&mut fx, &ready, &release);
        tokens.push(fs::read_to_string(held.folder.join("token")).unwrap());
        fs::write(&held.release, "go").unwrap();
        assert_eq!(fx.wait_final(&held.run), PhaseState::Ended {});
    }
    assert_ne!(tokens[0], tokens[1]);
}

// ---- a run's token signs in (ts-0264-aa) ----------------------------------------------------------------------------

/// A held run's token, read from its file.
fn token_of(held: &Held) -> String {
    fs::read_to_string(held.folder.join("token")).unwrap()
}

/// A connection signed in with `token`, or the code the daemon refused it with.
fn sign_in(fx: &Fixture, token: &str) -> Result<OwnerClient, i64> {
    match OwnerClient::connect_with_token(&fx.paths(), "run-token-test", false, token) {
        Ok(client) => Ok(client),
        Err(ClientError::Rpc(error)) => Err(error.code),
        Err(other) => panic!("not an answer of the daemon: {other}"),
    }
}

/// A fake Claude run that holds in its phase until the test says go.
fn held_run(root: &TempRoot, name: &str) -> (Fixture, Held) {
    let (ready, release) = (
        root.join(&format!("{name}-ready")),
        root.join(&format!("{name}-go")),
    );
    let path = recording_with(
        root.path(),
        &format!("{name}.jsonl"),
        &[json!({"touch": ready}), json!({"wait_file": release})],
    );
    let mut fx = Fixture::new(&path, setup());
    let held = held(&mut fx, &ready, &release);
    (fx, held)
}

#[test]
fn a_live_runs_token_signs_in_as_that_runs_agent_and_is_refused_once_the_run_ended() {
    let root = TempRoot::new();
    let (mut fx, held) = held_run(&root, "ends");
    let token = token_of(&held);

    let client = sign_in(&fx, &token).expect("the live run's token signs in");

    assert_eq!(client.actor().kind, collide_core::change::ActorKind::Agent);
    assert_eq!(client.actor().run.as_deref(), Some(held.run.as_str()));
    fs::write(&held.release, "go").unwrap();
    assert_eq!(fx.wait_final(&held.run), PhaseState::Ended {});
    wait_until("the token file is removed", Duration::from_secs(30), || {
        !held.folder.join("token").exists()
    });
    assert_eq!(sign_in(&fx, &token).err(), Some(code::TOKEN_REFUSED));
    // The token is in the file only: not in the run's record, its events or the Queue.
    let seen = format!(
        "{:?}{:?}{:?}",
        fx.record(&held.run),
        fx.events(),
        fx.queue_all()
    );
    assert!(
        !seen.contains(&token),
        "the token is in what the daemon keeps"
    );
}

#[test]
fn a_stopped_runs_token_file_is_gone_and_its_token_is_refused() {
    let root = TempRoot::new();
    let (mut fx, held) = held_run(&root, "stops");
    let token = token_of(&held);
    assert!(sign_in(&fx, &token).is_ok());

    let stopped: RunStopResult = fx
        .client
        .call(
            "run.stop",
            &RunStopParams {
                run: held.run.clone(),
                grace_secs: Some(1),
            },
            Some(Duration::from_secs(30)),
        )
        .unwrap();

    assert_eq!(stopped.state, collide_core::state::RunState::Stopped {});
    wait_until("the token file is removed", Duration::from_secs(30), || {
        !held.folder.join("token").exists()
    });
    assert_eq!(sign_in(&fx, &token).err(), Some(code::TOKEN_REFUSED));
}

#[test]
fn a_restarted_daemon_that_adopts_a_live_run_keeps_its_token_working() {
    let root = TempRoot::new();
    let (mut fx, held) = held_run(&root, "restarts");
    let token = token_of(&held);
    fx.stop_daemon();

    fx.start_daemon();

    assert_eq!(token_of(&held), token, "the file was left alone");
    let client = sign_in(&fx, &token).expect("the adopted run's token signs in");
    assert_eq!(client.actor().run.as_deref(), Some(held.run.as_str()));
}

#[test]
fn a_restarted_daemon_removes_the_token_file_of_a_run_it_knows_nothing_of() {
    let root = TempRoot::new();
    let (mut fx, held) = held_run(&root, "stale");
    fx.stop_daemon();
    // A run that ended while the daemon was down, with a crash before its file was removed.
    let stale = fx.paths().runs_dir.join("run-1-9");
    fs::create_dir_all(&stale).unwrap();
    fs::write(stale.join("token"), "stale-token").unwrap();
    fs::set_permissions(stale.join("token"), fs::Permissions::from_mode(0o600)).unwrap();

    fx.start_daemon();

    assert!(
        !stale.join("token").exists(),
        "the stale token file is gone"
    );
    assert!(held.folder.join("token").exists(), "the live run's is not");
}
