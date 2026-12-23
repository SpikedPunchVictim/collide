---
id: ts-0359-pv
kind: task
status: ready
title: "Prepare a new worktree with the repo's own tools"
owners: []
links:
  - { type: blocked-by, to: ts-0351-ky }
---

## Goal

Let a repo install and build the tools its worktrees need in a `workspace.after_create` hook, starting with Collide's
own (left by `ts-0150-dj`).

## Success criteria

- A committed pack in Collide's repo prepares a worktree so that `pnpm check` and a queued write both work in it.
- The preparation shows as provisioning, and its failure stops the run before the agent starts, with the command's
  last lines.
- The time it adds, warm and cold, is measured and written here.

## Tests

- A fixture pack whose hook makes a tool that a queued write then uses.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
- The board's private cache and the clone code of `ts-0335-wx` keep it cheap; do not change `host/src/reflink.rs`.
