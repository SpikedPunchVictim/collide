//! The run's guard mode through the daemon (ts-0246-ft; 0.3, 0.7 Run guardrail keys, 0.9): `run.start` records the
//! mode and where it came from on the run's record, `run.guard` tells a launch the same before anything starts, and
//! only the user's two files are read for it, never the repo's. Each test has a daemon of its own under a temp root
//! with fake Claude as `claude` (`quick_run.rs` has the helpers): nothing here reads the owner's files.

use super::common::TempRoot;
use super::file_run::{Fixture, Setup};
use super::quick_run::{
    call, git_out, quick, record_of, refusal, rpc_error, start, start_params, started, wait_item,
};
use collide_core::guard_mode::{GuardMode, GuardSource, UNTRUSTED_AUTHOR_REASON};
use collide_core::owner::{QueueKind, RunGuardParams, RunGuardResult, RunStartResult, code};
use collide_host::guard_mode::facts;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

// ---- helpers ------------------------------------------------------------------------------------------------------

/// `~/.config/collide` of the fixture's temp home.
fn user_dir(fx: &Fixture) -> PathBuf {
    fx.root.join("home/.config/collide")
}

fn write_user_default(fx: &Fixture, word: &str) {
    fs::write(
        user_dir(fx).join("config.yaml"),
        format!("run:\n  guard_mode: {word}\n"),
    )
    .unwrap();
}

fn write_board_value(fx: &Fixture, board: &str, word: &str) {
    let dir = user_dir(fx).join("boards").join(board);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("config.yaml"),
        format!("run:\n  guard_mode: {word}\n"),
    )
    .unwrap();
}

fn guard(fx: &mut Fixture, board: &str, launch: Option<GuardMode>) -> RunGuardResult {
    call(
        fx,
        "run.guard",
        &RunGuardParams {
            board: board.to_string(),
            guard_mode: launch,
            presence: None,
        },
    )
}

/// Starts the board's one task with `launch` and returns the record of the run once it reaches review.
fn record_after_start(
    fx: &mut Fixture,
    board: &str,
    key: &str,
    launch: Option<GuardMode>,
) -> collide_core::owner::RunRecordResult {
    let mut params = start_params(board, &[key], None);
    params.guard_mode = launch;
    let RunStartResult::Started { run } = start(fx, &params) else {
        panic!("the start is refused");
    };
    wait_item(fx, &run, QueueKind::Review);
    record_of(fx, &run)
}

// ---- the record ---------------------------------------------------------------------------------------------------

#[test]
fn a_prompt_started_with_a_launch_value_records_it_and_its_source() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let record = record_after_start(&mut fx, &board, &key, Some(GuardMode::AskEverything));
    assert_eq!(record.guard_mode, Some(GuardMode::AskEverything));
    assert_eq!(record.guard_source, Some(GuardSource::Launch));
}

#[test]
fn with_nothing_set_the_record_says_contained_from_the_default() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Review);
    let record = record_of(&mut fx, &run);
    assert_eq!(record.guard_mode, Some(GuardMode::Contained));
    assert_eq!(record.guard_source, Some(GuardSource::Default));
}

#[test]
fn the_users_default_is_recorded_as_the_default() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    write_user_default(&fx, "ask_everything");
    let record = record_after_start(&mut fx, &board, &key, None);
    assert_eq!(record.guard_mode, Some(GuardMode::AskEverything));
    assert_eq!(record.guard_source, Some(GuardSource::Default));
}

#[test]
fn the_boards_value_beats_the_default_and_is_recorded_as_the_board() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    write_user_default(&fx, "contained");
    write_board_value(&fx, &board, "ask_everything");
    let record = record_after_start(&mut fx, &board, &key, None);
    assert_eq!(record.guard_mode, Some(GuardMode::AskEverything));
    assert_eq!(record.guard_source, Some(GuardSource::Board));
}

#[test]
fn a_value_in_the_users_file_that_is_not_a_mode_refuses_the_start_naming_the_key_and_the_words() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    write_user_default(&fx, "auto");
    let problems = refusal(start(&mut fx, &start_params(&board, &[&key], None)));
    assert_eq!(problems.len(), 1, "{problems:?}");
    for part in [
        "run.guard_mode",
        "`auto`",
        "`contained`",
        "`ask_everything`",
    ] {
        assert!(
            problems[0].contains(part),
            "`{part}` missing: {}",
            problems[0]
        );
    }
    assert!(fx.queue_all().is_empty());
}

