---
id: ts-0373-fa
kind: task
status: ready
title: "Fire the task points with the full change"
owners: []
links:
  - { type: blocked-by, to: ts-0372-qr }
  - { type: blocked-by, to: ts-0351-ky }
---

## Goal

Build `change` in full (0.5; S11) and the points that carry it.

## Success criteria

- `diff` is predicted at `before_*` and actual at `after_*`; `effects` and `effectOf` come from `apply`'s `items[]`.
- A call on several items fires per item with `change.batch`, and a refusal skips only that item.
- A workflow `resolve` fires `task.before_op: resolve`, then `task.before_status: done`, then the `after` points.
- A hook on a derived point runs only when both filters match. A `done` write with a required checklist item open is
  refused and names it. An `after_*` refusal fails its phase.
- `task.invalid` becomes a Queue item.

## Tests

- Point order recorded by a fixture hook; one test per criterion.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
