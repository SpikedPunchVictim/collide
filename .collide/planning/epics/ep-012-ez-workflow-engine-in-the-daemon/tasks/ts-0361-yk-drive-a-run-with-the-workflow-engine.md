---
id: ts-0361-yk
kind: task
status: ready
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
