---
id: ts-0361-yk
kind: task
status: done
title: "Drive a run with the workflow engine instead of a fixed sequence"
owners: []
links: []
---

## Goal

Make the daemon run `collide/quick` through `core/src/engine.rs`. The engine is built and tested, but the daemon still
runs the fixed sequence of `host/src/file_run/quick_run.rs`, and nothing outside tests starts a run on the engine
(read in the code, 2026-12-23).

## Success criteria

- `run.preview` and `run.start` read the workflow from the board's snapshot, not from a table in the host.
- Each phase end goes to the engine, and the engine's answer starts the next phase, asks, or ends the run.
  `history[]`, `start_head`, `end_head`, round and outcome are stored.
- After a daemon restart mid-phase and between phases, the run goes on from the stored state.
- Every existing quick-run, pause, accept, re-prompt and discard test passes, and the fixed sequence is gone.

## Tests

- The existing suites first, unchanged; then a two-phase fixture workflow through the daemon, and the two restarts.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
- This is the first item of Stage 8: most others need it. Keep the behaviour the same; the review loop is the next
  items.

### Built (2026-12-23)

- A run reads its workflow from the board's packs and keeps it, so an edit during the run changes nothing. A pack in
  the repository has to be trusted first.
- When a phase ends, what it left is committed, its heads are kept, and `advance` of the engine says what follows. The
  next phase has a session of its own in the same worktree (`host/src/file_run/next_phase.rs`).
- One budget holds the run: a phase gets what the ones before it left, and an unknown cost ends the run for review.
- A phase may be entered 20 times. A later round is kept as `<phase>.<round>`.
- A restart in a phase and between two goes on, and a run can be stopped between two.

### Remaining

- A run goes to its review at the first phase the daemon cannot run yet, and the log says which: another role
  (`ts-0363-by`), `script` phases and decisions (`ts-0365-ce`), `human` phases (`ts-0367-jn`), fan-out (`ts-0364-sb`).
  So `collide/review` still does one build, with its self-check prompt.
- A phase's `prompt` name is not resolved: the next phase gets the task and is told its own name (`ts-0362-mp`).
- `on_start` and `on_end` are still written in the host (`ts-0372-qr`).
