---
id: ts-0260-rt
kind: task
status: done
title: "Make a board's toolchain cache in the background"
owners: []
links:
  - { type: blocked-by, to: ts-0257-gs }
---

## Goal

A board's private toolchain cache (`ts-0257-gs`) is made inside `run.start`, and the daemon answers one connection's
requests one at a time. So the board's first contained run holds the window's other calls until the clone ends: the
pnpm store took 143 s in `ts-0243-zv` (measured), about 2.5 minutes with the cargo registry. The owner chose
(2026-12-04): make the cache in the background. The clone still starts at the board's first contained run; that
run waits for it, and nothing else does.

## Success criteria

- **`run.start` answers at once.** It does not wait for the clone. The run is recorded and the clone goes on in
  the background; the run's first phase starts when its cache is ready.
- **The window is never held.** While a clone runs, every other request on the same connection, and on others, is
  answered as it is with no clone running.
- **The run says why it waits.** While it waits, the run record carries plain words, such as "Making this board's
  toolchain cache: once per board, a few minutes". Use a slot the Loop page already shows for a run (its state or
  its problems line). If no such slot exists, do not design one: say so under Decisions.
- **One clone per board.** A second run of the same board that starts during the clone waits on the same clone; it
  never starts a second. Runs of other boards are not held by it.
- **No half-made cache.** The clone lands under a temporary name beside the cache folder and is renamed into place
  when it is whole. A daemon that stops mid-clone leaves no folder that `ensure` would keep as made; the next run
  starts the clone again. A temporary folder left by a stop is deleted by its exact path before the next clone.
- **The guards still hold.** The disk guard (`Before::Cache`) is read before the clone starts; a pause leaves the run
  paused as today. A clone that fails leaves that folder empty, as today. Stopping a run while it waits ends the
  wait; the clone itself may finish and is kept for the next run.
- **Restart.** A run that was waiting when the daemon stopped is not lost: after the restart it starts or waits
  for the clone again, or shows a pause with Resume. Which of the two fits the run's restart path is an item
  decision; say which under Decisions.

## Tests

Write these first, with a `CloneTree` test double that blocks until the test lets it go (no real clone, no sleep):

- `run.start` returns while the clone is held; a `board.list` (or any other request) on the same connection is
  answered while it is held.
- The run's record shows the waiting words while held, and the first phase starts after release.
- Two runs of one board during a held clone: one `clone_tree` call; both start after release.
- A run of another board starts while the first board's clone is held.
- A clone that fails: the folder is empty and the run goes on, as today.
- No half-made cache: a clone stopped before the rename leaves no cache folder; the next start clones again and
  deletes the stale temporary folder by its path.
- Stopping a waiting run ends its wait; the clone's result is kept.
- The disk guard's pause before a clone, as in `ts-0257-gs`'s tests.

## Notes

- IMPLEMENTATION_PLAN.md: open question 24's answer ("at the board's first contained run") and Stage 3e's cache
  criterion. Owner, 2026-12-04, on `ts-0257-gs`'s review finding: in the background.
- Area: `host/src/toolchain_cache.rs`, `host/src/file_run.rs` (`FileRuns::board_cache`, `launch`,
  `start_attempt`), `host/src/daemon.rs`. No new dependency. No new UI: the words go in a slot the page already has.
- The finding was read from the code with `ts-0243-zv`'s measured time; it was not run end to end. Test it with the
  blocking double first, to see the hold before fixing it.

### Built

- The hold, seen first: with a `HeldClone` double, `run.start` did not answer until the clone ended (the client gave up
  after 60 s: "waiting for the daemon's answer"), and so would any request behind it on the connection.
