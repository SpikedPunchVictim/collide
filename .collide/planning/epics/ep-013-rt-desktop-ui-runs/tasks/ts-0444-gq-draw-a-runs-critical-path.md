---
id: ts-0444-gq
kind: task
status: ready
title: "Draw a run's waterfall and critical path"
owners: []
links:
  - { type: blocked-by, to: ts-0442-er }
  - { type: blocked-by, to: ts-0357-rk }
---

## Goal

Show the run waterfall, its phase-graph critical path and where time goes.

## Success criteria

- The path matches hand-built fixtures with known answers, with a fan-out and a human wait among them.
- Waiting is drawn apart from active time, and reported spans nest under their phase, labelled reported.
- "Where time goes" sums to the run's wall clock.

## Tests

- The fixtures in Rust; the drawing in Vitest.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.
