---
id: ts-0456-yu
alias: S12
kind: task
status: ready
title: "S12: resume a session from another folder (owner's OK)"
owners: []
links:
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Find out whether `claude --resume <id>` continues a session from the main checkout once its run's worktree is gone
(owner, 2026-11-18; $0.10 cap, haiku).

## Success criteria

- A spike record answers yes or no, measured, with the Claude Code version and the cost.
- The plan's 0.11 (Discuss on an accepted run) and Stage 9e say which way it is built: the run's own session, or the
  handoff note.

## Tests

- The script in the spike folder runs again and prints the result.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
- Runs only with the owner's OK at the time. It comes before the Desk.
