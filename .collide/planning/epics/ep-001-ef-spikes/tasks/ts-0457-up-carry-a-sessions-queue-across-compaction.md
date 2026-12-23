---
id: ts-0457-up
alias: S13
kind: task
status: ready
title: "S13: carry a session's queue across compaction (owner's OK)"
owners: []
links:
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Find out whether a `SessionStart` hook with the `compact` matcher, set in an interactive session's launch settings,
puts its output into the context (owner, 2026-11-29; $0.10 cap, haiku).

## Success criteria

- A spike record answers it for `/compact`, for an automatic compaction and for `/clear`, each measured or marked
  unmeasured, with the version and the cost.
- The plan's 0.11 and Stage 9e say which way the queue is shown to the agent: the hook, or `collide queue list`.

## Tests

- The script in the spike folder runs again and prints the result.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
- Runs only with the owner's OK at the time.
