---
id: ts-0224-tj
kind: task
status: ready
title: "Dev: a look over the bridge, started and stopped by one command"
owners: []
links:
  - { type: blocked-by, to: ts-0204-ea }
---

## Goal

One command starts the app's page in a browser against a real daemon on a short temp root, with S6's fixture board
open. An agent or the owner can then look at it and drive it. One command stops it and removes everything it made.
An agent can then run a look's steps before the owner does, and catch a setup fault in minutes, not in the owner's
time. The owner's first try at `ts-0205-qh` found two faults: the shim socket was over macOS's limit under the system's
temp folder, and the app's start raced on a temp file (fixed in 815a1fc).

What exists.
- `collide-bridge` (`ts-0082-fp`, feature `test-bridge`): the shell's own code behind loopback HTTP, a daemon started
  as the app starts one, the UI-tools endpoint, and the `listening <port> <token>` and `ui-tools <port>` lines.
- `app/browser/support/world.ts`: how the browser tests build and start the bridge, the fake login shell, fake Claude
  on the daemon's `PATH`, a git board, and `stop()`.
- `fixtures/larder-board/` (`ts-0202-ab`): S6's fixture repo and its 12-task epic.
- `ts-0205-qh`'s checklist: the settings file, the shim socket limit, the Claude entry's budget and `HOME`.

What this adds.
- `pnpm look start [--agent fake|real] [--recording <name>]`: makes a root with `mktemp -d` under `/tmp`, and refuses
  to go on if the longest socket path, an ask's shim socket (`<root>/data/runs/<ask id>/ask/shim/s`), could pass
  `MAX_SOCKET_PATH_BYTES`. It copies the fixture board into a git repo there (`GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` set to empty files), writes the settings file under a temp `HOME`, starts the bridge detached,
  opens the board through the bridge, and prints the page's URL with its token, the UI-tools port, and the root.
- `--agent fake` (the default) puts fake Claude on the daemon's `PATH`, playing a named recording (a lens by default).
  `--agent real` uses the `claude` on the person's `PATH`. The Claude entry gets the real `HOME` in its `env` for the
  login, and a budget (`--budget`, default $0.05). The script prints that a real ask spends money. An agent uses
  `--agent real` only when the owner approved that run and its cap.
- `pnpm look status <root>` and `pnpm look stop <root>`: stop is `POST /shutdown`, then a wait for the bridge's
  processes to end. Then it removes the root by its exact path. The daemon's pack cache is read-only, so it is made
  writable first.
- A start that is missing a built piece says which one and the command that builds it. It builds nothing itself.

## Success criteria

- `pnpm look start` prints a URL that serves the page, and the page shows the Field with the fixture board's 12 tasks.
- With fake Claude, an ask from the page draws its chip.
- `pnpm look stop <root>` leaves no process whose command names the root, and the root is gone.
- A base folder long enough to push the shim socket past the limit is refused before anything is made, with the
  path, its length and the limit.
- No part of a look reads or writes the real `~/.config/collide`, the real daemon or the keychain. The one exception
  is that `--agent real` gives `claude` the real `HOME`.
- `pnpm test` passes.

## Tests

Write these first.
- A Node test that runs `look start --agent fake` with a temp base, fetches `/` with the token, reads the board list
  through the bridge, then runs `look stop` and checks that the root and the processes are gone.
- The length check: a long base is refused, and nothing is made.
- The settings file: the entry, the budget and the `env` for `--agent real`. This is read from the written file, and
  no `claude` is run.

## Notes

- IMPLEMENTATION_PLAN.md: revision 34 (dev looks, owner 2026-11-28); Stage 6b, Dev tools.
- **Decision for the item, with a recommendation: share with `world.ts`.** Recommend moving what both need (the fake
  shell, fake Claude, the git board, the start line parse, stop) into a module both import, so the tests and the look
  start a bridge one way. Alternative: copy it; two ways drift.
- **Decision for the item, with a recommendation: where the script lives.** Recommend `scripts/look.ts`, run with
  `node`, as `scripts/gen-ui-tools.ts` is, and a `look` script in the root `package.json`. Alternative: a shell script;
  the bridge's start line and the rpc calls are easier in TypeScript.
- Area: `scripts/`, `app/browser/support/`, `package.json`, `app/test/` or `scripts/` tests.
- Dependencies: none new.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. A test that
  starts the bridge does it on a temp root with fake agents, as the browser tests do. A test never stubs or bypasses
  a safety gate.
- Runs before `ts-0225-sz`, which adds `--app` to the same command, and before `ts-0205-qh`'s look resumes.
- Nothing here runs a real `claude` or spends money. `--agent real` is written and tested by its settings file only.
