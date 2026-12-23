---
id: ts-0353-vr
kind: task
status: ready
title: "Let a pack create, resume and remove a run's workspace"
owners: []
links:
  - { type: blocked-by, to: ts-0351-ky }
  - { type: blocked-by, to: ts-0352-xx }
---

## Goal

Resolve a workflow's workspace implementation by name and call it for `create`, `resume`, `remove` and `cleanup`, with
the built-in `git worktree add` as the fallback (0.4).

## Success criteria

- A fixture workflow that names an implementation runs in the workspace its `create` hook made; one that names none
  runs in a built-in workspace.
- Workspace names include `run.slug`. A hook's answer outside the allowed roots is refused.
- `create`'s outputs reach `cleanup` after a timed-out run, with no rediscovery.
- A failed `create` can be resumed, and ends `ready`.

## Tests

- Resolution per workflow; create, fail, resume, remove with a fixture pack.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
- `resolve_implementations` exists. Decide whether the built-in one uses `host/src/workspace_pool.rs`, which has no
  caller, or say in the item why not.
