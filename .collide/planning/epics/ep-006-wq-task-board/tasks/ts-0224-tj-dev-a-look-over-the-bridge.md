---
id: ts-0224-tj
kind: task
status: done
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

- `pnpm look start` prints a URL that serves the page, and the page shows the Tasks page with the fixture board's 12
  tasks.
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

### Built

Both recommendations were taken (owner, 2026-11-28). No Rust changed.

- `pnpm look start|status|stop` (root `package.json`, script `look`) runs `scripts/look.ts` with `node`.
  - `start` checks the length and the built pieces, makes `<base>/look.XXXXXX` (`--base`, default `/tmp`, resolved with
    `realpath`), writes the marker `.collide-look`, fake Claude and its login shell, `models.yaml` and (for
    `--agent real`) the settings file, copies `fixtures/larder-board/` into `<root>/larder` as a git repository, starts
    the bridge detached with no `--parent`, opens the board with `board.open`, waits until `task.list` shows 12
    `plan:ts-` tasks, and prints `root:`, `page:` (with the token), `ui-tools:`, `board:` and `agent:`.
  - `status <root>` prints whether the bridge runs, its page, whether it answers and how many processes name the root.
  - `stop <root>` sends `POST /shutdown`, waits for every process that names the root (not the command's own
    ancestors, such as `pnpm`), checks that the daemon's socket is quiet, makes the tree writable and removes the
    root. It refuses a path that is relative, a link, not its own real path, or has no marker with the right text.
    If a process is left it removes nothing and names the processes.
- `scripts/look-lib.ts`: the plain parts. `MAX_SOCKET_PATH_BYTES` (103), `ASK_ID_MAX_BYTES`, `longestSocketPath`,
  `checkRootLength`, `parseArgs`, `settingsText`, `writeSettings`, `personHome`, `assertLookRoot`, `findOnPath`.
  - The longest socket path is `<root>/data/runs/ask-zzzzzzzz-999999/ask/shim/s`. The id is `ask-`, 8 stamp characters,
    `-` and a counter (`freshId` in `app/src/ask/controller.ts`). The margin is a six-digit counter.
- `app/browser/support/bridge-host.ts` (new, run by `node` and by Playwright): what `world.ts` and the look share.
  `writeFakeClaude`, `writeLoginShell` (the `PATH` is now single-quoted), `writeModels`, `initRepository`,
  `commitAll`, `boardFromTree`, `launchBridge` (the launcher; `parent: null` gives no `--parent` and its own process
  group), `parseStartLines`, `uiToolsPortIn`, `bridgeRpc`, `postShutdown`, `processesNaming`, `ancestorPids`,
  `socketAnswers`, `removeTree`, `waitFor`, `git`, and the binary paths.
- `app/browser/support/world.ts` imports all of that and re-exports what the specs import (`BRIDGE_EXE`, `COLLIDE_EXE`,
  `SOURCE_ROOT`, `git`, `processesNaming`, `waitFor`). No spec changed. `launchBridge` now uses `spawn` and waits for
  the launcher to exit, because `spawnSync` has no `detached` option.
- `app/browser/support/ask-recordings.ts` (new): the recordings `--recording` names, `lens` (default) and `filter`.
- `app/tsconfig.json` now includes `../scripts/look.ts`, so `pnpm typecheck` checks it.
- Tests.
  - `app/test/look.test.ts` (Vitest, 45 tests): the limit equals the Rust constant; the names in the socket path equal
    the host's; the margin covers an id the window makes (`createAsk` over `FakeOwner`); the longest path; the exact
    limit passes and one more byte is refused; the refusal names the path, its length and the limit; the settings text
    read from the written file (entry, budget, `env.HOME`, mode 0600, no comment, odd characters in `HOME`); `--agent
    fake` writes nothing; `--agent real` without an absolute `HOME` writes nothing; the arguments; `assertLookRoot`;
    `parseStartLines`; `findOnPath`; the fake login shell's `PATH`; the recordings name only fixture tasks.
    `--agent real` sets `HOME` to a temp folder, and no test runs `claude`.
  - `app/browser/look.spec.ts` (Playwright, 3 tests): start, the page and the bridge answer, the 12 titles show with
    the token, an ask over fake Claude draws the chip and the lens, `status`, `stop`, no process names the test's
    folder; a base that is too long is refused and nothing is made; `stop` refuses a folder with no marker.
