---
id: ts-0546-bw
kind: task
status: ready
title: "Move the border of a task or stage while an agent works on it"
owners: []
links:
  - { type: blocked-by, to: ts-0542-wv }
---

## Goal

Show at a glance where agents are working: a light goes round the border of a running task and of a running stage.

## Success criteria

- A task's card on the Tasks page, in the columns and in the graph, has the moving border while a run is working on it.
  So does the running stage in a run's Workflow views.
- On the Overview, the card of a run that is working has it too, and there it is slow: about nine seconds a turn.
- It is still when the run is paused, waits for an answer, may be stuck, or is over.
- An update to the page does not restart it, and every moving border keeps the same time.
- With reduced motion the border is a plain colour. State is still written in words.
- Many running tasks at once do not make scrolling or typing slow.

## Tests

- Unit tests for which state moves the border. Browser cases: a run that starts, asks, is answered and ends; reduced
  motion.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. Drawn in `docs/mockups/board.html` (`.atwork`). Asked for by the owner, 2026-12-23.
