---
id: ts-0485-sv
kind: task
status: done
title: "Start a run on a plan task, and warn only of blockers the task waits on"
owners: []
links: []
---

## Goal

Fix two faults that the first launch of the dogfood (`ts-0320-zv`) met in the real app on 2026-12-23. No agent started
and nothing was spent.

## Success criteria

- A run on a task of the board's plan starts, moves the task to active, review and done, and its accept merges.
- The launch dialog lists as open blockers only the tasks this one waits on.

## Tests

- A quick run on a plan task through the real `collide/plan` pack, from its start to its accept.
- The preflight check with a `blocked-by` link that comes in from another task.

## Notes

### Built (2026-12-23)

- **No run on a plan task could start:** `DaemonTaskOps::move_task` sent `setStatus` with no version, and `collide/plan`
  refuses that. It now reads the task first and sends the version it read.
- **Why no test saw it:** every test of a quick run used a scratch task, and neither the scratch source nor the fake
  provider needs a version. `host/tests/adapters/claude/plan_run.rs` uses the real pack, and failed with the message of
  the real launch before the fix.
- **False "Open blockers":** the dialog dropped the direction of each link, so the tasks that wait on this one were
  listed as its blockers.
