---
id: ts-0472-vp
kind: task
status: ready
title: "Test a group together, and find the task that breaks it"
owners: []
links:
  - { type: blocked-by, to: ts-0471-hx }
---

## Goal

Build the mode `tested` with `groupTest` (revision 25).

## Success criteria

- Four fake tasks, one of which fails on the merged branch: the halving names it, its entry pauses with a Queue item
  naming the test run, and the other three land after one more passing run.
- A merge conflict on the group branch is a Queue item.
- The Group tasks… dialog shows each mode's test runs, reviews and landings, timed from the repo's last runs.

## Tests

- The halving over every position of one bad task, and two bad tasks.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
