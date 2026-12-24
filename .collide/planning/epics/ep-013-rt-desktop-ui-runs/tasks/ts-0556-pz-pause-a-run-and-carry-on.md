---
id: ts-0556-pz
kind: task
status: done
title: "Pause a run and carry on, with icon buttons"
owners: []
links:
  - { type: blocked-by, to: ts-0555-ot }
---

## Goal

A run has a pause and a stop button on the Overview, drawn as icons with tooltips (owner, 2026-12-23). Only stop exists.

## Success criteria

- Pause lets the current step end, then holds the run. It says "Paused by you", costs nothing while paused, and is not
  counted as waiting for you. Carry on goes on in the same session.
- A pause survives an app and a daemon restart.
- Both buttons have a name for screen readers, and a tooltip on hover and on keyboard focus. Stop asks once first.

## Tests

- Host: pause in a phase, between phases, twice, and over a restart; carry on.
- One browser case: the tooltips, pause, carry on, and stop's question.

## Notes

- No protocol method pauses a run, and the state `paused` has causes that a person's own pause must join. Design that
  first. Stop's icon can come before the pause.
- Drawn in `docs/mockups/board.html`: Overview, a run's header.

### Built (2026-12-24)

- `run.pause` and `run.resume`, for a person only. The pause is kept in the run's context (`pause_asked`), so a daemon
  that starts asks for it again. The turn is interrupted once no tool runs, and carrying on is `--resume` of the session.
- A run between two phases is held there, and carrying on starts the phase that was due.
- `PauseCause::Person` makes no Queue item, so the run is not counted as waiting. Its time counts as a wait of the person.
- A usage limit that comes while a pause is on its way counts as the person's pause: no timer resumes the run.
- `src/overview/RunControls.tsx` has the icons.
