---
id: ts-0405-fy
kind: task
status: ready
title: "Draw live runs as phase tracks"
owners: []
links: []
---

## Goal

Replace the plain run list with phase tracks and their meters (0.11).

## Success criteria

- A track shows its phases in order with their state, round, time and spend, provisioning included, with progress from
  `progress` report lines.
- A phase opens to its activity digest, report and diff, with the transcript behind a toggle.
- Dependency and build folders are collapsed with counts; lock files always show.
- The task's drawer opens beside Tracks from a row.

## Tests

- Reducer tests over fake streams, a fan-out and a second round among them.

## Notes

- No longer after `ts-0361-yk` (owner, 2026-12-23, who wants Tracks sooner). Until the engine runs in the daemon, a run
  has its setup and one build phase: draw those, and test several phases and rounds with made-up runs.

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
