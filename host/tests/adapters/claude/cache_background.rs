//! A board's toolchain cache is made in the background (ts-0260-rt; Stage 3e, open question 24): `run.start` answers at
//! once, the run waits for the clone as a run `paused` for `cache`, nothing else waits, one clone serves every run of
//! the board that starts during it, and a run's first phase starts when the cache is whole. The filesystem helper is
//! [`HeldClone`], which blocks every clone until the test lets it go: no real clone and no sleep. Every daemon here has
//! a login shell of `env -i` and a temp home, so the person's caches are the fixture's.

use super::common::TempRoot;
use super::common::cache_clone::{Answer, HeldClone};
use super::file_run::{Fixture, Setup, git};
use super::quick_run::{
    PROMPT, call, create, open, quick_in, record_of, report_with, rpc_error, started, task,
    wait_ended, wait_item, wait_state,
};
use super::run_command::Cli;
use super::toolchain_cache::{PROFILE, cache_of, person_has_caches};
use collide_core::item::Category;
use collide_core::owner::{
    AnswerKind, BoardListParams, BoardListResult, BoardRemoveParams, QueueAnswer, QueueKind,
    RunStopParams, RunStopResult,
};
use collide_core::state::{PauseCause, RunState};
use collide_host::owner_client::ClientError;
use collide_host::toolchain_cache::{CloneTree, ROWS};
use serde_json::Value;
use std::fs;
use std::sync::Arc;
use std::time::Duration;

const WAITING: RunState = RunState::Paused {
    cause: PauseCause::Cache,
};

fn setup(cloner: &Arc<HeldClone>) -> Setup {
    let cloner: Arc<dyn CloneTree + Send + Sync> = cloner.clone();
    Setup {
        profile: PROFILE.to_string(),
        cache_clone: Some(cloner),
        ..Setup::default()
    }
}

/// A board with the person's caches, whose clones are held by `held`, and one ready task.
fn held_board(root: &TempRoot, held: &Arc<HeldClone>) -> (Fixture, String, String) {
    let recording = report_with(root, &[]);
    let (fx, board, key) = quick_in(Fixture::new(&recording, setup(held)));
    person_has_caches(&fx);
    (fx, board, key)
}

fn state_of(fx: &mut Fixture, run: &str) -> RunState {
    super::quick_run::run_get(fx, run).summary.state
}

fn cache_is_whole(fx: &Fixture, board: &str) -> bool {
    ROWS.iter()
        .all(|row| cache_of(fx, board).join(row.folder).is_dir())
}

fn wait_for_cache(fx: &Fixture, board: &str) {
    super::common::wait_until("the cache is whole", Duration::from_secs(30), || {
        cache_is_whole(fx, board)
    });
}

#[test]
fn run_start_answers_while_the_clone_is_held_and_another_request_on_the_connection_is_answered() {
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Clone);
    let (mut fx, board, key) = held_board(&root, &held);
    let run = started(&mut fx, &board, &key);
    held.wait_for_calls(1);
    let listed: BoardListResult = call(&mut fx, "board.list", &BoardListParams {});
    assert!(listed.boards.iter().any(|each| each.id == board));
    assert_eq!(
        held.calls().len(),
        1,
        "the clone is still in its first call"
    );
    assert!(!cache_is_whole(&fx, &board));
    held.release();
    wait_item(&mut fx, &run, QueueKind::Review);
}

#[test]
fn the_run_waits_as_paused_for_the_cache_and_its_first_phase_starts_after_the_release() {
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Clone);
    let (mut fx, board, key) = held_board(&root, &held);
    let run = started(&mut fx, &board, &key);
    held.wait_for_calls(1);
    assert_eq!(state_of(&mut fx, &run), WAITING);
    assert_eq!(fx.phases.state(&Fixture::key(&run)), None, "no phase yet");
    held.release();
    wait_item(&mut fx, &run, QueueKind::Review);
    wait_ended(&mut fx, &run);
    assert!(fx.phases.state(&Fixture::key(&run)).is_some());
}

