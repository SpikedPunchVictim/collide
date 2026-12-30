---
id: ts-0372-qr
kind: task
status: done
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
- Merged from `collide/review-agy` run `run-1798585421873-910` (`3ab3f345`, `build` Helium -> `r1a` Neon + `r1b` Helium ->
  2 Helium review rounds -> `acc` Helium; all 4 criteria `met`).
- Verified outside sandbox: `workflow_engine` 17/17, `quick_sequence` + `workflow_templates` 4/4, `claude_adapter --
  quick_run` 41/41, `names: ok`. Carry (`r2-H-1`, non-blocking): `args.status` branch in `check_task_accepts` does not
  consult `decl.args.properties.status.enum` (built-in workflows use `args.category`).
