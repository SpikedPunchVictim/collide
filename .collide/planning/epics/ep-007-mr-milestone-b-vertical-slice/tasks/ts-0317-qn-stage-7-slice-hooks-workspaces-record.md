---
id: ts-0317-qn
kind: task
status: done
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

### Built

- `core/src/resolve.rs`: implemented `resolve_implementations` (defaulting missing `workspace:` to
  `ImplementationRef::Builtin`, resolving `pack/name` against loaded manifests' `workspaces` and `integrations`),
  clearing stub `resolve: implementations`.
- `core/src/report.rs`: added `ReportCollector`, `ReportedSpan`, `ReportedMetric`, and `ReportSummary` with nested
  span tracking, `unclosed` marking, duplicate open-id counting, and R5 primary-metric isolation (`primary_metric()`
  ignores metrics from inherited descriptors).
- `host/src/hooks.rs`: implemented `hook_command`, `read_result` (capped read into `effective_result`),
  `HookExecutor::run` / `run_with_report` (spawning under `collide shim` + optional Stage 3f `ContainmentSpec`,
  delivering `config` solely on stdin, timeout escalation `SIGTERM -> grace -> SIGKILL`, declared output schema
  validation, and primary/inherited report collection), `HookStateStore` (key-by-key workspace merge + per-invocation
  run history), and `run_point_chain` (refusal short-circuiting + `state.point` forwarding), clearing stubs
  `hooks: invocation` and `hooks: result file`.
- `host/src/report_cli.rs`, `host/src/commands.rs`, `host/src/bin/collide.rs`: implemented `collide report
  span|metric|progress` with `<pid>-<counter>` span ids, `COLLIDE_REPORT_PARENT` nesting, and outside-Collide no-op,
  clearing stub `cli: report`.
- `host/src/record.rs`: implemented `LineLock` (`flock` on `<git-common-dir>/collide-line.lock`) and
  `record_touched` (ref verification + exact touched-files commit via `commit_files`).
- `packages/pack-sdk/src/context.ts`: implemented `createReport` (strips `COLLIDE_REPORT_OWN` from `process.env` so
  spawned children cannot inherit the primary metric channel) and `createResultWriter` (atomic write to
  `COLLIDE_RESULT`), clearing stubs `sdk: ctx.report` and `sdk: ctx.result`.
- `host/tests/stage7_hooks_record_report.rs`, `core/tests/outlines.rs`, `host/tests/command_tree.rs`,
  `packages/pack-sdk/test/{stubs,define-hook}.test.ts`: verified all Stage 7 tests and cleared all 6 Stage 7 stubs
  to 0 in `pnpm check`.