- Red at runtime, before the code, against stubs of the new functions and a `look.ts` that only failed: 33 of the 43
  Vitest tests of the first version (all the refusals, the settings, the arguments, the marker, the start lines, the
  `PATH` search, the Rust-constant test) and all 3 Playwright tests. The ten that passed against the stubs are accept
  cases (a short root, a marked root, the defaults, a fake agent writing nothing). The login-shell test was red with the
  `PATH` unquoted and green after.
- Run by hand with fake Claude only: `look start`, `status`, `stop` on a base of my own; the bridge had its own process
  group and the launcher's parent was 1; `stop` left nothing. `--agent real` was not started.

### Decisions for the owner

- **One root is the daemon root and the `HOME`.** The bridge gives its daemon `HOME` and `COLLIDE_DAEMON_ROOT` both as
  its `--root`, so the settings file is `<root>/.config/collide/config.yaml`, not `home/.config/...` beside a `d/`
  folder as in `ts-0205-qh`'s dev-app checklist. The longest path is `<root>/data/runs/...`. Alternative: a `--home`
  argument on the bridge (Rust). Recommend: keep it; one root is simpler, and the checklist's layout is for the app.
- **The page is built to `<target>/bridge-page`**, with `--page <dir>` to name another (the Playwright test uses the
  global setup's). `look start` names the build command when `bridge.html` is not there. Alternative: `app/dist`, which
  holds the app's own page and no bridge entry, and which `pnpm --filter @collide/app build` empties. Recommend: keep.
- **Git uses the shared `git` helper** (`GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` are `/dev/null`) rather than an
  `empty` file in the root. Same effect; one way for the tests and the look.
- **The ask-id margin is a six-digit counter** (a million asks in one window), so a root may be 62 bytes at most.
  Alternative: four digits, 2 bytes more. Recommend: keep.
- **`--budget` is per ask**, as `--max-budget-usd` is, and has no ceiling. `--budget` needs `--agent real`, and
  `--recording` needs `--agent fake`. Alternative: a ceiling such as $1. Recommend: the cap the owner approves is the
  budget, and the agent states it.
- **`look stop` never kills.** A process still there after 60 s leaves the root and is named. Only a start that fails
  before the bridge prints its token ends the bridge with `SIGTERM`, and only if its command names the root.
- **`--agent real` takes the person's whole `PATH`** for the login shell (as the checklist's `shell` did), and refuses
  a start with no `claude` on it. Nothing runs `claude`.
- **Proposed plan text** (Stage 6b, Dev tools, first bullet), to replace "writes the settings": "A look's root is the
  bridge's root, its daemon's `HOME` and daemon root; the page is built to `target/bridge-page`, and a missing piece is
  named with the command that builds it."
- Review (2026-11-28): the recommendations above are taken. Checked in review: the look's 45 Vitest and 3 Playwright
  tests rerun green; `stop` removes only a marked root that is its own real path, after no process names it. The
  proposed Dev tools sentence goes in the next plan revision.

### Not done, by design

- `--app`, the dev app on a look's root, and the drive channel: `ts-0225-sz`.
- A real ask: `--agent real` is built and tested through its settings file only. The owner's look is `ts-0205-qh`.
- `cargo test --workspace`: no Rust changed. `cargo build`, `clippy` and `fmt` ran.
- More recordings than `lens` and `filter`, and a recording of a failed ask: add them when a look needs one.
