---
id: ts-0241-so
kind: task
status: done
title: "Opening a board closes Settings"
owners: []
links: []
---

## Goal

In `ts-0223-mx` step 12 the owner opened the checkout as a board from the board menu while Settings was open. The
window kept showing Settings; the board's "Open a project" page (`FirstRunPage`, `app/src/firstrun/`) showed only
after they went back to the board. `Frame` (`app/src/frame/Frame.tsx`) keeps whether Settings is open in its own
state: a tab click closes it, but `look` in `App.tsx`, which opens a board, sets its tab and its first page, cannot.

## Success criteria

- Opening or switching to a board while Settings is open, by any way the board menu offers (a folder, a recent board,
  a new board), closes Settings and shows that board's page as it would from the board: "Open a project" for a new
  board, the Tasks page for one already set up.
- Settings opens and closes as now otherwise: its own back, the Settings button and a tab click.
- A board that fails to open leaves Settings as it was, with the failure shown where it is shown now.

## Tests

- App unit: with Settings open, a board is opened, and Settings is closed and the board's page shows; a failed open
  leaves Settings open.
- Browser, fake owner: open Settings, open a folder from the board menu, and "Open a project" shows without a tab
  click.

## Notes

- Found in the owner's dogfood (`ts-0223-mx`, 2026-12-01). No new dependency.

### Built

- `app/src/frame/Frame.tsx`: `Frame` no longer keeps whether Settings is open. It takes `settingsOpen` and
  `onSettingsOpen` props. A tab click or key, the Settings button and Settings' own back call `onSettingsOpen`.
- `app/src/App.tsx`: `Window` holds `settingsOpen` and passes it down. `onChooseBoard` (a recent board from the board
  menu) closes Settings. `look` now calls `lookAtFolder` with the window's setters.
- `app/src/frame/look.ts` (new): `lookAtFolder(owner, path, page)` is the old `look` body moved out of `App.tsx`. It
  reads `board.checks` and calls `page.leaveSettings()` only after the checks came, whether they pass or not. If the
  checks cannot be read it calls `page.refused` and leaves Settings as it was.
- Tests, in `app/test/frame.test.tsx` (`Settings (ts-0241-so)`): shows the page of the tab while the window says it
  is closed; shows the Settings page and no tab while open; marks the Settings button pressed while open.
- Tests, in `app/test/look-folder.test.ts` (new): leaves Settings once its checks have come; leaves Settings for a
  folder whose checks fail; keeps Settings while the checks are still being read; leaves Settings as it was when the
  daemon cannot read the checks; blank folder makes no call; looks at the folder without its blanks.
- Browser, in `app/browser/fake-shell.spec.ts`: a folder opened from the menu while Settings is open shows the
  first-run page with no tab click; a folder that is not a repository shows why on that page; a board chosen from the
  menu while Settings is open shows that board.
- Red at runtime before the change (the `Frame` ignoring the new props, and `lookAtFolder` stubbed to the old
  behavior): `shows the Settings page and no tab while the window says it is open`, `marks the Settings button pressed
  while it is open`, `leaves Settings once its checks have come`, `leaves Settings for a folder whose checks fail`,
  `keeps Settings while the checks are still being read`. The other new unit tests pin behavior the old code already
  had (the failed read, the blank folder, the trimmed folder, the closed page) and passed before.
- The three browser specs are written and typecheck. They were not run: Chrome is killed at launch on this machine
  (`kill EPERM`). The recent-board case has no unit test, as the app has no DOM library; the browser spec covers it.
- Checks: `cargo build`, `cargo clippy -D warnings` and `cargo fmt --check` pass (no Rust changed, so no nextest).
  `pnpm typecheck`, `pnpm --filter @collide/app build`, `pnpm build:packs` and `pnpm check` pass. The app's vitest run
  passes (1987). Playwright was not run. In `packs/plan`, four tests fail, none of them timeouts:
  `claims.test.ts` (spikes folder), `decision-log.test.ts` (own planning tree) and two in `provider.test.ts`
  (Collide's own items). They read the untracked `.collide/planning/spikes/out` and `.../spikes/work` folders, which
  have no spike id. Not touched by this item; they fail alone as well.

### Decisions for the owner

- State: lifted Settings' state from `Frame` to `Window` and passed it as props. The alternative was a `key` on
  `Frame` that changes on each board open, which remounts it and so closes Settings. That also resets anything else
  `Frame` holds and hides the intent. Lifting keeps `Frame` a function of its props, as its header says, and makes
  it testable. Recommend lifting.
- Testability: the app has no DOM library, so a stateful `Window` cannot be unit tested. `look` was moved into
  `look.ts` behind a small `LookPage` interface so the rule (close Settings once the checks came) is tested. The
  alternative was to leave `look` in `App.tsx` and cover it only in Chrome. Recommend the extraction.
- "A failed open leaves Settings as it was": a folder whose checks fail (not a repository) is not a failed open here.
  It shows the first-run page with its failed checks, as it would from the board, so Settings closes. Only checks
  that cannot be read at all leave Settings open. The cost: that failure is stored on the first-run page, which sits
  behind Settings, so it shows only when the person leaves Settings. The alternative is to close Settings when the
  look begins, so the failure shows at once. That breaks the third success criterion as written. Recommend the
  alternative if the owner prefers to see the failure; I followed the item.
- A board opened from the first-run page (`openFirst`, `makeRepo`) needs no change: that page is not visible
  while Settings is open.

### Not done, by design

- Nothing left for a later item. The board menu staying open after "Open folder" until a click elsewhere is as it was
  and is not part of this item.

Coordinator's review fix: Settings now closes once the look has any answer, an unreadable `board.checks` included. Kept
open, the daemon's words sat on the first-run page behind Settings, and the person saw nothing happen. This departs
from the third criterion as written, whose aim was that the failure is seen. `lookAtFolder` calls `leaveSettings`
after the try; the test "leaves Settings when the daemon cannot read the checks" was red before it. The browser specs
did not run here: the installed Chrome would not start (`kill EPERM` at launch).