#[test]
fn a_file_task_run_records_the_users_default() {
    let mut fx = Fixture::new(&super::fake::recording("report"), Setup::default());
    write_user_default(&fx, "ask_everything");
    let run = fx.started();
    fx.wait_final(&run);
    let record = record_of(&mut fx, &run);
    assert_eq!(record.guard_mode, Some(GuardMode::AskEverything));
    assert_eq!(record.guard_source, Some(GuardSource::Default));
}

// ---- the launch facts ---------------------------------------------------------------------------------------------

#[test]
fn the_launch_facts_name_the_mode_and_the_source_of_each_layer() {
    let root = TempRoot::new();
    let (mut fx, board, _key) = quick(&root, &[]);
    let said = guard(&mut fx, &board, None);
    assert_eq!(
        (said.guard_mode, said.source, said.reason),
        (GuardMode::Contained, GuardSource::Default, None)
    );

    write_user_default(&fx, "ask_everything");
    let said = guard(&mut fx, &board, None);
    assert_eq!(
        (said.guard_mode, said.source),
        (GuardMode::AskEverything, GuardSource::Default)
    );

    write_board_value(&fx, &board, "contained");
    let said = guard(&mut fx, &board, None);
    assert_eq!(
        (said.guard_mode, said.source),
        (GuardMode::Contained, GuardSource::Board)
    );

    let said = guard(&mut fx, &board, Some(GuardMode::AskEverything));
    assert_eq!(
        (said.guard_mode, said.source),
        (GuardMode::AskEverything, GuardSource::Launch)
    );
}

#[test]
fn the_repos_file_is_not_read_for_the_mode() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let repo = fx.repo.clone();
    fs::create_dir_all(repo.join(".collide")).unwrap();
    fs::write(
        repo.join(".collide/config.yaml"),
        "run:\n  guard_mode: ask_everything\n",
    )
    .unwrap();
    git_out(&repo, &["add", "."]);
    git_out(
        &repo,
        &["commit", "-q", "-m", "a repo that sets the run mode"],
    );
    let said = guard(&mut fx, &board, None);
    assert_eq!(
        (said.guard_mode, said.source),
        (GuardMode::Contained, GuardSource::Default)
    );
    let record = record_after_start(&mut fx, &board, &key, None);
    assert_eq!(record.guard_mode, Some(GuardMode::Contained));
    assert_eq!(record.guard_source, Some(GuardSource::Default));
}

#[test]
fn the_launch_facts_of_a_board_the_daemon_does_not_know_are_not_found() {
    let root = TempRoot::new();
    let (mut fx, _board, _key) = quick(&root, &[]);
    let (error, _) = rpc_error(
        &mut fx,
        "run.guard",
        &RunGuardParams {
            board: "board-99".to_string(),
            guard_mode: None,
            presence: None,
        },
    );
    assert_eq!(error, code::NOT_FOUND);
}

#[test]
fn the_launch_facts_with_a_bad_value_in_the_users_file_are_a_conflict_naming_the_key() {
    let root = TempRoot::new();
    let (mut fx, board, _key) = quick(&root, &[]);
    write_board_value(&fx, &board, "ask everything");
    let (error, message) = rpc_error(
        &mut fx,
        "run.guard",
        &RunGuardParams {
            board: board.clone(),
            guard_mode: None,
            presence: None,
        },
    );
    assert_eq!(error, code::CONFLICT);
    assert!(message.contains("run.guard_mode"), "{message}");
    assert!(message.contains("`ask_everything`"), "{message}");
}

#[test]
fn the_launch_facts_in_words_leave_the_reason_out_unless_the_source_needs_one() {
    let root = TempRoot::new();
    let (mut fx, board, _key) = quick(&root, &[]);
    let value = serde_json::to_value(guard(&mut fx, &board, None)).unwrap();
    assert_eq!(
        value,
        json!({ "guard_mode": "contained", "source": "default", "presence": "present" })
    );
}

// ---- an untrusted author ------------------------------------------------------------------------------------------

fn temp_home(root: &TempRoot) -> PathBuf {
    let home = root.join("home");
    fs::create_dir_all(home.join(".config/collide/boards/board-1")).unwrap();
    home
}

fn set(home: &Path, relative: &str, word: &str) {
    fs::write(
        home.join(".config/collide").join(relative),
        format!("run:\n  guard_mode: {word}\n"),
    )
    .unwrap();
}

