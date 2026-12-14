---
id: ts-0320-zv
kind: task
status: ready
title: "Owner dogfood: run 10 real Collide tasks through the Milestone B vertical slice"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

Dogfood Collide by running at least 10 real Collide build tasks from `.collide/planning/` end-to-end through the
Milestone B vertical slice (`3f → 7 → 8 → minimal 9a/9b`), measuring real wall-clock times, token/cache costs, and
Queue friction to guide prioritization of `ep-008-kt`, `ep-009-pm`, and `ep-010-vc`.

## Success criteria

- At least 10 real tasks launched from the desktop app have completed through `collide/quick` or `collide/review`
  and landed via Accept + `record`.
- Measured timings (worktree setup, build/check duration, phase TTFT, review loop rounds, total wall clock) and
  token/cache breakdowns are recorded in a spike or notes ledger.
- Follow-on optimization and UX tasks in `ep-008-kt`, `ep-009-pm`, and `ep-010-vc` are re-ranked based on the
  measured bottlenecks.

## Tests

- Owner dogfood ledger with recorded measurements and pass/fail observations for each run.

## Notes

- Owner-run checkpoint before expanding into full Stage 9c–9e, Stage 10, or Stage 11.
