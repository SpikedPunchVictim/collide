---
id: ep-007-mr
alias: milestone-b-slice
kind: epic
status: active
title: "Milestone B vertical slice: 3f → 7 → 8 → minimal 9a/9b on Collide's own tasks"
owners: []
links: []
---
## Goal

Aggressively prioritize a working end-to-end vertical slice of Stage 3f (whole-process containment), Stage 7
(hooks, workspaces and record), Stage 8 (workflow engine), and a minimal Stage 9a/9b (launch, Tracks, Queue review
and accept) so Collide runs real pack-defined workflows (`collide/quick` and `collide/review`) on its own tasks
before further Desk, planning UI, or secondary refinements.

## Success criteria

- Every item `ts-0316-hb` through `ts-0320-zv` is `done`.
- A real Collide task from `.collide/planning/` runs from Tasks launch through build, review, Queue accept, and
  `record` into the repository, with hooks and gates running inside Stage 3f's containment.
- At least 10 real Collide tasks have been dogfooded through this slice (`ts-0320-zv`) to ground the follow-on
  speed and UX epics (`ep-008-kt`, `ep-009-pm`, `ep-010-vc`).

## Notes

Owner decision (2026-12-14): prioritize this vertical slice ahead of non-essential UI polish, Desk (9e), and
later-stage features. Each item here represents the minimum complete vertical cut of its stage; remaining full-stage
details from `IMPLEMENTATION_PLAN.md` follow after real dogfooding.
