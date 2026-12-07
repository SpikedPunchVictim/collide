---
id: ts-0288-te
kind: task
status: done
title: "Browser tests: stage the built-in packs fresh for each run"
owners: []
links:
  - { type: blocked-by, to: ts-0287-xf }
---

## Goal

After Stage 6d (owner, 2026-12-07). The browser specs read the built-in packs from the staged folder
`app/src-tauri/resources/builtin-packs` (gitignored), which `pnpm build:packs` writes and nothing in `pnpm test`
refreshes. CI stages them before its test step; a local run does not. Through Stage 6d every local run read a stale
copy, so `bridge-lens.spec.ts` could not show a real defect (the view menu did not scroll once the plan pack's views
had lines) until the last item staged the packs fresh (`ts-0287-xf`). Make the browser suite's global setup
(`app/browser/global-setup.ts`) stage the packs from the tree itself, so a local run and CI test the same packs.

## Success criteria

- `pnpm test` in `app/` (and `pnpm exec playwright test`) stages the built-in packs from the working tree before any
  spec runs, and every bridge spec's daemon reads that copy. With the default staged folder made stale on purpose (an
  old `pack.yaml` view description, say), a bridge spec that reads the fresh text passes.
- Two suites run at once on one machine (a builder's and the coordinator's) do not break each other's packs: each
  reads a copy of its own, or the shared copy is replaced whole (the script's staging and rename), never seen half
  written. Say which, with what was run to see it.
- A failed stage stops the suite with the script's own error, as the cargo and vite steps in `global-setup.ts` do.
- The teardown removes what the setup made, as it removes the two page folders.
- `pnpm build:packs` itself is unchanged for the app bundle and for CI.

## Tests

- A check that the bridge's daemon reads the setup's copy: a spec, or a unit test of what `global-setup.ts` passes on,
  that fails when the setup stages nothing.
- The full browser suite passes.

## Notes

- Measured 2026-12-07: `pnpm build:packs --out <dir>` takes 2.2 s on this machine, so the setup's cost is small.
- `host/src/pack_location.rs`: `COLLIDE_BUILTIN_PACKS` overrides the folder; without it the daemon walks up from its
  executable to `app/src-tauri/resources/builtin-packs`. `launchBridge` (`app/browser/support/bridge-host.ts`) starts
  the bridge with only `PATH`, so a temp copy needs the variable passed to the bridge and on to the daemon it starts;
  check how the daemon's environment is built before choosing. Restaging the default folder, as CI does, needs no
  plumbing but is shared by every suite on the machine and by the owner's dev app.
- Recommended: a copy of the suite's own (`--out` into a `mktemp` folder, passed by `COLLIDE_BUILTIN_PACKS`), if the
  variable reaches the daemon without loosening any test's cleared environment; otherwise the default folder.
- Tests never touch the real home, a real daemon or launchd.

### Built

- `app/browser/global-setup.ts`: after the cargo build it runs `pnpm build:packs --out <mkdtemp>/packs` from the
  repository root (`staging of the built-in packs`), and sets `COLLIDE_SUITE_PACKS` to that folder, as it sets
  `COLLIDE_BRIDGE_PAGE`. A failed stage throws the script's own error, as the cargo and vite steps do. The body is
  split into `stage` and a teardown that removes every folder made so far (the packs folder and the two page
  folders) with `removeTree`, because the script's output has no write bits. A failed stage or build removes what
  was made before it throws, so a failed run leaves nothing of the suite's own.
- `app/browser/support/bridge-host.ts`: `BridgeStart.packs` (optional) becomes `--packs <dir>` on the bridge's
  command line. `scripts/look.ts` does not set it and is unchanged: a look reads the shared folder as before.
- `app/browser/support/world.ts`: `Plan.packs` (optional) and `suitePacks()`. A world starts its bridge with
  `Plan.packs`, or the suite's folder, and keeps it for `restart`. With none staged, the world throws "the built-in
  packs were not staged: global setup did not run", as the fake-owner page does.
- `app/src-tauri/src/bin/collide-bridge/main.rs`: the optional `--packs` argument (`Args.packs`), and
  `parse_args_from`, which `parse_args` calls, so that a test can give it a list.
- `app/src-tauri/src/bin/collide-bridge/daemon.rs`: `ChildDaemon::new` takes `packs: Option<PathBuf>`; `command()`
  builds the daemon's command (`env_clear`, the four variables, and `COLLIDE_BUILTIN_PACKS` only when `--packs` was
  given). `spawn` uses it.
