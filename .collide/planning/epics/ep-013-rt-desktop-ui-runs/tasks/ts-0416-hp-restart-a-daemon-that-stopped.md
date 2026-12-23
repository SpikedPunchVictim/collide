---
id: ts-0416-hp
kind: task
status: ready
title: "Restart a daemon that stopped answering, and say what changed"
owners: []
links:
  - { type: blocked-by, to: ts-0415-he }
  - { type: blocked-by, to: ts-0381-mj }
---

## Goal

Let the app bring the daemon back, with 0.2's back-off.

## Success criteria

- With the window closed, a killed daemon is restarted and the run's next phase starts.
- A daemon that keeps failing is tried with growing waits, then the app says so and stops trying.
- After a start that found changes, one "While Collide was closed" notification opens a lens on the Tasks page that
  shows them and names what was removed.

## Tests

- The back-off with a fake clock; a real kill; the lens over a fixture of three changed and one removed.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
- Only a daemon the app started may be restarted.
