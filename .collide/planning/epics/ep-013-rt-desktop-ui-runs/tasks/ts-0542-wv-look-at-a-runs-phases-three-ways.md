---
id: ts-0542-wv
kind: task
status: done
title: "Look at a run's phases three ways on the Overview"
owners: []
links:
  - { type: blocked-by, to: ts-0540-ov }
---

## Goal

The Workflow tab of a run answers what happened, when, and with which tools, without leaving the page (owner,
2026-12-23).

## Success criteria

- A bar shows the run's phases by name. A person picks one phase or the whole run, and the pick holds over the views.
- Phases: each one's agent, time, cost, what it was told and what it handed on. What the daemon does not hold is left
  out, not guessed (`ts-0521-re` keeps more of it).
- Timeline: every tool call over time, with failures told apart by more than colour.
- Tool calls: the table Tracks has today, with its filters and its live output.
- It follows a live run, and a workflow with any phases draws with no change here.

## Tests

- A run of one phase, one with a repeated phase and a live one, in each view; a failed call; a phase with no record.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. Drawn in `docs/mockups/board.html`, Overview, Workflow. It moves the parts of
  `app/src/runs/`, and does not copy them.

### Built (2026-12-23)

- The Overview shows one view of the run at a time (`RunDetail`'s `onStep`): Phases, Timeline or Tool calls. The phase
  picked in the bar holds over them, and "Show the whole run" lets it go. Tracks still shows all of it at once.
- Phases with none picked lists each phase's state, model, time, cost and gate verdicts (`PhaseList`). A phase picked
  shows its commands, its report and the diff. What a phase was told is not held by the daemon, so it is left out.
- Timeline and Tool calls are the two halves of `Breakdown`, so a filter set in one holds in the other, and the
  timeline says so. A bar opens its call in the output, under Tool calls.
