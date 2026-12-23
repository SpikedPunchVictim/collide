---
id: ts-0404-rf
kind: task
status: ready
title: "Draw the tool-call time breakdown"
owners: []
links:
  - { type: blocked-by, to: ts-0403-bm }
---

## Goal

Show where a phase's time went (0.11, part K).

## Success criteria

- The table and the timeline filter by tool, minimum duration and window, and show the filter's CEL.
- A bar opens its call in the output pane; its tooltip gives call k of n and its result; a failed call is marked.
- A phase shows its own calls, and the rest of the row the whole run (notes 25 and 26).

## Tests

- View tests against the fixture of the reading item; one browser spec from bar to pane.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
