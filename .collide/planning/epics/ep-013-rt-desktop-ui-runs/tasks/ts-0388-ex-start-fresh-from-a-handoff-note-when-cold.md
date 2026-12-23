---
id: ts-0388-ex
kind: task
status: ready
title: "Start a fresh session from a handoff note when the cache is cold"
owners: []
links: []
---

## Goal

Honour `on_cold: fresh` (0.3). `build_cold_handoff_note` is written and has no caller (`ts-0324-rn`; read in the code,
2026-12-23).

## Success criteria

- A phase with `on_cold: fresh` resumed after the cache expired starts a new session whose first prompt is the note,
  in the same worktree.
- Within the cache's time, or with `on_cold: resume`, the session is resumed.
- The run's record says which happened and why, and the usage of both sessions is counted.

## Tests

- A fake clock either side of the limit; the fake adapter records its first prompt.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
