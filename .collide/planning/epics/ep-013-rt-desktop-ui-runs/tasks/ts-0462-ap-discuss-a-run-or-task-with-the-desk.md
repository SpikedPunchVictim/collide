---
id: ts-0462-ap
kind: task
status: active
title: "Discuss a run or a task with the Desk"
owners: []
links:
  - { type: blocked-by, to: ts-0459-nj }
  - { type: blocked-by, to: ts-0388-ex }
---

## Goal

Build Discuss (0.11; note 20).

## Success criteria

- On a finished run it puts a line with the ids and the handoff note's path in the Desk's input; in a drawer, the
  task's id. It sends nothing and holds no task text.
- Discuss shows on a follow-up and an Optimize answer too.

## Tests

- The line builder with a hostile title; one browser spec that checks nothing was sent.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
- Dogfooded via `collide/review-agy` (`run-1798634455032-735`, `7b522210`), merged into local `main` and kept `active`. Verified: `cache_handoff::tests` 4/4, `claude_adapter` handoff tests 3/3, `names: ok`, `@collide/app` typecheck + `desk-discuss` 12/12, Playwright `fake-discuss.spec.ts` 4/4. c1 met and follow-up Discuss met; c2 awaits Optimize answers (`ts-0448-az`, `ts-0449-mg`) to wire `kind: 'optimize'`.
