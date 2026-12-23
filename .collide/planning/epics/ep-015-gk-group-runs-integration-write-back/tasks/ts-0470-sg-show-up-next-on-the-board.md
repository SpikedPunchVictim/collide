---
id: ts-0470-sg
kind: task
status: ready
title: "Show Up next on the board"
owners: []
links:
  - { type: blocked-by, to: ts-0469-gy }
  - { type: blocked-by, to: ts-0468-xa }
---

## Goal

Draw the list and let a person arrange it.

## Success criteria

- Add to Up next works from a selection, a view and an epic's panel. Entries can be reordered and removed until they
  start.
- A proposed entry is marked, and starts only once a person keeps it. Split makes one entry per task.
- The page says why the list is waiting.

## Tests

- Reducer tests; a browser spec for add, move and keep by mouse and by keyboard.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
