---
id: ts-0288-te
kind: task
status: ready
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
