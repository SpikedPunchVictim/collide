---
id: ts-0371-an
kind: task
status: ready
title: "Land a task whose work is merged outside Collide"
owners: []
links:
  - { type: blocked-by, to: ts-0370-hy }
---

## Goal

Support `landing: observed` and the landed rule (0.4; revision 22).

## Success criteria

- A merge, a rebase and a squash of a branch each land its task.
- A merged range that touches `protectedPaths` raises a Queue item.
- Work that never lands raises a Queue item rather than staying silent.

## Tests

- Real git repos for the three ways to merge, and one near miss that must not land.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