- The wire: `PauseCause::Cache` in `core/src/state.rs` (the run's state slot; `core/src/transition.rs` names it;
  `pnpm gen` updated `schemas/` and the pack SDK's generated types). `app/src/components/words.ts` `PAUSE_WORDS` says
  "Making this board's toolchain cache: once per board, a few minutes"; the Loop page's `RunCard` already shows that
  slot as the run's badge, so no layout is new. `host/src/run_cli.rs` `state_words` says it for `collide run`.
- `host/src/toolchain_cache.rs`: `pending(data_dir, board, guard)` says whether a cache is still to be made and reads
  the disk floor for one that is (`Before::Cache`); it makes nothing. `ensure` now clones each folder under
  `<folder>.making` beside it and renames it into place when whole. A temporary folder a stop left is deleted by its
  exact path (`delete_folder`) before the clone; a refused clone deletes it and leaves the folder empty, as before.
- `host/src/file_run.rs`:
  - `launch` returns `Launched::{Started, WaitingForCache}`; it checks `cache_pending` where it made the cache.
  - `wait_for_cache` records the run `paused: cache`, stores its context, and joins `cache_waits` (board to runs). The
    first run of a board starts the thread `make_cache`; later runs only join.
  - `make_cache` (thread, joined at no shutdown) takes the base environment, runs `ensure`, takes the entry out and
    calls `go_on_after_cache` for each run still `paused: cache`: the run goes `running` and `launch` goes on from the
    step the wait stopped, as `resume_disk` does. Disk pause and failure are handled there.
  - `stop_unstarted` also stops a run that is `paused: cache` and drops it from the wait.
  - `recover_cache_waits` (from `recover`) starts the wait again for runs stored as `paused: cache`.
  - `start`, `start_quick`, `begin`, `reprompt` and `resume_disk` take `self: &Arc<Self>`. No new dependency, no async.
- Tests. `host/tests/adapters/claude/cache_background.rs` (11, with `HeldClone` and `Answer::Vanish` in
  `host/tests/common/cache_clone.rs`, which wait on a condition with a 20 s deadline):
  `run_start_answers_while_the_clone_is_held_and_another_request_on_the_connection_is_answered`,
  `the_run_waits_as_paused_for_the_cache_and_its_first_phase_starts_after_the_release`,
  `two_runs_of_one_board_during_a_held_clone_make_one_clone_and_both_start_after_the_release`,
  `a_run_of_another_board_starts_while_the_first_boards_clone_is_held`,
  `a_clone_that_fails_leaves_the_folders_empty_and_the_run_goes_on`,
  `stopping_a_waiting_run_ends_its_wait_and_the_clone_is_kept_for_the_next_run`,
  `a_run_waiting_when_the_daemon_stops_goes_on_after_the_restart`,
  `the_disk_pause_comes_before_the_clone_and_a_resume_then_waits_for_it`,
  `a_cache_that_cannot_be_made_fails_the_waiting_run_into_its_review_and_leaves_no_task_active`,
  `a_board_whose_cache_is_being_made_is_not_removed_until_it_is_made`,
  `resume_of_a_run_waiting_for_the_cache_says_it_goes_on_by_itself_and_starts_nothing`.
  `host/tests/toolchain_cache.rs` (3 new):
  `a_clone_stopped_before_the_rename_leaves_no_cache_folder_and_the_next_start_clones_again`,
  `a_cache_is_pending_until_every_folder_is_made_and_pending_makes_nothing`,
  `a_pending_cache_under_the_floor_is_a_pause_and_one_that_is_there_needs_no_space`. Two existing clone tests now
  expect the temporary landing path. `app/test/run-state-words.test.ts` (2).
- Seen red at runtime: all of the first eight daemon tests (against the code before the change: `run.start` hung until
  the client timed out; the disk test hung at the resume); the stopped-clone test ("cargo would be kept as made");
  the two `pending` tests (against a stub that returned "not pending"); the words test (entry removed). Not seen red:
  the restart test beyond the hold. Review fixes, each seen red first: the failing-cache test now also asserts the
  words on `run.record`; the `board.remove` test (the remove succeeded); the `--resume` test (the command followed in
  silence).
- Review fix 1: a start that fails after the wait keeps its reason on the run's record: `failure` is `start` and
  `failure_evidence` the words (`FileRuns::record_cache_failure`, from `fail_after_answer`). No new wire field, so no
  `pnpm gen`; `run.record`, the Review item's record and `collide run` already print both.
- Review fix 2: `board.remove` while `cache_waits` has an entry for the board is refused (`CONFLICT`: "its toolchain
  cache is being made. Remove the board when it is done") before anything is deleted; `FileRuns::cache_is_being_made`.
  The entry stays until the clone thread ends, also when its last run was stopped. Also fixed there: `wait_for_cache`
  took an entry with no runs left as "no clone running" and could start a second thread; it now asks whether the
  entry exists. (No test: in the fixture the second thread never clones, so it cannot be seen red.)
- Review fix 3: a run paused for `cache` has no Queue item, so `queue.answer` has nothing to resume, and
  `run.resume` does not exist. The one way to ask is `collide run --resume <run>`: for a run `paused: cache` it now
  says "goes on by itself; there is nothing to resume", starts nothing and follows the run. No second clone, no early
  phase.

### Decisions for the owner

- The slot: the run's state (`paused` with the new cause `cache`), shown by the Loop page's badge. The Loop page has no
  problems line for a run, so nothing else was designed. Alternative: a Queue item as the disk pause has (needs a new
  item kind and wording on the page). Recommendation: the state, as built. Cost: `PauseCause` is shared with phases, so
  a phase could be said to pause for `cache`; no code does.
- Restart: the wait starts again by itself (the clone starts again or the cache is found made). Alternative: a pause
  with Resume. Recommendation: start again: the person did nothing wrong, and a stopped clone leaves no folder to trust.
- Temporary folders are `<folder>.making` inside the cache folder, per folder, not one for the whole cache: a stop
  between folders keeps the folders that are whole. Alternative: one temporary folder for all four.
- A cache that cannot be made after `run.start` answered sends a prompt run to its Review as failed (re-prompt or
  discard), as a stop does; the reason is on `run.record` (`failure: start`, the words as evidence) and in the daemon
  log. The Loop page does not show it yet.
- Checks before the wait (full-gates review): a start that would be refused is refused by `run.start` at once, not after
  the clone. `FileRuns::prepare_start` builds the launch and runs every check that refuses a start (hosts, sandbox
  plan paths, keep list, launch line, `claude` on the PATH, version gate). `launch` calls it before it returns
  `WaitingForCache`, with the cache folder's planned path (`cache_path`, not yet made), and `start_attempt` calls the
  same function after the wait, so nothing is checked by a second copy of the code and a file that changed during the
  clone is read again. The version gate runs twice for a waiting run, and is cached by the binary's path and time, so
  the second call reads the cache. The snapshot, the instruction warning and the run token are written only by
  `start_attempt`.
- The thread is not joined at shutdown: a clone is one call. A daemon that stops leaves runs `paused: cache`.

### Not done, by design

- `start_attempt` (a resume after a usage limit) still calls `board_cache`, which makes the cache synchronously: the
  cache is there after the first run, and only a folder deleted by hand makes it run again.
- The Loop page text and the plan's open question 24 / Stage 3e wording ("at the board's first contained run") may
  say "in the background": proposed for the coordinator, not edited.
- A real run end to end is `ts-0259-tq`'s.

### Review (coordinating agent, 2026-12-04)

- The reason of a start that fails after the wait was only in the daemon log; it is now on `run.record`. Its label
  is `start`, not `cache` (changed in review): any refusal after the wait lands there, not only the cache's.
- `board.remove` is refused while the board's cache is being made, so a finished clone cannot bring back the cache
  of a removed board.
- `collide run --resume` on a cache wait starts nothing: the wait goes on by itself.
- The full gates found four tests red: a start that `run.start` used to refuse at once (a bad hosts entry, a bad write
  path, `claude` missing) was accepted, waited for the clone, and failed into Review. The checks now run before the
  wait too (`FileRuns::prepare_start`, one function for both), so those refusals come back from `run.start` as
  before; the tests are unchanged. `reprompt::stopped_run` now waits for the agent's phase before it stops the run.
- The second gates run found `run_options::a_repository_with_skills_gets_the_plugin_...` red: `prepare_start` built
  the launch line before the snapshot was written, so the line had no `--plugin-dir` (it names the plugin only when
  its folder is there). `prepare_start` now writes the snapshot first, as the start did before this item.
