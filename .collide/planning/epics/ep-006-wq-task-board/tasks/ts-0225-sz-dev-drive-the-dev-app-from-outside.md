---
id: ts-0225-sz
kind: task
status: ready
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

- In a `dev-drive` build on a look's root, `pnpm drive snapshot` shows the Field and the fixture board's tasks.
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
