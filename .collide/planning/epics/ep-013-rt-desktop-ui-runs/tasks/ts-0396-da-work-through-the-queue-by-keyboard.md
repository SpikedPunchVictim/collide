---
id: ts-0396-da
kind: task
status: ready
title: "Work through the Queue by keyboard"
owners: []
links:
  - { type: blocked-by, to: ts-0393-nn }
---

## Goal

Let a person clear the Queue without the mouse (0.11).

## Success criteria

- Move, open, answer, `r` for Allow for this run and `i` for context work, are listed in the shortcuts, and do nothing
  while a text box has the focus.
- No key accepts or discards a run in one press.
- After an answer the focus goes to the next item.

## Tests

- Reducer tests, and one browser spec that clears three items by keys alone.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
