---
id: ts-0409-wr
kind: task
status: ready
title: "Start an interactive session in a fresh worktree"
owners: []
links:
  - { type: blocked-by, to: ts-0408-gp }
  - { type: blocked-by, to: ts-0361-yk }
---

## Goal

Build New session (0.11): interactive Claude as a one-phase run on a new scratch task.

## Success criteria

- A terminal opens in a worktree under the repo's worktree root; exiting `claude` puts the diff into review.
- The launch holds `--strict-mcp-config` and no endpoint token unless the person adds one, gets the agent scrub, and
  records the names stripped.
- Claude's trust prompt is left to the person: Collide sends it no keys.

## Tests

- The launch line and the end of a session with a fake; real Claude is opt-in and needs the owner's cap.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
