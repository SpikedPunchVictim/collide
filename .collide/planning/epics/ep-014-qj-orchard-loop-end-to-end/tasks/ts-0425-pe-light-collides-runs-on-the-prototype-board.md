---
id: ts-0425-pe
kind: task
status: ready
title: "Light Collide's runs on the prototype board"
owners: []
links:
  - { type: blocked-by, to: ts-0421-nw }
---

## Goal

Append the prototype board's registry lines from a pack hook at `phase.before_start` and `phase.after_end`.

## Success criteria

- Each phase adds its start and end line to `<git common dir>/orchard-dev/agents.jsonl` in that board's format.
- Two runs at once never tear a line. A failed write does not fail the phase.

## Tests

- The hook over a temporary repo, with two writers.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 10: Orchard loop end-to-end.
- It moves onto an observer in Stage 12.
