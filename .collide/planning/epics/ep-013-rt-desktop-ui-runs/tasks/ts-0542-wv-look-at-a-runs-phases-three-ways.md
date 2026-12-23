---
id: ts-0542-wv
kind: task
status: ready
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
