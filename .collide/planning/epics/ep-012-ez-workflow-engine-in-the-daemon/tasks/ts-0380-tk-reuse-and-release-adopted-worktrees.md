---
id: ts-0380-tk
kind: task
status: ready
title: "Reuse and release adopted worktrees"
owners: []
links:
  - { type: blocked-by, to: ts-0379-wt }
---

## Goal

Carry an adopted worktree through later runs to its end.

## Success criteria

- A second run of the task starts its builder there without `create`, and a `readOnly` reviewer too.
- The reaper leaves it once the task is done at base. A run that ends with work in it that is not on the line raises a
  Queue item, and `release` runs only when a person chooses it.
- `cleanup` of its lanes runs. A new worktree under the free-space floor pauses the run with `paused: disk`.

## Tests

- One test per criterion; none may delete unmerged work.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
