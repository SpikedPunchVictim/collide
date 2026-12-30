---
id: ts-0448-az
kind: task
status: active
title: "Ask an agent how to save time on a step"
owners: []
links:
  - { type: blocked-by, to: ts-0404-rf }
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Build the Optimize… agent (0.11; notes 24, 27 and 28).

## Success criteria

- Its launch line holds no write tool and no Bash; the repo and the store of runs are unchanged after it.
- Its options come back in a checked shape with effort, saving, risk and sources; an answer that does not fit is shown
  as such.
- "No spend cap" and "No time limit" are off at each opening. With them on, the repo's budget still stops it.

## Tests

- A fake agent; the launch line; the budget stop.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.
- The shape of the options is this item's decision: write it here.
