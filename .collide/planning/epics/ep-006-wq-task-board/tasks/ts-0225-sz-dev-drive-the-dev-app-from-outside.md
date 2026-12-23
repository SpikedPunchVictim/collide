---
id: ts-0225-sz
kind: task
status: done
title: "Dev: drive the dev app from outside (dev-drive)"
owners: []
links:
  - { type: blocked-by, to: ts-0224-tj }
---

## Goal

An agent can read and operate the real Tauri window of a dev build from a shell. It can see what is on screen, click,
type, press a key or a menu item, wait for a change, read the page's console, and take an image of the window. A look
in the real app can then be run by an agent before the owner's, including what only the app has: the window, the
menus, the shell's start, and the endpoint's port in the settings. On macOS the window is WebKit, which has no remote
debugging and no WebDriver, so the app carries its own channel, in dev builds only.

What exists.
- The UI-tools endpoint's listener (`app/src-tauri/src/endpoint.rs`) and the request guards (`app/src-tauri/src/
  http.rs`: loopback, `Host` and `Origin`, the token, the body cap).
- The `test-bridge` feature: a cargo feature that only a test build turns on.
- `pnpm look` (`ts-0224-tj`): a look's root, its fixture board and its settings.

What this adds.
- A cargo feature `dev-drive` on `collide-app`, off by default. With it, the app starts a loopback listener, and only
  when `COLLIDE_DAEMON_ROOT` is set: never against the person's own daemon. With the variable unset it logs why and
  starts nothing. It writes `{port, token}` to `<root>/run/drive.json`, mode `0600`, in the run folder that is
  `0700`.
- JSON-RPC 2.0 on `POST /rpc` with the token as a bearer header, behind the same guards as the endpoint. The methods:
  - `drive.snapshot`: the page's visible tree. Each node has a role, an accessible name, its text, value and state
    (disabled, checked, expanded, selected), a ref that stays stable until the node goes, and its box.
  - `drive.click`, `drive.type`, `drive.key` and `drive.wait_for`. Each targets a ref, a role and a name, a text, or a
    `data-testid`.
  - `drive.menu`: runs a menu item by its id. A native accelerator such as Cmd-Opt-Shift-S never reaches the page as a
    DOM key event.
  - `drive.screenshot`: an image of the window as PNG, written under the root, with the path returned.
  - `drive.console`: the page's console lines and errors since the last call.
  - `drive.reload`.
- The page's side is a small driver module, in the page only in a `dev-drive` build. The app hands each call to it
  through the webview and takes its answer back through the shell.
- `pnpm drive <method> [json]` (`scripts/drive.ts`): reads `drive.json` under `$COLLIDE_DAEMON_ROOT`, calls the method
  and prints the answer. `snapshot` prints a compact text tree.
- `pnpm look start --app`: runs the dev app (`pnpm tauri dev --features dev-drive`) on the look's root and settings,
  in place of the bridge. `look stop` ends it too.

## Success criteria

- In a `dev-drive` build on a look's root, `pnpm drive snapshot` shows the Tasks page and the fixture board's tasks.
  `drive.click` on Ask, then `drive.type` and `drive.key Enter` with fake Claude, draw the chip, and
  `drive.screenshot` writes an image that shows it. The reviewer runs this, since no builder launches the app.
- Without `COLLIDE_DAEMON_ROOT`, a `dev-drive` build starts no listener and writes no `drive.json`.
- A call without the token, with a foreign `Host` or `Origin`, or over the body cap is refused, as the endpoint's are.
- A build without the feature has no listener and no driver: the built page lacks the driver module's marker, and the
  app binary has no `drive.json` code.
- `collide-checks` fails when the bundle's build or any default feature turns on `dev-drive`.
- `pnpm test` and `cargo test --workspace` pass.

## Tests

Write these first.
- Rust: the listener's guards, the refusal without the root variable, the file's place and mode, and the JSON-RPC
  errors. Run over a fake page hop, with no window.
- Vitest: the page driver over rendered components. That covers the tree and its refs, a click and typing by role and
  name, `wait_for` and its timeout, and a target that matches nothing or more than one node.
- A browser spec through the bridge, which hosts the page driver behind a test hook: a snapshot, a click and the chip.
- `collide-checks`: the rule against `dev-drive` in a bundle or a default feature, red over a fixture that turns it
  on.

## Notes

- IMPLEMENTATION_PLAN.md: revision 34 (dev looks, owner 2026-11-28); Stage 6b, Dev tools; Risks, "The dev drive
  channel is a dev-only door".
- **The driver is a person's hands.** It can press what a person presses, the Queue's confirmations included. That is
  why it is dev-only, root-gated and never bundled. Agents drive only temp roots and fixture boards.
- **Decision for the item, with a recommendation: no `eval`.** Recommend fixed methods only: no method runs a script
  the caller sends. Alternative: an `eval` for debugging; a wider door than a look needs.
- **Decision for the item, with a recommendation: the screenshot.** Recommend WebKit's own snapshot of the webview
  (`WKWebView.takeSnapshot`, reached through Tauri's `with_webview`). It needs no system permission. It needs
  `objc2-web-kit` (with `objc2` and `block2`) as a direct, optional dependency under `dev-drive`. These are already
  in the lockfile through Tauri's webview, at the same versions, so nothing is downloaded. Alternative:
  `screencapture -l <window>`; it needs the Screen Recording permission, a system setting that is the owner's.
- **Decision for the item, with a recommendation: how the page answers.** Recommend the shell's own invoke channel,
  with a call id per request, and a timeout that answers the caller with a JSON-RPC error. Alternative: a second
  event stream; more parts.
- Area: `app/src-tauri/` (a new `drive.rs`, `lib.rs`, `Cargo.toml`), `app/src/` (a `dev/drive/` module and its build
  flag), `scripts/drive.ts`, `scripts/look.ts`, `crates/collide-checks/` (or wherever the checks live), tests.
- Dependencies: `objc2-web-kit`, `objc2` and `block2`, optional, macOS only, under `dev-drive`. They were named to the
  owner on 2026-11-28 and are already in the lockfile. Nothing else new.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. No test
  launches the Tauri app. A test never stubs or bypasses a safety gate.
- Runs after `ts-0224-tj` and before `ts-0205-qh`'s look resumes.
- Nothing here runs a real `claude` or spends money.

### Built

Rust, `app/src-tauri/`:
- `src/drive.rs` (compiled only with the feature `dev-drive`): `root_gate`, `write_drive_file`, `PageHop`, `Drive`
  with its method table (`spec_of`, `check_params`), `DriveServer` with `guard`. The guards are the UI-tools
  endpoint's, in its order, written again here (see Decisions). `src/drive/webview.rs`: `TauriWindow` (reload, quit,
  menu through `menu.rs`'s `on_menu_event`), `page_hop`, the command `drive_reply`, `start`. `src/drive/snapshot.rs`:
  `png_of_window`, WebKit's snapshot through `with_webview`, then `NSImage`, `NSBitmapImageRep`, PNG.
- `src/lib.rs`: the module, the setup call, `commands()` (adds `drive_reply` only with the feature), `window_gone`
  also fails the drive's waiting calls. `src/endpoint.rs`: `drain`, `refusal` and `write_answer` are `pub(crate)`.
- `build.rs`: `drive_reply` is in the app manifest only with the feature, and `capabilities-dev-drive/drive.json`
  (the `allow-drive-reply` grant) is read only then. A normal build removes the stale permission file.
- `Cargo.toml`: the feature, the macOS-only optional objc2 family at lockfile versions (no default features, the
  features each call needs), and the self dev-dependency `collide-app-with-drive` that turns the feature on for test
  builds. `Cargo.lock` changed only by those dependency edges. The normal `collide-app` binary holds none of
  `drive.json`, `dev-drive`, `collide:drive` or `drive_reply` (checked with `strings`).

Page, `app/`:
- `src/dev/drive/`: `types.ts` (the `El` and `Env` shapes), `roles.ts` (role, accessible name, state), `driver.ts`
  (`createDriver`: snapshot, click, type, key, wait_for, console; any other name fails), `dom.ts` (the page's `Env`),
  `console.ts` (`keepConsole`), `tauri.ts` (`connect`), `index.ts` (`startShellDrive`, `startBridgeDrive`,
  `DRIVE_MARKER`). The flag `__COLLIDE_DEV_DRIVE__` is set in `vite.config.ts` (`vite dev` with `COLLIDE_DEV_DRIVE=1`
  only), `vite.bridge.config.ts` (the variable at build) and `vite.fake.config.ts` (never). `main.tsx` and
  `bridge-main.tsx` import the driver dynamically behind it. `browser/global-setup.ts` sets the variable for the
  bridge page build only.

Scripts: `scripts/drive.ts` and `drive-lib.ts` (`pnpm drive`), `scripts/look-app.ts` and `look-app-lib.ts`,
`look.ts` and `look-lib.ts` (`--app`: start, status, stop). `checks/src/dev_drive.rs` (`pnpm check:drive-gate`, in
`all`). The check's name is `drive-gate` because the check itself must not be a file that names the feature.

Tests, by name, and what I saw red at runtime (a compile error does not count):
- Saw red, then green: all 24 in `app/src-tauri/tests/drive.rs` (22 failed and 2 passed against the stub: the stub
  returned `"skeleton"` errors); all 33 first in `app/test/drive-driver.test.tsx` (a stub driver that failed every
  call); the 15 of `checks/tests/dev_drive.rs` that seed a forbidden place (the 3 that expect a pass held, as they
  should against a check that finds nothing). The production-marker test `the app build has no driver, with the
  variable set or not` in `app/test/drive-build.test.ts` I saw red by setting the flag to true by hand in
  `vite.config.ts` (then put it back).
- Written with or after the code, never seen red: `drive-console.test.ts`, `drive-tauri.test.ts`,
  `drive-script.test.ts`, `look-app.test.ts`, the rest of `drive-build.test.ts`, the `look.test.ts` edits, the
  `real_tree.rs` test, and `app/browser/drive.spec.ts` (it failed first for real mismatches: the driver did not know
  `section` as `region`, and a click was refused because the Ask box still covered the button; both were fixed in the
  driver or the spec, not by loosening anything).

Checks, each run after my last edit:
- `cargo build --workspace --offline`: ok. `cargo clippy --workspace --all-targets --offline -- -D warnings`: ok.
  `cargo fmt --all --check`: ok.
- `cargo test --workspace --offline --no-fail-fast -- --test-threads=2`: everything passes but one test of the
  host crate, `shim::tests::a_stale_temp_file_from_a_dead_shim_is_replaced`, which also fails alone. I did not touch
  `host/`; the test expects the old fixed `exit.json.tmp` name, and the last change to `host/src/atomic_write.rs`
  (12fa083, unique temp names) is the likely cause. It is not this item's. A first run without `--no-fail-fast`
  stopped at two failures of mine, both fixed: `app/src-tauri/tests/security.rs` (the manifest and handler text now
  allow the feature's second command, and still pin the normal build to `rpc` alone) and `real_tree.rs` (a fixture
  in `look-app.test.ts` named a Claude key variable).
- `pnpm test`: the Vitest suites pass (app 1452 tests, rerun after my last edit, with `npx vitest run` in `app/`).
  The Playwright part of the first run, which overlapped the cargo run, had six timeouts (`boards`, `bridge-ask`
  x3, `bridge-lens`, `field-live`); those specs pass when run alone (`npx playwright test` on the four files: 14
  passed). The 250 other specs, including the new `drive.spec.ts`, passed in that run.
- `pnpm typecheck`, `pnpm --filter @collide/app build`, `pnpm build:packs --out <temp>/packs`, `pnpm check`
  (includes `drive-gate: ok`), `cargo clippy --workspace --all-targets --offline -- -D warnings`,
  `cargo fmt --all --check`: all ok, after my last edit. The built page holds no driver marker.

Could not run, and why. The first success criterion, a drive of the real window: it needs `pnpm tauri dev`, which I
was told not to run. So nothing I wrote has run inside the real WebKit window: the objc2 snapshot code builds only
on macOS and compiles (`cargo build -p collide-app --features dev-drive --offline`) but has never taken a picture; the
`drive_reply` command and its capability have never been called by a real page; `tauri dev` with the `--config`
override (below) has never started; `look start --app` and `look stop` have never run (the group record, the signal
checks and the daemon stop over the socket are written and their pure parts tested, not exercised). The Playwright
spec runs the same driver in Chrome over the bridge, which covers the DOM side, not the shell's side.

### Decisions for the owner

- **No `eval`, kept.** Alternative: a `drive.eval` for what the fixed methods miss. Recommend keeping the fixed list:
  a script runner would make the drive a general remote control of a window that holds the Queue's confirmations.
  A missing method is a small item.
- **`drive.quit` is mine.** The item lists nine methods; `look stop` needs a clean way to end the app, and a signal
  would skip the app's own shutdown. Alternative: only signals. Recommend keeping it.
- **`look start --app` passes `--config` to `tauri dev`.** `tauri.conf.json` has `frontendDist` and no `devUrl` or
  `beforeDevCommand`, so a plain `tauri dev` shows the built `app/dist`, which can never hold the driver (the flag
  is false in a build). The look gives the dev server on the command line (`devUrl` and `beforeDevCommand` for
  `pnpm exec vite` on a free port). Alternative: put them in `tauri.conf.json`, which changes every person's
  `tauri dev` and what `collide-checks` guards. Recommend the command line. The dev CSP already allows 127.0.0.1.
  Unverified: that Tauri treats the dev URL as a local page for the capability (the reviewer's first look shows it).
- **The self dev-dependency.** It makes `cargo test --workspace` and clippy's `--all-targets` build the module
  while a plain build never has it. It is named `collide-app-with-drive`, because under the plain name it broke
  `--features collide-app/test-bridge` (the browser tests' build). Alternatives: `required-features` on the test
  (silently skipped without the flag), or a separate crate. Recommend this, with the rule in `collide-checks`.
- **The guards are written again in `drive.rs`**, not moved into `host/`: the host's endpoint guards are tied to its
  types, and moving them touches an endpoint that has its own tests. Cost: two copies of about 40 lines. Alternative:
  extract a shared guard function in a later item. Recommend that later.
- **Flat param names:** `value` for `drive.type`, `testid` for the test id, `timeout_ms` for `wait_for`; the target is
  exactly one of `ref`, `role` (with `name`), `text`, `testid`. A name matches whole, ignoring case and space; a text
  matches as a part, on the innermost element. A click is refused when another element covers the target's centre.
- **Ready handshake.** The page answers with id 0 when its driver listens; the shell sends nothing before it and
  forgets it on a reload. Alternative: send and let the call time out. Recommend this, it gives the clear error
  (`-32022`, page gone).
- **The check is named `drive-gate`** (`pnpm check:drive-gate`), and `scripts/look*.ts` are not scanned for the
  feature name, since `look start --app` is where it is passed. The rule is lexical: the module may be named only
  within four lines under its `cfg`.
- **The app's environment** carries `CARGO_TARGET_DIR` when the person set it (not in the item's list), so the daemon
  the look checks for and the app cargo builds are in the same folder. Alternative: leave it out and fail if the
  person's target folder differs. Recommend this.
- Plan text to propose (not edited): in Stage 6b, Dev tools: "`dev-drive` is a cargo feature of `collide-app`, off by
  default, started only by `pnpm look start --app`; the drive's methods are fixed, never the agent's UI tools."
- Review (2026-11-28): the recommendations above are taken. The reviewer ran the first success criterion on the real
  window: `look start --app` built and started the dev app; `drive.snapshot`, `click`, `type`, `key` (Enter),
  `wait_for`, `screenshot` (WebKit's snapshot, a PNG of the window), `console`, `reload` and `menu` (an unknown id is
  refused; `start-with-defaults` reloads in defaults mode) all answered, and an ask over fake Claude drew its lens.
  `look stop` quit the app and left no process; the root was removed. Fixed in review: `look start --app` now opens the
  fixture board on the app's daemon (`board.open` over the owner connection) and reloads the window, as the bridge
  look opens its board, because the window's own way in is a native folder picker the drive cannot reach. The
  proposed Dev tools sentence goes in the next plan revision.

### Not done, by design

- A drive of the real window (first success criterion): the reviewer's, with `pnpm look start --app` (the first
  start builds `collide-app` and takes minutes).
- A shared guard in `host/` for the UI-tools endpoint and the drive: a later item.
- Drive methods for drag, scroll, hover and file pickers: none was asked; add by need.
- Linux and Windows screenshots: `png_of_window` says it needs macOS elsewhere. The rest of the drive is not macOS-only.
