---
id: ts-0317-qn
kind: task
status: ready
title: "Stage 7 slice: hook executor, report lines, workspace hooks and record"
owners: []
links:
  - { type: blocked-by, to: ts-0316-hb }
---
## Goal

Build the minimum complete Stage 7 runtime needed by the workflow engine: shim-managed hook execution under Stage
3f containment, `collide report` / `ctx.report` spans & metrics, `workspace.after_create` / `workspace.before_remove`
hooks, per-invocation run/workspace state, and atomic `record` commits of touched files.

## Success criteria

- Hook executor runs pack hooks under `collide shim` + Stage 3f containment, passing pack `config` on stdin (never
  in env) and reading the structured result file (`ok`, `fail`, `refuse`, `unverified`, `pending`), with timeout
  tree-kill and survivor cleanup.
- `collide report` and `@collide/pack-sdk`'s `ctx.report` write validated JSONL report lines with `t`, nested span
  ids (`COLLIDE_REPORT_PARENT`), size/rate caps, and non-inheritable primary-metric descriptor enforcement.
- Lifecycle points `run.before_start`, `workspace.after_create`, `run.after_end`, and `workspace.before_remove` run
  in chain order with refusal short-circuiting and persisted run/workspace state.
- `record` serializes via the line lock, commits only the exact touched files, and refuses when the line root is off
  its expected ref.

## Tests

- Executor tests: timeout kills process tree, result file wins over exit code, config never leaks into env, daemon
  SIGKILL mid-hook leaves no surviving hook process.
- Report tests: span nesting, malformed/oversized line counting, inherited-descriptor child metric rejection.
- `record` tests: commits only touched task/record files leaving unrelated edits untouched; concurrent `record` calls
  serialize cleanly.

## Notes

- See `IMPLEMENTATION_PLAN.md` Stage 7 for full contracts and stub tags (`hooks: invocation`, `hooks: result file`,
  `cli: report`, `sdk: ctx.report`, `sdk: ctx.result`, `resolve: implementations`).
