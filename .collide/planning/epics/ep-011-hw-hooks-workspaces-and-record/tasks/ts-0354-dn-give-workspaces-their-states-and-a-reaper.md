---
id: ts-0354-dn
kind: task
status: ready
title: "Give workspaces their kinds and states, `discard` and a reaper"
owners: []
links:
  - { type: blocked-by, to: ts-0353-vr }
---

## Goal

Track each workspace's kind and lifecycle state, and remove those no run needs (0.4).

## Success criteria

- A sandbox made for a phase is gone after `discard` (`git worktree list`).
- The reaper removes a workspace only when its task is done at the base ref and its work is on it; it never removes
  one with commits or changes not there.
- `workspace.resume` and `workspace.remove` are served, with the refusal's reason in words. Both are named in the
  protocol and answered "not served" today.
- A folder deleted by hand becomes `prunable`.

## Tests

- State table tests; the reaper over fixtures that must stay and one that must go.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
