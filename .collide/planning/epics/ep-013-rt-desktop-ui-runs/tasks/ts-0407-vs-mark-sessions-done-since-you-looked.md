---
id: ts-0407-vs
kind: task
status: ready
title: "Mark sessions that finished since you looked"
owners: []
links:
  - { type: blocked-by, to: ts-0402-zz }
---

## Goal

Build Done since you looked (revision 29).

## Success criteria

- A session that stops while the window is hidden or behind another app is marked. Showing its output clears the mark,
  and Mark unread brings it back.
- One that stops while on screen is never marked. A second window shows the same.
- The daemon keeps the seen turn, at most one write a turn, and the last write wins.

## Tests

- The rule as a table test; two clients on one daemon.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
- Moved up with `ts-0433-fz`, which waits for it (owner, 2026-12-23).
