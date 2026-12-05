---
id: ts-0264-aa
kind: task
status: done
title: "A run's collide reaches the daemon from inside its sandbox"
owners: []
links:
  - { type: blocked-by, to: ts-0263-rd }
---

## Goal

A run's agent cannot reach the daemon with `collide` in either guard mode, so the follow-ups the builder's prompt
tells it to file with `collide task create` are lost. Found by `ts-0259-tq`'s first real run (R4a, contained,
2026-12-04), and again by a probe run in which the agent tried to file what it found:

`collide: the daemon is not running and did not start: could not open the lock file <root>/run/lock: Operation not
permitted (os error 1)`

There are two causes. The CLI's start (`ensure_daemon`) takes the lock file's `flock` before it probes the socket, and
the run's sandbox gives back only the socket in the daemon's `run/` folder. Behind that, the CLI signs in with the
owner's token file, which `ts-0249-zx` denies to the run on purpose. Plan 0.2 already says that from Stage 3e a run
gets a token of its own in its run folder, made as the ask's is; Stage 3e's split left that out. The owner chose the
per-run token (2026-12-04).

## Success criteria

- The CLI probes the socket before it takes the lock: when a daemon answers, it is used and the lock file is not
  touched. Only a start for a daemon that does not answer takes the lock, as today.
- Inside a run (`COLLIDE_RUN` set), the CLI never starts a daemon. When the socket does not answer, it fails and says
  so in plain words: the daemon is not answering, and a run's `collide` does not start it.
- The daemon makes a token for each run when its phase starts (`mint_token`, as for the ask) and writes it in the
  run's folder as `token`, mode `0600`. The run's sandbox already reads that folder. The daemon removes the file and
  forgets the token when the run ends, by any end: done, failed, stopped, the sweep, or a restarted daemon that finds
  the run over. A restarted daemon that adopts a live run reads that run's token back, so the run's `collide` keeps
  working.
- With `COLLIDE_RUN` set, the CLI reads `<data>/runs/<COLLIDE_RUN>/token` and sends it in `initialize`, and does not
  read the owner's token file. Without `COLLIDE_RUN` it is as today.
- A connection that signs in with a run's token is that run's agent, whatever its process tree says: the least power,
  and only the run the token belongs to. A token of a run that has ended is refused as a wrong token is. The owner's
  token works as today, and for it who is asking still comes from the process tree.
