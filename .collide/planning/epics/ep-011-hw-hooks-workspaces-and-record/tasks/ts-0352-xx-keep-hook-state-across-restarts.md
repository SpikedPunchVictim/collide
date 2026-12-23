---
id: ts-0352-xx
kind: task
status: ready
title: "Keep hook state in the store, and let `doctor` check it"
owners: []
links:
  - { type: blocked-by, to: ts-0351-ky }
---

## Goal

Make run state, workspace state and point state (0.5) durable.

## Success criteria

- Run state has one entry per invocation, keyed `pack/hook` with phase, round and fan-out instance. A reader gets the
  latest by default and every entry on request.
- Workspace state merges key by key: a `resume` output updates one key and leaves the others, and it survives a daemon
  restart.
- A hook killed mid-run leaves no entry. An output that fails its schema, or is over 64 KB, makes the hook `error`.
- `doctor` reports a state entry whose workspace is gone, and rewrites it when asked.

## Tests

- Store tests for each rule, with a restart between write and read.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
