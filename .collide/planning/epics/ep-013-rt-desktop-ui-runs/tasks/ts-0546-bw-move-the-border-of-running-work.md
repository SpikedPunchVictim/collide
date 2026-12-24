---
id: ts-0546-bw
kind: task
status: done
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

### Built (2026-12-23)

- `app/src/runs/working.ts` holds the rule: the run says it is running, nothing of it waits in the Queue, and its agent
  has written something in the last ten minutes. `.atwork` in `index.css` draws the light.
- It is on the task's card in the columns, the run order and the graph, on the running step of the Overview's bar and in
  its Phases view, and at nine seconds a turn on the Overview's row.
- `keepBordersInTime` starts every border at time 0 of the page's clock, so they turn together.
- An agent's output sends no event for the list of runs, so while a run goes on the list is read again every 30
  seconds. Without it a busy run would have looked stuck after ten minutes.
- A card with the light has a faint border of its own: the solid one of an active card hid it.
- Not measured: scrolling with very many running tasks at once.
