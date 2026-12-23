---
id: ts-0466-nq
kind: task
status: ready
title: "Outline Milestone C against the real loop"
owners: []
links:
  - { type: blocked-by, to: ts-0428-ys }
---

## Goal

Check Stages 11 and 12 against what Stage 10 showed, before any of it is built (0.15).

## Success criteria

- The plan's two stages are corrected where the real loop differs, and each item of Stage 11 below is kept, changed or
  dropped with a reason.
- Protocol methods, store tables and states that Stage 11 needs are declared as outlines, with stubs counted by `pnpm
  check`.

## Tests

- The outlines compile, and the repo checks pass.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
- The items of Stage 11 were split on 2026-12-23, before Stage 10 ran: this one is their review.
