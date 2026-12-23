---
id: ts-0427-xy
kind: task
status: ready
title: "Test the whole pack with fakes"
owners: []
links:
  - { type: blocked-by, to: ts-0424-ef }
  - { type: blocked-by, to: ts-0425-pe }
  - { type: blocked-by, to: ts-0426-qd }
---

## Goal

Make the pack's own `pack test` run its loop end to end with fakes.

## Success criteria

- A task goes from `ready` to `in_review` through two rounds, with every record commit checked.
- It runs in Collide's local gates and in under a minute.
- The stop path and the adopted chain are covered.

## Tests

- This is the test.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 10: Orchard loop end-to-end.
