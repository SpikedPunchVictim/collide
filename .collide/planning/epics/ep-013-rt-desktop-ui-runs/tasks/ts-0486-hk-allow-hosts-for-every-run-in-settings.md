---
id: ts-0486-hk
kind: task
status: ready
title: "Allow hosts for every run in Settings"
owners: []
links: []
---

## Goal

Let a person allow a host, such as `registry.npmjs.org`, for all later runs from the app (owner, 2026-12-23, in the
first run of `ts-0320-zv`). The setting exists: `run.hosts` (`ts-0248-nz`) is kept in the person's own files, for one
board or for every board. Only `collide config set` and a text editor reach it, and nothing in the app names it.

## Success criteria

- Settings lists the hosts of `run.hosts`, each with where it applies (this board or every board), and adds and removes
  them. A name that is not a host, and a host that serves git, are refused with the reason.
- The list says that runs reach these hosts without asking, and that a change holds from the next phase on.
- The list is kept when Collide is closed and opened again.
- A host's card in the Queue still allows for the run or the phase only (0.11, "No key means always allow"), and links
  to this list.

## Tests

- View tests: hosts of both files, an empty list, an add, a remove and a refusal.
- A browser case that adds a host, reloads, and finds it.
- Host: a run started after `config.set` of `run.hosts` holds the host on its record.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b, and 0.7, "Run guardrail keys".
- `config.set` refuses to write a file that has a comment. Say so in the list, with the file's path.
- Also seen in that run: a new worktree has no installed packages, so the first `pnpm` command asks for the registry.
