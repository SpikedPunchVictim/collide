---
id: ts-0384-pb
kind: task
status: ready
title: "Pass both fixture packs end to end through the daemon"
owners: []
links:
  - { type: blocked-by, to: ts-0363-by }
  - { type: blocked-by, to: ts-0364-sb }
  - { type: blocked-by, to: ts-0366-zr }
  - { type: blocked-by, to: ts-0368-qu }
  - { type: blocked-by, to: ts-0370-hy }
---

## Goal

Pass Stage 8's acceptance through the daemon: the review-loop pack and the issue, PR and CI pack.

## Success criteria

- Build, brief, fan-out review, adjudicate, fix, a second review as round 2, and close, with the `on_start` and
  `on_end` operations recorded.
- A script opens a fake PR, a `wait` polls a fake CI until it passes, and a `human` phase takes a token.
- Every Stage 8 criterion in the plan names the test that holds it, in a table in this item.

## Tests

- The two end-to-end tests, each in under a minute.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
