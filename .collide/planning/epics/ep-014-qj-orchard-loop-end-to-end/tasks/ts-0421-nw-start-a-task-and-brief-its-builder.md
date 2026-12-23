---
id: ts-0421-nw
kind: task
status: ready
title: "Start a task and brief its builder and reviewers"
owners: []
links:
  - { type: blocked-by, to: ts-0420-pq }
---

## Goal

Build the pack's start and brief phases.

## Success criteria

- `on_start` sets category `active` and records it on the base branch.
- The build brief carries the launched `review_budget` and tells the builder to pass `--run` to `iter timings
  --write`.
- A brief phase before each review round follows the pack's adversarial brief template.

## Tests

- The rendered briefs over a fixture task; the recorded commit's files.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 10: Orchard loop end-to-end.
