---
id: ts-0403-bm
kind: task
status: ready
title: "Read a run's tool calls with their times"
owners: []
links:
  - { type: blocked-by, to: ts-0402-zz }
---

## Goal

Serve a run's tool calls with start, end, phase, result and command from the store, for the time breakdown.

## Success criteria

- The answer can be cut by phase, tool, minimum duration and a clock window. A call that starts before the window
  counts, with only its time inside it.
- Wall-clock and summed time differ with parallel calls, and both are given.
- A run of 5,000 calls answers in under 200 ms, measured.

## Tests

- A fixture run with known answers for each filter.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
