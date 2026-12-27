---
id: ts-0407-vs
kind: task
status: done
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

### Built (2026-12-27)

- Added store migration 18 (`session_seen`) with `set_session_seen`, `session_seen`, and `all_session_seen` (last write wins) in `host/src/store.rs`.
- Added `run.seen_set`, `run.seen_get`, and the `run.seen_changed` notice in `core/src/owner/run.rs`, `core/src/owner.rs`, `core/src/schema.rs`, `host/src/event_hub.rs`, `host/src/daemon.rs`, and `app/src/owner/methods.ts`.
- Added pure seen-turn rules in `app/src/runs/seen.ts` (`isSessionUnseen`, `nextSeenWrite`, `markUnreadTurn`) with table tests in `app/test/seen.test.ts`.
- Tests: `session_seen_round_trips_and_last_write_wins` (`host/src/store.rs`), `two_clients_share_seen_turn_and_last_write_wins` (`host/tests/session_seen.rs`), and `app/test/seen.test.ts` all passed.
