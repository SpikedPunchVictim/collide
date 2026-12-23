---
id: ts-0351-ky
kind: task
status: ready
title: "Fire the four lifecycle points from the daemon"
owners: []
links:
  - { type: blocked-by, to: ts-0344-cc }
  - { type: blocked-by, to: ts-0350-aq }
---

## Goal

Run a pack's hooks at `run.before_start`, `workspace.after_create`, `run.after_end` and `workspace.before_remove`.
`HookExecutor` and `run_point_chain` are built and tested but have no caller (read in the code, 2026-12-23).

## Success criteria

- Each point runs its chain in order, contained, under a shim, with `config` on stdin and `COLLIDE_PACK_DATA` set. A
  refusal stops later handlers; a later handler sees an earlier one's outputs.
- A refusal at `run.before_start` stops the start and says why; at `workspace.before_remove` it keeps the worktree.
- `run.after_end` runs also after a run that failed while provisioning.
- A board with no pack hooks behaves as before.

## Tests

- Daemon tests with a fixture pack for each point, its refusal and its failure.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
