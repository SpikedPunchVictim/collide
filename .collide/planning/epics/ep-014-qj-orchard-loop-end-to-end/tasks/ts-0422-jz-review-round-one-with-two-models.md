---
id: ts-0422-jz
kind: task
status: ready
title: "Review round one with two models and a mutation sandbox"
owners: []
links:
  - { type: blocked-by, to: ts-0421-nw }
  - { type: blocked-by, to: ts-0364-sb }
---

## Goal

Run the first review as a fan-out with identical briefs.

## Success criteria

- Two models get the same brief, and only the strong reviewer gets a mutation sandbox, which is gone afterwards.
- Each report names the reviewer that ran.

## Tests

- The pack's test with fakes: two reports, one sandbox, one failing instance.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 10: Orchard loop end-to-end.