#[test]
fn two_runs_of_one_board_during_a_held_clone_make_one_clone_and_both_start_after_the_release() {
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Clone);
    let (mut fx, board, key) = held_board(&root, &held);
    let second_key = create(&mut fx, &board, "a second task");
    let first = started(&mut fx, &board, &key);
    held.wait_for_calls(1);
    let second = started(&mut fx, &board, &second_key);
    assert_eq!(state_of(&mut fx, &first), WAITING);
    assert_eq!(state_of(&mut fx, &second), WAITING);
    held.release();
    wait_item(&mut fx, &first, QueueKind::Review);
    wait_item(&mut fx, &second, QueueKind::Review);
    assert_eq!(
        held.calls().len(),
        ROWS.len(),
        "one clone, a call for each cache"
    );
}

#[test]
fn a_run_of_another_board_starts_while_the_first_boards_clone_is_held() {
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Clone);
    let (mut fx, board, key) = held_board(&root, &held);
    held.hold_only(&board);
    let other_repo = fx.root.join("other-repo");
    fs::create_dir(&other_repo).unwrap();
    git(&other_repo, &["init", "-q", "-b", "main"]);
    fs::write(other_repo.join("README"), "hello\n").unwrap();
    git(&other_repo, &["add", "."]);
    git(&other_repo, &["commit", "-q", "-m", "start"]);
    let other = open(&mut fx, &other_repo);
    let other_key = create(&mut fx, &other, PROMPT);
    let first = started(&mut fx, &board, &key);
    held.wait_for_calls(1);
    let second = started(&mut fx, &other, &other_key);
    wait_item(&mut fx, &second, QueueKind::Review);
    assert_eq!(
        state_of(&mut fx, &first),
        WAITING,
        "the first board still waits"
    );
    held.release();
    wait_item(&mut fx, &first, QueueKind::Review);
}

#[test]
fn a_clone_that_fails_leaves_the_folders_empty_and_the_run_goes_on() {
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Refuse);
    let (mut fx, board, key) = held_board(&root, &held);
    let run = started(&mut fx, &board, &key);
    held.wait_for_calls(1);
    assert_eq!(state_of(&mut fx, &run), WAITING);
    held.release();
    wait_item(&mut fx, &run, QueueKind::Review);
    for row in ROWS {
        let folder = cache_of(&fx, &board).join(row.folder);
        assert!(folder.is_dir(), "{}", folder.display());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "{}", row.folder);
    }
}

#[test]
fn stopping_a_waiting_run_ends_its_wait_and_the_clone_is_kept_for_the_next_run() {
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Clone);
    let (mut fx, board, key) = held_board(&root, &held);
    let run = started(&mut fx, &board, &key);
    held.wait_for_calls(1);
    let stopped: RunStopResult = call(
        &mut fx,
        "run.stop",
        &RunStopParams {
            run: run.clone(),
            grace_secs: Some(1),
        },
    );
    assert_eq!(stopped.state, RunState::Stopped {});
    held.release();
    wait_for_cache(&fx, &board);
    assert_eq!(state_of(&mut fx, &run), RunState::Stopped {});
    assert_eq!(
        fx.phases.state(&Fixture::key(&run)),
        None,
        "it never started"
    );
    let calls = held.calls().len();
    let next_key = create(&mut fx, &board, "the next task");
    let next = started(&mut fx, &board, &next_key);
    wait_item(&mut fx, &next, QueueKind::Review);
    assert_eq!(
        held.calls().len(),
        calls,
        "the kept cache was not made again"
    );
}

/// Stops `run`, which is waiting: the run ends and its wait with it, while the board's clone goes on.
fn stop_waiting(fx: &mut Fixture, run: &str) {
    let stopped: RunStopResult = call(
        fx,
        "run.stop",
        &RunStopParams {
            run: run.to_string(),
            grace_secs: Some(1),
        },
    );
    assert_eq!(stopped.state, RunState::Stopped {});
}

#[test]
fn a_board_whose_cache_is_being_made_is_not_removed_until_it_is_made() {
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Clone);
    let (mut fx, board, key) = held_board(&root, &held);
    let run = started(&mut fx, &board, &key);
    held.wait_for_calls(1);
    // The run is stopped, so the clone is the only thing left on the board.
    stop_waiting(&mut fx, &run);
    let params = BoardRemoveParams {
        board: board.clone(),
    };
    let (_, words) = rpc_error(&mut fx, "board.remove", &params);
    assert!(
        words.contains("toolchain cache is being made"),
        "plain words, got {words:?}"
    );
    let listed: BoardListResult = call(&mut fx, "board.list", &BoardListParams {});
    assert!(listed.boards.iter().any(|each| each.id == board));
    held.release();
    wait_for_cache(&fx, &board);
    super::common::wait_until("the board is removed", Duration::from_secs(30), || {
        let answer: Result<Value, ClientError> =
            fx.client
                .call("board.remove", &params, Some(Duration::from_secs(60)));
        match answer {
            Ok(_) => true,
            Err(ClientError::Rpc(_)) => false,
            Err(other) => panic!("board.remove: {other}"),
        }
    });
    assert!(
        !cache_of(&fx, &board).exists(),
        "the cache folder and any .making folder are gone"
    );
}