- The run's token is never in an environment variable, the run's record, its events, the daemon's log or the Queue.
- The owner's token file stays on the run's deny lists (`ts-0249-zx` unchanged).
- Plan 0.2 ("The CLI's token" and the paragraph on the socket's per-client token) says what was built.

## Tests

Write these first:

- the start: a daemon that answers is used when the lock file cannot be opened (its folder mode `0500`), with no
  lock taken (red today);
- the start with `COLLIDE_RUN` set and no daemon: refused with the sentence above; no lock file made, nothing
  started;
- `initialize` with a live run's token: the actor is that run's agent, from a peer whose tree has no marker; a
  person-only operation is refused; an ended run's token is refused;
- the run's `token` file: present with mode `0600` while the phase runs; gone after the run ends done, and after a
  stop;
- end to end (as `host/tests/task_daemon_process.rs` does): `collide task create` with a live run's `COLLIDE_RUN`,
  the owner's token file unreadable and the lock file unopenable, creates the item in the private root as the
  run's agent;
- `host/tests/token_not_in_env.rs` covers the run's token.

## Notes

- The start: `ensure_daemon` and `ensure_running_from_cli_kind` in `host/src/launch.rs`; the commands that call it
  (`task_daemon.rs` `start_daemon`, and `board_cli.rs`, `config_cli.rs`, `config_set_cli.rs`, `pack_cli.rs`,
  `run_cli.rs`, `stop_cli.rs`).
- The sign-in: `OwnerClient::connect_as` in `host/src/owner_client.rs`; `mint_token`, `classify_peer` and `Caller`
  in `host/src/auth.rs`; `check_initialize` in `core/src/owner.rs`. The ask's token: `host/src/ask_runner.rs`
  (made at launch, removed at the end). `RunToken` in `host/src/otlp.rs` may be reused.
- The run's folder is `SandboxPlan.run_dir`, already in `allowRead`.
- `ts-0259-tq` checks it for real: a contained run's agent runs `collide task create`.

### Built

- **The start** (`host/src/launch.rs`): `ensure_daemon` looks at the socket (`answers`) before it takes the lock, and
  again with the lock held. A daemon that answers is `AlreadyRunning` and the lock file is not opened.
  `ensure_running_from_cli_kind` reads `COLLIDE_RUN` and calls the new `start_from_cli(paths, in_run)`. With `in_run`
  it never starts a daemon: it returns `AlreadyRunning` when the socket answers, else `NO_START_IN_A_RUN` ("the daemon
  is not answering, and a run's `collide` does not start it"). The shim's start and `collide-daemon start` call
  `ensure_daemon` as before.
- **The run's token file.** `write_run_token` and `remove_run_token` in `host/src/file_run.rs` already made and
  removed `<run folder>/token` (mode `0600`, `ui_tools::random_token`, as `ts-0247-vb` built it), at every end
  (`on_phase_end`, `on_phase_pause`, `fail`, `fail_after_answer`; a stop and the sweep end the phase, so they come
  through `on_phase_end`). New: `FileRuns::remove_stale_run_tokens`, called at the end of `recover`, removes the token
  file of any run that the restarted daemon does not hold as `Running`.
- **Finding the run** (`host/src/run_token.rs`, new): `token_path` (a path only for a safe run id,
  `collide_core::resolve::is_safe_token`) and `run_of_token` (reads each run folder's `token` with
  `auth::read_token_file`, so mode `0600` and no link, and compares with `tokens_match`). The file is the one source:
  there is no table in memory, so "forget" is the file's removal and "adopt" needs nothing. No wire change.
- **The sign-in** (`host/src/auth.rs`): `Admitted::initialize_with_runs`; `initialize` calls it with no lookup. A token
  that is not the owner's is looked up; a live run's makes `Caller::RunAgent { run }` whatever the tree said; the
  version is still checked; anything else is the wrong-token refusal. `host/src/daemon.rs` `handshake` calls it with
  `run_token::run_of_token`. `Caller::judge` already refuses a run agent.
- **The CLI's side** (`host/src/owner_client.rs`): `sign_in_token(paths, run)` (the owner's file, or
  `<runs>/<run>/token` for `COLLIDE_RUN`, with the owner's file read only when the run has no token file; a bad id
  fails with "COLLIDE_RUN is not a run id" and reads nothing),
  `OwnerClient::connect_with_token`, and `OwnerClient::actor` (what `initialize` answered). `connect_as` reads
  `COLLIDE_RUN`.
- Tests, seen red at runtime before the code (stubs kept the old behaviour):
  - `host/tests/daemon_process.rs`:
    `a_daemon_that_answers_is_used_when_the_lock_file_cannot_be_opened_and_no_lock_is_taken`,
    `a_run_that_finds_no_daemon_is_told_it_does_not_start_one_and_nothing_is_made`, `a_run_that_finds_a_daemon_uses_it`.
  - `host/tests/auth.rs`: `a_run_token_makes_that_runs_agent_from_a_peer_whose_tree_has_no_marker`,
    `a_run_token_is_that_run_even_when_the_tree_says_the_app_or_another_run`,
    `a_person_only_operation_is_refused_to_a_run_token`, `a_run_token_still_has_its_protocol_version_checked`
    (red); `the_owners_token_still_gets_the_actor_of_the_tree_when_runs_are_looked_up` and
    `a_token_that_is_no_live_runs_is_refused_as_a_wrong_token` guard old behaviour (green before and after).
  - `host/tests/run_token.rs` (new): red were
    `a_command_in_a_run_signs_in_with_the_runs_token_and_does_not_read_the_owners_file`
    and `a_run_whose_token_file_is_gone_says_the_run_has_no_token`; the rest of the file (finding by file, mode, link,
    empty token, safe ids, an id that is not safe) guards the rules.
  - `host/tests/adapters/claude/scrub.rs` (real runs under fake Claude):
    `a_live_runs_token_signs_in_as_that_runs_agent_and_is_refused_once_the_run_ended`
    (also: the token is not in the phase record, events or Queue),
    `a_stopped_runs_token_file_is_gone_and_its_token_is_refused`,
    `a_restarted_daemon_that_adopts_a_live_run_keeps_its_token_working`,
    `a_restarted_daemon_removes_the_token_file_of_a_run_it_knows_nothing_of`: all four red. The file's
    existing tests still cover mode `0600` while the phase runs, removal after done, and no token in the child's
    environment.
  - `host/tests/daemon_follow_ups.rs`: `a_connection_with_a_runs_token_is_that_runs_agent_though_its_tree_says_the_cli`,
    `a_runs_token_is_refused_once_its_file_is_gone`, and the end to end
    `collide_task_create_in_a_run_files_the_item_as_the_runs_agent` (the real `collide`, `COLLIDE_RUN` set, the owner's
    token file `chmod 000`, the lock path a folder: red with "could not open the lock file ... Is a directory"; green
    files the item in the private root with `run: <run>`).
    `the_owners_token_still_reads_the_tree_when_a_run_has_a_token`
    guards old behaviour.
  - `host/tests/token_not_in_env.rs`: `the_scan_reaches_the_files_that_write_read_and_look_up_a_runs_token` (green
    before and after: the scan already covered `host/src`; it now fails if these files leave it).

### Decisions for the owner

- **With `COLLIDE_RUN` set and no `<run>/token` file, the CLI falls back to the owner's token file**, and if that
  cannot be read says the run has no token. While the run's own file is there, the owner's is never read. Why: many
  existing tests make a "run agent" by putting `COLLIDE_RUN` in a child's environment with the owner's token (who is
  asking then comes from the tree, as plan 0.10 says). Failing hard there broke 12 of them. The fallback weakens
  nothing: the run's sandbox denies the owner's file, and the daemon still judges the caller by the tree. Alternative:
  fail when the run has no token and change those tests to write a token file. Recommend the fallback.
- **The file is the only record of a run's token** (no in-memory table). Alternative: a table in `FileRuns`, filled at
  launch and at adoption. The file wins here: it needs no adoption step, no forgetting step, and a test can give a run
  a token by writing the file. Cost: one directory read and a few small file reads per sign-in whose token is not the
  owner's. Recommend the file.
- **`recover` removes token files of runs not held as `Running`.** Alternative: trust the end hooks alone. The hooks
  cover every normal end; the sweep covers a crash between an end and its file removal, which would otherwise leave a
  credential for a run that is over. Recommend keeping it.
- **`COLLIDE_RUN` is read inside `OwnerClient::connect_as` and `ensure_running_from_cli_kind`.** One place each, so
  every CLI command follows the rule. Hazard: a test process that has `COLLIDE_RUN` in its own environment (the suite
  run from inside a run) makes the in-process CLI tests take the run path. The same is true of who-is-asking today
  (`detached.rs` explains it). Alternative: pass the run id down from `main`. Not done: it touches every command.
- **The probe moved before the lock for every caller**, not only the CLI's: the shim's and `collide-daemon start`'s too.
  It changes nothing for them except that a daemon that answers no longer needs the lock file.
- **The refusal reads "the daemon is not running and did not start: the daemon is not answering, and a run's
  `collide` does not start it"** for `collide task`, because `task_daemon::start_daemon` adds its own front.
  Alternative: skip the front for this case. Recommend leaving it.
- **Plan text** (not edited; proposed). In 0.2, "The CLI's token", replace the last two sentences with: "From Stage 3e
  the daemon makes a token for each run when its phase starts and writes it in the run's folder as `token`, mode
  `0600`; it removes the file when the run ends or pauses. The run's `collide` (with `COLLIDE_RUN` set) reads that file
  and not the owner's, which the run's sandbox denies (Stage 3e, Stage 3f). A connection that signs in with a run's
  token is that run's agent, whatever its process tree says; a token of a run that ended is a wrong token. The token is
  in no environment variable, record, event, log or Queue item. Inside a run the CLI never starts a daemon." In the
  paragraph on the socket's per-client token, replace "Nothing hands a run's agent a token (0.3)" with "A run's agent
  has the token of its own run only", and "the CLI reads its token file as it does in a terminal" with "the CLI reads
  its run's token file".

### Changed tests that held the old rule

- `host/tests/stop_command.rs`: `a_daemon_the_cli_starts_from_inside_a_run_has_the_runs_variables_stripped` started a
  daemon from a run's `collide`, which the item forbids now. It is now
  `a_daemon_the_cli_starts_has_the_span_variables_stripped` (no `COLLIDE_RUN`; the strip of `COLLIDE_RUN` stays
  covered by the `launch` unit tests for both starts) and a new
  `a_run_that_finds_no_daemon_starts_none_for_its_stop`.
- `host/tests/daemon_follow_ups.rs` builds its `collide` command in one statement, so the
  `every_test_that_runs_the_collide_binary_clears_its_environment` scan sees its `env_clear`.

### Not done, by design

- No change to the sandbox profiles or the owner's token file's deny lists (`ts-0249-zx` unchanged).
- The real check (a contained run's agent running `collide task create`) is `ts-0259-tq`.
- A run's token is not rotated while its phase runs; a resumed phase makes a new one.
