---
id: ts-0459-nj
kind: task
status: ready
title: "Keep one Desk session per board, on every page"
owners: []
links:
  - { type: blocked-by, to: ts-0458-qm }
  - { type: blocked-by, to: ts-0412-vj }
  - { type: blocked-by, to: ts-0456-yu }
---

## Goal

Build the Desk's session and pane (0.11; revision 24).

## Success criteria

- Its launch line has no `Edit`, `Write` or `NotebookEdit`, allows `Bash(collide:*)`, gets the scrub, and records the
  names stripped.
- It outlives the app and a daemon restart. Stopping every run leaves it running.
- The dock opens on it on every page, and Comms lists the same session pinned.

## Tests

- The launch line; both restarts and stop-all with the fake adapter; one browser spec.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
