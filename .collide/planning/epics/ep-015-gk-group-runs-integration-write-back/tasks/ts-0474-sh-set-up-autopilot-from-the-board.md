---
id: ts-0474-sh
kind: task
status: ready
title: "Set up Autopilot from the board"
owners: []
links:
  - { type: blocked-by, to: ts-0473-yj }
---

## Goal

Draw the switch and its settings under Up next.

## Success criteria

- The view, both caps, Every task, Groups, the mode of a new group and When a run asks you are set there, with the
  plan's defaults.
- Before it is turned on, it says how many tasks may start and the most it may spend today.
- Turning it off starts nothing and leaves live runs going, and says so.

## Tests

- View tests per setting; one browser spec from on to off.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
