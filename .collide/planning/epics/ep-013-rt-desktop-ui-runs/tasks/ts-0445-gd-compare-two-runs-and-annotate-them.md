---
id: ts-0445-gd
kind: task
status: ready
title: "Compare two finished runs, and annotate them"
owners: []
links:
  - { type: blocked-by, to: ts-0443-yp }
  - { type: blocked-by, to: ts-0444-gq }
---

## Goal

Put two runs side by side and let a person note what they see.

## Success criteria

- Each figure shows both values and the difference, and says when the two runs differ in workflow, model or base.
- An annotation is kept in the store with its author and time, on a run or a phase.
- No verdict is given on one run a side.

## Tests

- View tests, a run against itself among them.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.