#[test]
fn an_untrusted_author_gets_ask_everything_and_the_reason_whatever_every_layer_says() {
    let root = TempRoot::new();
    let home = temp_home(&root);
    set(&home, "config.yaml", "contained");
    set(&home, "boards/board-1/config.yaml", "contained");
    let said = facts(
        Some(&home),
        "board-1",
        Some(GuardMode::Contained),
        None,
        true,
    )
    .unwrap();
    assert_eq!(said.guard_mode, GuardMode::AskEverything);
    assert_eq!(said.source, GuardSource::UntrustedAuthor);
    assert_eq!(said.reason.as_deref(), Some(UNTRUSTED_AUTHOR_REASON));
}

#[test]
fn a_trusted_author_has_no_reason_and_every_layer_counts() {
    let root = TempRoot::new();
    let home = temp_home(&root);
    set(&home, "boards/board-1/config.yaml", "ask_everything");
    let said = facts(Some(&home), "board-1", None, None, false).unwrap();
    assert_eq!(
        (said.guard_mode, said.source, said.reason),
        (GuardMode::AskEverything, GuardSource::Board, None)
    );
}

#[test]
fn a_board_id_that_is_not_a_safe_token_reads_no_file() {
    let root = TempRoot::new();
    let home = temp_home(&root);
    let error = facts(Some(&home), "../board-1", None, None, false).unwrap_err();
    assert!(error.contains("not a safe token"), "{error}");
}

// ---- the flags of the person's own Claude settings (ts-0256-jw) ---------------------------------------------------

const GUARD_FIXTURE: &str = include_str!("fixtures/user-settings-guard.json");

fn write_user_claude_settings(fx: &Fixture, text: &str) {
    let dir = fx.root.join("home/.claude");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("settings.json"), text).unwrap();
}

#[test]
fn the_launch_facts_return_the_flags_of_the_users_claude_settings_with_their_sentences() {
    use collide_core::owner::UserFlagKind;
    let root = TempRoot::new();
    let (mut fx, board, _key) = quick(&root, &[]);
    write_user_claude_settings(&fx, GUARD_FIXTURE);
    let said = guard(&mut fx, &board, None);
    let kinds: Vec<(UserFlagKind, &str)> = said
        .flags
        .iter()
        .map(|flag| (flag.kind, flag.name.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            (UserFlagKind::AllowRule, "Bash(git:*)"),
            (UserFlagKind::AllowRule, "WebFetch(domain:example.com)"),
            (UserFlagKind::DefaultMode, "acceptEdits"),
            (UserFlagKind::Hook, "PreToolUse:Bash"),
            (UserFlagKind::SecretEnv, "MY_API_KEY"),
        ]
    );
    assert!(said.flags.iter().all(|flag| !flag.sentence.is_empty()));
    let wire = serde_json::to_string(&said).unwrap();
    assert!(!wire.contains("FIXTURE-SECRET-VALUE"), "{wire}");
    assert!(!wire.contains("fixture-rewrite"), "{wire}");
}

#[test]
fn for_ask_everything_the_hook_sentence_names_the_mode_and_for_contained_it_says_the_fence_holds() {
    let root = TempRoot::new();
    let (mut fx, board, _key) = quick(&root, &[]);
    write_user_claude_settings(&fx, GUARD_FIXTURE);
    let hook_sentence = |said: &RunGuardResult| {
        said.flags
            .iter()
            .find(|flag| flag.name == "PreToolUse:Bash")
            .expect("the hook is flagged")
            .sentence
            .clone()
    };
    let ask = guard(&mut fx, &board, Some(GuardMode::AskEverything));
    assert!(hook_sentence(&ask).contains("Ask everything"), "{ask:?}");
    let contained = guard(&mut fx, &board, Some(GuardMode::Contained));
    assert!(
        hook_sentence(&contained).contains("Contained"),
        "{contained:?}"
    );
    assert!(hook_sentence(&contained).contains("fence still holds"));
}

#[test]
fn a_claude_settings_file_that_cannot_be_read_leaves_the_flags_out_and_the_mode_is_still_given() {
    let root = TempRoot::new();
    let (mut fx, board, _key) = quick(&root, &[]);
    write_user_claude_settings(&fx, "{ \"permissions\": ");
    let said = guard(&mut fx, &board, None);
    assert!(said.flags.is_empty());
    assert_eq!(said.guard_mode, GuardMode::Contained);
}
