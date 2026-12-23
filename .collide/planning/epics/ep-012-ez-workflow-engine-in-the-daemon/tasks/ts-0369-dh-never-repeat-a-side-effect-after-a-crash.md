---
id: ts-0369-dh
kind: task
status: ready
title: "Never repeat a side effect after a crash"
owners: []
links:
  - { type: blocked-by, to: ts-0361-yk }
---

## Goal

Write an intent before each side-effect step (`apply`, push, `integrate`) and an outcome after it, and check the world
on restart (0.5; R5). Accept and discard do this; workflow steps do not.

## Success criteria

- Killed between intent and outcome: a target that shows the merge is a success with no second merge; one that shows
  nothing runs the step again; one that cannot be checked is "outcome unknown" in the Queue. The same for `apply` and
  a push.
- A merge whose change is already at the target is a success.
- An ACP write sent just before a SIGKILL is not sent a second time by the new daemon (from `ts-0092`).

## Tests

- A kill at each step, with a fake target in each of the three states.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
