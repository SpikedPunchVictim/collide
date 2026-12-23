---
id: ts-0408-gp
kind: task
status: ready
title: "Run a terminal through the shim, with replay"
owners: []
links: []
---

## Goal

Give the daemon interactive sessions: a PTY held by the shim, with input, resize, detach and replay (S2). The protocol
names `run.terminal_input`, `run.terminal_resize` and `run.detach`; none is served (read in the code, 2026-12-23).

## Success criteria

- Output reaches the app live; closing the view detaches; reopening replays the buffer in order, once.
- The session survives an app restart and a daemon restart.
- Two clients cannot type at once without both seeing it, and a run's agent cannot type into any session.

## Tests

- A fake terminal program under a real shim: replay, resize, both restarts, a flood of output.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
- The app draws it with xterm's DOM renderer. A PTY crate is a new dependency: name it and why.
