---
id: ts-0417-gj
kind: task
status: active
title: "Choose which lines Tracks and the Queue show"
owners: []
links:
  - { type: blocked-by, to: ts-0405-fy }
---

## Goal

Build the Lines control (0.11; revision 22).

## Success criteria

- The selected line, all lines or a hand-picked set; the choice is kept.
- With two boards open and Tracks on one line, an item on the other still counts in the badge and in the hidden-items
  link, and `o` shows it without changing the control.

## Tests

- Reducer tests over two boards; one browser spec.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
