---
id: ts-0408-gp
kind: task
status: done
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

### Built (2026-12-23)

- A shim holds the PTY and its ring; the daemon serves input, resize and detach, and the app draws it with xterm.
- Checked against the criteria by its tests: `host/tests/shim_link.rs` (replay once, resize, two views, a flood),
  `host/tests/desk.rs` (a daemon restart), `app/src-tauri/tests/terminals.rs` and `app/test/terminal.test.ts`.
- A run's agent is refused in the daemon (`refuse_agent`). Taking over a headless phase is `ts-0410-tx`.
