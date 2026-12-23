---
id: ts-0400-tc
kind: task
status: ready
title: "Port the launch and review scenarios to browser specs"
owners: []
links:
  - { type: blocked-by, to: ts-0386-cm }
  - { type: blocked-by, to: ts-0389-zu }
  - { type: blocked-by, to: ts-0390-zc }
  - { type: blocked-by, to: ts-0393-nn }
  - { type: blocked-by, to: ts-0396-da }
---

## Goal

Hold Stage 9a with S6's scenarios in the real app over the fake adapter.

## Success criteria

- Scenario 4, and the single-task versions of 3 and 5, pass as browser specs on the real daemon.
- The app quits and relaunches mid-run, and shows the run as it was.
- Every Stage 9a criterion in the plan names its test, in a table in this item. No hard-coded launch or accept path of
  Stage 3c is left.

## Tests

- These specs are the tests; none waits on a fixed delay.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
