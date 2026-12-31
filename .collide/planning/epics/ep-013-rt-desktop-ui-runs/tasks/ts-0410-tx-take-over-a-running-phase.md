---
id: ts-0410-tx
kind: task
status: done
title: "Take over a running phase in a terminal"
owners: []
links:
  - { type: blocked-by, to: ts-0409-wr }
---

## Goal

Let a person continue a headless phase by hand (0.11).

## Success criteria

- A running phase opens in a terminal in the same session. Closing it detaches; End take-over, or `claude` exiting,
  ends the phase and runs its gates.
- Quitting the app mid-way and relaunching returns to the same session with its output replayed.
- After `/clear`, a headless resume uses the new session id.
- The start says the terminal is outside Collide's whole-process profile.

## Tests

- Fake adapter for each step; real Claude opt-in. `run.take_over` and `run.end_take_over` are named, not served.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
- Merged from `run-1798712672501-616` (`fd8b8e85`, outcome `closed`, all 4 acceptance criteria `met`).
