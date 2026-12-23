---
id: ts-0454-br
kind: task
status: ready
title: "Check the paths an agent asks Collide to use"
owners: []
links:
  - { type: blocked-by, to: ts-0451-xe }
---

## Goal

Decide a file request by its real path, for an agent whose file tools Collide answers.

## Success criteria

- A symlink out of the worktree, `..` after resolution, `~/.SSH` on a case-insensitive volume and a new file under a
  symlinked folder are refused.
- The deny list wins over the roots.
- The path that was checked is the one opened.

## Tests

- One test per case on a real volume, and one that swaps a folder for a symlink between check and use.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3g: The policy engine for other agents.
