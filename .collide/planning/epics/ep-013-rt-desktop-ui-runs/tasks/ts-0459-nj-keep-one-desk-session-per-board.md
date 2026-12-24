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

### Built (2026-12-23)

- `desk.open` (`host/src/desk.rs`) starts the board's session when none runs, and names the phase it runs as. Everything
  after that is the terminal every agent has: `run.take_over`, typing, resizing and detaching.
- The session is a phase named `desk-<board>`, `s1`, `s2` and on. It has no row among the runs and no run marker, so no
  stop finds it, and it does not count as a live run or keep the Mac awake.
- The daemon knows it by its shim. The list of Desks is held while the shim starts, and a restarted daemon fills it
  again before it takes a connection, so no call of the session is ever judged as a person's.
- A session that ended goes on with the same conversation the next time it is opened, when Claude kept one.
- The dock and Comms show it in its terminal. The chat drawn from its transcript, on the shared chat, comes with
  `ts-0411-kt`, which reads transcripts for every session.
- The Desk's button is not shown on Comms, which shows the same session.
- Not measured: the launch line with the real Claude. The tests use a script in its place.
