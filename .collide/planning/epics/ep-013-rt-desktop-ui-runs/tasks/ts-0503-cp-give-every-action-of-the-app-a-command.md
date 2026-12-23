---
id: ts-0503-cp
kind: task
status: ready
title: "Give every action of the app a command"
owners: []
links: []
---

## Goal

Whatever a person can do in Collide, the `collide` command can do or ask for, so an agent can put the pieces together in
ways nobody planned (owner, 2026-12-23).

## Success criteria

- A table lists every action of the app with its command. An action with none fails a check, unless the table says why it
  has none, such as an answer only a person gives.
- The gaps the table finds are filled: at least the view on screen, waiting for a run to end or to need someone, a run's
  output and diff, and starting several tasks.
- Each command has `--json`, a stable exit code, and an error that says what to do. `collide guide` lists them, short
  enough to put in an agent's context.
- What only a person may do stays so: from an agent it is a confirmation in the Queue, or refused.

## Tests

- The check, with an action that has no command; each new command from the CLI, the Desk and a run's agent.

## Notes

- IMPLEMENTATION_PLAN.md: 0.2 (callers, person-only operations), 0.11. Runs cannot be read back by the CLI today:
  `collide run` starts, resumes and stops (read in the code, 2026-12-23).
