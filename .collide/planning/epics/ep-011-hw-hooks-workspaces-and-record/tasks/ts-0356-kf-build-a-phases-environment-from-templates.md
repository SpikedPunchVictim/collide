---
id: ts-0356-kf
kind: task
status: review
title: "Build a hook's and a phase's environment from validated templates"
owners: []
links:
  - { type: blocked-by, to: ts-0350-aq }
---

## Goal

Build the environment in the order of 0.5: the adapter's variables stripped, then `COLLIDE_*`, then role and phase
templates.

## Success criteria

- A phase's value wins over its role's.
- Templates take only template fields, `phase.dir` and a `model.name` that passes the pack's `requires.modelName`.
- The safe-token rule refuses `..`, a leading `-` and a leading `.`; a value that fails its provider's pattern is
  refused.

## Tests

- One test per rule, and one that shows the order.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
