---
id: ts-0503-cp
kind: task
status: done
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

### Built

- `host/src/app_actions.rs`: one row for each method of `app/src/owner/methods.ts`, with its command or why it has none.
  A test reads that file, so an action added to the app with no row fails.
- `collide runs` (list, `show`, `output`, `diff`, `wait`), `collide start <task>...` (a run for each), `collide queue`,
  `collide view` (the window's own tools) and `collide call <method> <json>` for every other action.
- `collide view` takes its token from `COLLIDE_UI_TOKEN` and never opens the keychain. A run's agent is refused.
- The answers only a person gives have no command, and `collide call` refuses them from any caller.

### Remaining

- The daemon takes a terminal for the person, so an agent outside a run could answer the Queue over the socket. The Desk
  must be a caller of its own that the daemon refuses: `ts-0459-nj`.
- `collide call` and `collide view` always print JSON; they take no `--json`.
