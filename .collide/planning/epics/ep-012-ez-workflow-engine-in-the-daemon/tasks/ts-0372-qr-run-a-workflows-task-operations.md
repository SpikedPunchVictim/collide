---
id: ts-0372-qr
kind: task
status: ready
title: "Run `on_start` and `on_end` through the source, and check `accepts`"
owners: []
links:
  - { type: blocked-by, to: ts-0361-yk }
  - { type: blocked-by, to: ts-0358-tu }
---

## Goal

Move tasks by category through the provider's `apply`, then `record`, for any workflow (0.4, 0.7).

## Success criteria

- `on_start` and `on_end` ops each fire `task.before_status`, and `on_end`'s `when:` reads `outcome`.
- A task the workflow does not accept is refused in the preview, naming the field or operation it lacks.
- A second launch of a task with a live run is refused, also when both start at once.
- A workflow that uses `task.*` is refused for several tasks.

## Tests

- Fixture workflows over the plan provider and a fake one with fewer operations.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
