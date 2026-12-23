---
id: ts-0483-zm
kind: task
status: ready
title: "Run Orchard's session workflow on a small group (owner)"
owners: []
links:
  - { type: blocked-by, to: ts-0470-sg }
  - { type: blocked-by, to: ts-0477-hs }
  - { type: blocked-by, to: ts-0380-tk }
  - { type: blocked-by, to: ts-0371-an }
---

## Goal

Check once, with the owner, that work a session lands itself is followed (0.4, 0.7; revision 22).

## Success criteria

- Its label passes `dev worktree new`'s check, its worktrees are attached with their tasks, its merges land them, and
  Up next moves on.
- The item says whether the lead's one label fits review records that name the reviewer that ran.

## Tests

- The record itself.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
- The owner's item: real models in the owner's repo, with a cap.
