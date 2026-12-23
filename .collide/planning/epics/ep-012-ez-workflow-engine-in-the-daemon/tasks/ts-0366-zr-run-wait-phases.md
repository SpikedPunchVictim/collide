---
id: ts-0366-zr
kind: task
status: ready
title: "Run `wait` phases that poll and time out"
owners: []
links:
  - { type: blocked-by, to: ts-0365-ce }
---

## Goal

Poll a `wait` phase's hook at its `interval:` until it passes, fails or reaches `timeout:`.

## Success criteria

- A hook that answers `pending` three times leaves one run-state entry and is polled at its interval, or at its
  `retryAfter`.
- A check that never finishes times out, and the time counts as waiting, not active.
- A wait goes on after a daemon restart with its first start time.

## Tests

- A fake clock for the interval and the timeout; the restart.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
