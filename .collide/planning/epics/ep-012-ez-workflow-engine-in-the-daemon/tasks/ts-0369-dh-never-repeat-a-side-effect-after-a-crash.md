---
id: ts-0369-dh
kind: task
status: done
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
- Merged from dogfood run `run-1798507307593-91` (`24bfb7fb`, 5 commits, review r1 fixed `r1-A-1` `setStatus` by
  category, `r1-A-2` return `on_start` results, `r1-A-3` only count writes journaled after a rebuild).
- Verified outside sandbox: `steps` + `workflow_engine` + `collide_pack` 25/25, `agent_feed` lib tests passed,
  `shim_link` 12/12, `names: ok`. Carry: `Engine` still has no host caller / `StepLog` impl or Queue item wiring for
  `StepRun::OutcomeUnknown`, and no workflow push/integrate step exists yet (covered by `ts-0370-hy`).
