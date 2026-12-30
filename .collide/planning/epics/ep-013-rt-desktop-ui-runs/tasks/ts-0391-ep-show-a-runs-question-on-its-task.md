---
id: ts-0391-ep
kind: task
status: done
title: "Show a run's question first on its task"
owners: []
links:
  - { type: blocked-by, to: ts-0367-jn }
---

## Goal

Let a person see and answer a waiting question from the task (0.8; notes 40, 44 and 45).

## Success criteria

- The card says Needs you, and the drawer puts the question first, with what the agent offers and a box.
- An answer sent there resumes the run and clears its Queue item; two answers at once apply one.
- The drawer lists the task's questions with run, phase, time, answer and who answered. A permission prompt is never
  listed.

## Tests

- View and reducer tests; a daemon test for the answer from the drawer.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
- Dogfooded via `collide/review-agy` (`run-1798612538760-795`, `0a26abbf`); c1–c3 all met. Verified: `@collide/app` typecheck + `drawer-questions`/`loop-page`/`loop-view` 374/374, `run_questions` 2/2, 3/3 new `holds::` daemon tests, `names: ok`.
