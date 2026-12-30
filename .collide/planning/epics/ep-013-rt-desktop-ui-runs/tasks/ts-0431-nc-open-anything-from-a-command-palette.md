---
id: ts-0431-nc
kind: task
status: done
title: "Open anything from a command palette, and read the daemon's log"
owners: []
links:
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Add the command palette over Stage 6a's named actions, and make the daemon's log viewable.

## Success criteria

- The palette lists every named action with its shortcut, finds tasks and runs by id and title, and does nothing the
  page's own button would refuse.
- The log view shows the last lines, follows new ones, and hides nothing it left out.
- The log view shows no secret-shaped value.

## Tests

- A test that fails when a named action is missing from the palette; browser specs for both.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
- Dogfooded via `collide/review-agy` (`run-1798621016788-636`, `5303c64f`); c1–c2 met, c3 fixed post-merge (`pem_state_before` in `host/src/log_cap.rs` carries PEM state across tail truncation and follow polls). Verified: `log_cap` 14/14 (incl. 2 new PEM boundary tests), `daemon_log` 1/1, `names: ok`, `@collide/app` typecheck + `palette`/`daemon-log` 10/10, Playwright `fake-palette-and-log.spec.ts` 9/9.
