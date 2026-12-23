---
id: ts-0287-xf
kind: task
status: done
title: "Browser: the task flow through the bridge"
owners: []
links:
  - { type: blocked-by, to: ts-0286-mn }
---

## Goal

Stage 6d, Tests ("a browser spec through the bridge for the chip, the decisions list and the drawer's path"): one
browser spec that runs the board parts of this stage against a real daemon and the real plan pack, over a fixture board
of files on disk, with no fake owner and no agent. The earlier items each have a fake-owner spec for their part; this
one checks that the pack's real fields and links reach the page. Bridge specs are the `app/browser/bridge-*.spec.ts`
files (see `bridge-lens.spec.ts`: `start`, `fill`, `openBoard` in `app/browser/support/octo-board.ts`, `startWorld` and
`openPage` in `support/fixtures.ts`).

## Success criteria

- A new `app/browser/bridge-flow.spec.ts`, with a fixture board written by the spec (the plan pack's own files under a
  temp board, ids made up and not those of this repo's items), holding: a review task that waits on a person, with
  `clears`; a done task that carries an open task; a done task with a `### Not done` heading and a bullet and no
  `carries` link; a done task with `### Not done, by design`; a task with two questions linked (one open with options
  and a recommended one, one answered, one superseded by another); and three tasks linked in a chain, so that one opens
  from another through link rows.
- The spec checks, in the real window: the "Waiting on you: <clears>" chip on the review card and none on a card in
  `active`; "Carries 1 open"; the warning chip on the first done task and none on the "by design" one; the decisions
  list newest first with the superseded one struck through and the open one's recommended option first; the drawer's
  path: open a task from a link row twice, go back through a crumb and through ⌘[, a card click starts a new path, and
  closing ends it.
- Then the spec writes through the real daemon (the page's own ops, or the CLI) one change of each of: a move out of
  `done` with a reason, the wait cleared by moving the task out of review, and the carried task done. The page shows
  Reopened, no wait chip, and no "Carries" chip, without a reload (the Tasks page's live read).
- The spec passes with no network, no real `claude` and no keychain, as its neighbours do, and it takes no more than a
  neighbour's budget (`WITHIN`, the project's timeouts).
- If a chip, a list or the path does not fit, the spec reports which item's part failed, in its failure text.

## Tests

This item is the test. Write the fixture and the spec first, run it against the earlier items' code, and fix only the
spec, or open an item for a real defect (the coordinator decides). The local gates run it (`pnpm test` in `app/`).

- Check that it fails when `fields.waiting` is removed from the fixture (a spec that cannot fail is no test).

## Notes

- Plan: Stage 6d Tests; criteria 5 to 7 and 10. Area: `app/browser/` only (and `support/` if a helper is needed).
- Depends on every board item (`ts-0280-sf` to `ts-0284-xk`) and on the pack items (`ts-0270-ds` to `ts-0277-fc`).
- Look and drive tools (`pnpm look`, `pnpm drive`) are the coordinator's for the owner's check; this spec is not one.
- Do not copy the mock's demo ids (`ts-0186-wp` to `ts-0196-ro`, `qu-0013-tk` to `qu-0017-cl`): real items with those
  numbers are other tasks.

### Built

- `app/browser/bridge-flow.spec.ts` (new; no helper added to `support/`). It writes a made-up plan board (epic
  `ep-007-fx`, tasks `ts-7101-aa` to `ts-7110-jj`, questions `qu-7201-aa` to `qu-7203-cc`) into the world's repository,
  commits it, opens it as a board through the owner protocol, and opens the page on the real daemon and the staged
  built-in plan pack. No fake owner, no agent, no network, no keychain.
- Two tests. Each check runs inside `part(item, what, run)`, which rethrows with the item id first, for example
  "ts-0280-sf, the wait chip is on the review card and not on an active one".
  - "the chips, the decisions list and the drawer path show what the plan pack wrote": the wait chip
    ("Waiting on you: <clears>", warning tone, title) on the review card and none on the `active` card that keeps an old
    wait (`ts-0280-sf`); "Carries 1 open", "1 not done, not carried", none on the "by design" task (`ts-0280-sf`);
    decisions newest first, "(Recommended)" option first, "Replaces", "Chose", "Superseded by", and the superseded title
    struck through (`ts-0282-ba`); the path: two link-row opens, a crumb back, the back key, a card click starting a new
    path, Escape ending it (`ts-0284-xk`).
  - "three changes through the daemon show on the page with no reload": `task.apply` `setStatus` (version from
    `task.get`) moves the review task to `active` (wait chip gone, `ts-0275-yq`), moves the "by design" done task to
    `ready` with a reason (Reopened chip with its title, `ts-0270-ds`), and moves the carried task to `done`
    (Carries chip gone, `ts-0273-ng`). A `window` flag proves no reload, and no alert is shown.
- Run: both pass alone (about 25 s). Red at runtime: with `waiting`, `clears` and `waiting_by` removed from `ts-7101-aa`
  in the fixture, both tests failed. The first failed at "ts-0280-sf, the wait chip is on the review card and not on an
  active one" (no chip found after 30 s); the second failed at its first assertion, the wait chip. Restored and green.
- Needed first: `pnpm build:packs` (the staged copy under `app/src-tauri/resources/builtin-packs` was stale and lacked
  the `carries` link type and the `reason` arg). The browser specs read the staged copy and `global-setup.ts` does not
  rebuild it; CI does (`.github/workflows/ci.yml`).

### Decisions for the owner

- The spec moves tasks with the page's own op (`task.apply` `setStatus`) rather than the CLI: no child process, same
  daemon path. Alternative: the CLI. Recommend keeping it.
- The wait is written in the fixture's front matter, not by the `wait` op, because the board has no UI for it (a run's
  `on_end` is Stage 8). Alternative: call the `wait` op through `task.apply`. Recommend keeping the front matter; the
  read path is what this item checks.
- Proposed plan text: none. Proposed gate change: `pnpm test` in `app/` should run `pnpm build:packs` first, or
  `global-setup.ts` should stage the packs, so that a stale staged copy cannot fail a bridge spec with a plain
  "chip not found". Recommend a new small item.

- A real defect this spec's run found, fixed by the coordinator in this item: with the packs staged fresh, the plan
  pack's seven views and their lines (`ts-0283-ej`) made the view menu taller than the test window, and the menu did
  not scroll, so `bridge-lens.spec.ts` could not reach its snapshot row ("element is outside of the viewport"), and a
  person in a short window could not either. `ViewPicker`'s `PopoverContent` is now as tall as the window lets it be
  (`--radix-popover-content-available-height`) and scrolls. A new fake-owner spec in `fake-filters.spec.ts` opens the
  menu in a 360-pixel window and picks its last view; without the fix the menu ends at 421 pixels and it fails.
- The coordinator's brief template now stages the packs (`pnpm build:packs`, no `--out`) before `pnpm test`, as CI
  does; the stale copy is what hid the defect from the earlier items' runs. A change to `global-setup.ts` is still
  open, for the owner's next look at the gates.

### Not done, by design

- The wait cleared by a real run's `on_end` is Stage 8.
- No screenshot was read; the checks are by text, attribute and CSS.
