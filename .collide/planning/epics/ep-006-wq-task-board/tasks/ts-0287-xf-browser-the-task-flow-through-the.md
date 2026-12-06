---
id: ts-0287-xf
kind: task
status: ready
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
  Reopened, no wait chip, and no "Carries" chip, without a reload (the Field's live read).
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
