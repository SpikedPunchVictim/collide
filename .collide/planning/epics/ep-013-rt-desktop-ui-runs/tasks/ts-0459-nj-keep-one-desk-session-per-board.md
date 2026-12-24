---
id: ts-0459-nj
kind: task
status: ready
title: "Keep one Desk session per board, on every page"
owners: []
links:
  - { type: blocked-by, to: ts-0458-qm }
  - { type: blocked-by, to: ts-0408-gp }
  - { type: blocked-by, to: ts-0545-ch }
---

## Goal

Build the Desk's session and pane (0.11; revision 24).

## Success criteria

- Its launch line has no `Edit`, `Write` or `NotebookEdit`, allows `Bash(collide:*)`, gets the scrub, and records the
  names stripped.
- It outlives the app and a daemon restart. Stopping every run leaves it running.
- A dock on every page opens on it, and Comms lists the same session pinned. It is one session wherever it is opened, and
  what is typed in one place shows in the others.

## Tests

- The launch line; both restarts and stop-all with the fake adapter; one browser spec.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
- Moved up to follow Tracks (owner, 2026-12-23): it waits only for what it runs on. `ts-0412-vj` later adds notes and pins
  to its dock, and `ts-0456-yu` settles resuming an accepted run's own session, which Discuss needs and this does not.
- The daemon knows the Desk as a caller once its process is in `Desks` (`host/src/auth.rs`, `ts-0458-qm`). Give the
  daemon's process tree that list (`with_desks`), add the process before it can connect, and add it again when a
  restarted daemon finds it running. Until then the daemon takes it for a person at a terminal, who may answer the
  Queue. Test both starts.
- Its chat is the shared one, `ts-0545-ch`. Do not build another.