#[test]
fn resume_of_a_run_waiting_for_the_cache_says_it_goes_on_by_itself_and_starts_nothing() {
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Clone);
    let (mut fx, board, key) = held_board(&root, &held);
    let run = started(&mut fx, &board, &key);
    held.wait_for_calls(1);
    let command = Cli::of(&fx).spawn(&["--resume", &run], "");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(state_of(&mut fx, &run), WAITING, "not resumed early");
    assert_eq!(fx.phases.state(&Fixture::key(&run)), None, "no phase yet");
    assert_eq!(held.calls().len(), 1, "no second clone");
    held.release();
    let outcome = command.join().unwrap();
    assert!(outcome.out.contains("goes on by itself"), "{}", outcome.out);
    assert_eq!(held.calls().len(), ROWS.len(), "one clone in all");
}

#[test]
fn a_run_waiting_when_the_daemon_stops_goes_on_after_the_restart() {
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Refuse);
    let (mut fx, board, key) = held_board(&root, &held);
    let run = started(&mut fx, &board, &key);
    held.wait_for_calls(1);
    fx.stop_daemon();
    // The clone of the stopped daemon ends (refused: the folders start empty) and its thread finds the daemon gone.
    held.release();
    wait_for_cache(&fx, &board);
    let again = HeldClone::new(Answer::Clone);
    again.release();
    fx.start_daemon_with(setup(&again));
    wait_item(&mut fx, &run, QueueKind::Review);
    wait_ended(&mut fx, &run);
}

#[test]
fn the_disk_pause_comes_before_the_clone_and_a_resume_then_waits_for_it() {
    use super::toolchain_cache::LowForTheCache;
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Clone);
    let freed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut options = setup(&held);
    options.free_space = Some(Arc::new(LowForTheCache {
        freed: freed.clone(),
    }));
    let recording = report_with(&root, &[]);
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, options));
    person_has_caches(&fx);
    let run = started(&mut fx, &board, &key);
    let item = wait_item(&mut fx, &run, QueueKind::DiskFull);
    assert_eq!(
        state_of(&mut fx, &run),
        RunState::Paused {
            cause: PauseCause::Disk
        }
    );
    assert!(held.calls().is_empty(), "the floor is read before a clone");
    freed.store(true, std::sync::atomic::Ordering::SeqCst);
    super::quick_run::answer(&mut fx, &item, QueueAnswer::Resume {});
    held.wait_for_calls(1);
    wait_state(&mut fx, &run, |state| *state == WAITING);
    held.release();
    wait_item(&mut fx, &run, QueueKind::Review);
}

#[test]
fn a_cache_that_cannot_be_made_fails_the_waiting_run_into_its_review_and_leaves_no_task_active() {
    let root = TempRoot::new();
    let held = HeldClone::new(Answer::Vanish);
    let (mut fx, board, key) = held_board(&root, &held);
    let run = started(&mut fx, &board, &key);
    held.wait_for_calls(1);
    assert_eq!(state_of(&mut fx, &run), WAITING);
    held.release();
    let item = wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(item.answers, [AnswerKind::Reprompt, AnswerKind::Discard]);
    wait_state(&mut fx, &run, |state| *state == RunState::Failed {});
    assert_eq!(
        fx.phases.state(&Fixture::key(&run)),
        None,
        "no phase started"
    );
    assert_eq!(task(&mut fx, &board, &key).state.category, Category::Review);
    let record = record_of(&mut fx, &run);
    assert_eq!(record.failure.as_deref(), Some("start"));
    let handoff = record
        .handoff_note_path
        .expect("fail_after_answer writes handoff.md");
    assert!(
        std::path::Path::new(&handoff).is_file(),
        "missing handoff note at {handoff}"
    );
    let words = record.failure_evidence.unwrap_or_default();
    assert!(
        words.contains("toolchain cache"),
        "the reason is on the run's record, got {words:?}"
    );
}
