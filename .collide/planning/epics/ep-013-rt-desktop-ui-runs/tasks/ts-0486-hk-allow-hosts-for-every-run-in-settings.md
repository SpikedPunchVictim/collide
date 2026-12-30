---
id: ts-0486-hk
kind: task
status: done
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
- Below the list, "Sites runs have asked for" (owner, 2026-12-23): each host that a run on this board asked for and that
  is not on the list, with when it was last asked, by which task, and what the person answered. One press adds it, with
  no typing. Hosts that were denied are there too, so a person can change their mind.
- The asked-for hosts come from the decisions already recorded, so they include runs from before this was built. A host
  that serves git is shown with the reason it cannot be added.
- The list is kept when Collide is closed and opened again.
- A host's card on the Overview still allows for the run or the phase only (0.11, "No key means always allow"), and
  links
  to this list.

## Tests

- View tests: hosts of both files, an empty list, an add, a remove and a refusal.
- A browser case that adds an asked-for host with one press, reloads, and finds it.
- View tests: an asked-for host that was allowed, one denied, one already on the list (not shown) and a git host.
- Host: the asked-for hosts of a board are read from its runs' events, each once, with its latest answer.
- Host: a run started after `config.set` of `run.hosts` holds the host on its record.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b, and 0.7, "Run guardrail keys".
- Dogfooded via `collide/review-agy` (`run-1798626385901-419`, `161eb686`); c1–c6 all met. Verified: `asked_hosts` 2/2, `config_hosts` 1/1, `claude_adapter -- run_hosts` 15/15, `names: ok`, `@collide/app` typecheck + `hosts-settings`/`overview-model`/`loop-page` 216/216, live Chrome bridge check + daemon restart.
- `config.set` refuses to write a file that has a comment. Say so in the list, with the file's path.
- Also seen in that run: a new worktree has no installed packages, so the first `pnpm` command asks for the registry.