- No change to `scripts/build-packs.ts`, to CI, or to `host/`.

Tests:

- Rust, `daemon.rs`: `without_packs_the_daemon_gets_only_the_four_variables`,
  `with_packs_the_daemon_gets_the_bundle_variable_and_nothing_more`. `main.rs`: `packs_is_none_without_the_flag`,
  `packs_is_the_folder_the_flag_names`. Red at runtime: the second daemon test failed (`left: None`) with the `if let`
  that sets the variable disabled, and `packs_is_the_folder_the_flag_names` failed with the parser's `packs` fixed
  to `None`. The other two guard what must not change and pass before and after.
- `app/browser/bridge-packs.spec.ts`: `the setup staged the packs from the tree, and a world reads them` (the staged
  `plan/pack.yaml` is the tree's, it is not the shared folder, and the daemon of an ordinary world gives the plan
  pack's `waiting-on-me` view the tree's description) and `the folder a world names is the folder its daemon reads`
  (a copy of the suite's folder with that description changed to a text no other copy has, named by `Plan.packs`; the
  daemon gives that text). Red at runtime: with the setup's stage and its `COLLIDE_SUITE_PACKS` line removed, both
  fail ("global setup staged a folder of packs for the suite"; the copy step finds no folder). With the setup intact
  and `launchBridge` not passing `--packs`, the second fails (expected the marker text, received "In review, and
  waiting on you") and the first passes, since the shared folder was fresh.
- A failed stage, seen by passing `--out` no value: the suite stopped with "staging of the built-in packs failed" and
  the script's own `--out needs a directory`, and left no folder of its own in the temp folder.
- Two suites at once: two `playwright test browser/bridge-packs.spec.ts` runs started together, each staged and
  tore down its own copy; both passed and the temp folder held no `collide-suite-packs-` folder afterwards.

### Decisions for the owner

- **A copy of the suite's own, passed by `--packs`, not the default folder.** The bridge starts its daemon with
  `env_clear()` and four variables, so `COLLIDE_BUILTIN_PACKS` could not reach it from the bridge's environment
  (which is `PATH` alone). It takes a small Rust change: one optional bridge argument and one more variable for the
  daemon, only when the argument is given. Every test's cleared environment is the same as before without it, and the
  daemon test names the exact set. The alternative is to restage the default folder in the setup, as CI does. That
  needs no Rust, but two suites on a machine, or a suite and the dev app, would replace one folder under each other;
  the script's staging and rename keep a reader from seeing it half written, but not from seeing a different pack
  mid-suite. Recommend the copy.
- **Concurrency.** Each suite's copy has its own `.staging` folder (the script's is `<out>.staging`), so two
  stagings never touch each other's files. `build:packs` still runs `pnpm --filter @collide/pack-sdk build` first, and
  two runs build into the same `dist`. That is the script's own rule, unchanged, and the same for CI; the two runs
  above did not trip over it. It did trip once: a `pnpm test` started while `cargo nextest` was running failed in the
  setup with the script's own error (`packages/pack-sdk/dist` was gone, the plan pack's tests rebuild it); the rerun
  passed. The suite now stops with that error, as the item asks.
- **The new variable is `COLLIDE_SUITE_PACKS`, not `COLLIDE_BUILTIN_PACKS`,** so that it is not mistaken for the
  daemon's: nothing but the suite's own `World` reads it. A world with none staged fails at once, by name.
- **Cost.** About 2 s of the setup (the script's own number), and a folder of about the size of the bundle in the
  temp folder for the length of the run.
- Proposed plan text: none. The gate line in the coordinator's brief (`pnpm build:packs` before `pnpm test`) is no
  longer needed for the bridge specs; recommend leaving it, since it also stages the app bundle's folder.

### Not done, by design

- `scripts/look.ts` and `scripts/look-app.ts` still read the shared folder. A look is a person's, not a suite's, and
  the item scopes the change to the browser suite.
- CI is not changed. Its `pnpm build:packs` before the test step still stages the app bundle's copy; the browser
  suite no longer reads it.
