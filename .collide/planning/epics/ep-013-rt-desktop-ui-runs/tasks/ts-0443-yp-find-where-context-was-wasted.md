---
id: ts-0443-yp
kind: task
status: active
title: "Find where a phase's context was wasted"
owners: []
links:
  - { type: blocked-by, to: ts-0442-er }
---

## Goal

Show context per phase with the seven detectors of 0.13.

## Success criteria

- Start weight, peak, compactions and cold returns show per phase.
- Each detector has a fixture it fires on and one it does not, and says what it would save and how that was worked
  out.

## Tests

- Two fixtures per detector.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.
