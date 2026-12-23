---
id: ts-0374-fm
kind: task
status: ready
title: "Fire the points for task files a run changed"
owners: []
links:
  - { type: blocked-by, to: ts-0373-fa }
---

## Goal

Compare a run's task files with the line at accept and fire the points for each change (run-diff points; S11).

## Success criteria

- A fake builder's `in_review` fires `task.before_status: review` before `run.before_integrate`, after the source's
  own `before_*` points.
- A refusing gate stops the fake `integrate`; the `after_*` points fire only after it succeeds.
- An item the diff adds or removes fires `before_op: create` or `delete` with `op: null` and `via: run`.

## Tests

- Against a fake ref-scoped provider. The real accept path is a Stage 9a item.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
