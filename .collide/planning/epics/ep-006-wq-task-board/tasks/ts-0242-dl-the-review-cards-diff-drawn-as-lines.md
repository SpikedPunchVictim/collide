---
id: ts-0242-dl
kind: task
status: done
title: "The review card's diff drawn as the diff window draws it"
owners: []
links: []
---

## Goal

The Loop page's review card (`Queue.tsx`, `app/src/loop/`) draws the run's patch as one block of raw text. The
drawer's diff window (`DiffWindow`, `app/src/drawer/DiffWindow.tsx`, `ts-0189-fg`) already draws a patch as lines:
`patchLines` (`app/src/drawer/diff.ts`) parses it into meta, hunk, added, removed and context lines, and its `Row`
draws each with its marks and numbers. The owner, in `ts-0223-mx` step 17: "The diffs should be prettified."

## Success criteria

- The card's patch is drawn with the diff window's lines: file and hunk lines set apart, added and removed lines
  marked and colored as there, with their line numbers. One component draws the lines for both, taken out of
  `DiffWindow`; the diff window looks as it does now.
- A cut patch still says "This patch was cut short." A long line wraps, as in the diff window; the page never
  scrolls sideways.
- The colors keep their contrast in light and dark, as the diff window's do.

## Tests

- App unit: a patch with a file line, a hunk, an added, a removed and a context line draws each kind as the diff
  window does; a cut patch keeps its words; the diff window's own tests pass unchanged.
- Browser, fake owner: a finished run's review card shows its patch as lines, an added line marked as added.

## Notes

- Found in the owner's dogfood (`ts-0223-mx`, 2026-12-01). The diff window takes a run as its source
  (`DiffSource` in `app/src/drawer/changes.ts`), so opening it from the card is a later choice, not this item.
- No new dependency.

### Built

No Rust changed, so no `pnpm gen` and no host test. Everything is in the app.

- New `app/src/drawer/DiffLines.tsx`: `DiffLines` (lines, the index of the first change, and the view `changes` or
  `whole`) and its `Row`, with the `ROW` colors and `MARK` marks taken out of `DiffWindow.tsx` unchanged. It writes
  the same `data-diff`, `data-kind`, `data-line` and `data-first-change` attributes, so the window's markup and its
  browser spec are as before. The wrapper gained `min-w-0`; a line wraps with `break-all whitespace-pre-wrap`.
- `DiffWindow.tsx` draws its lines with `DiffLines`; its own `Row`, `ROW`, `MARK` and the `cn` import are gone.
- `Queue.tsx`, `ReviewItem`: the patch's `<pre>` is now `DiffLines` over `patchLines(patch.text)`, in a bordered,
  rounded box. The lines are parsed in a `useMemo` keyed on the patch, so typing in the send-back box does not parse
  a patch of up to 256 KB on each key. "This patch was cut short." is as it was. The follow-ups are untouched.
- Colors are the window's tokens (`bg-c-done/10`, `bg-destructive/10`, `bg-muted`, `text-muted-foreground`), which
  have both themes. No new color, no new dependency.
- Test support: `worlds.ts`, `followUpsWorld` gives the plan item's file a patch with one very long line.
- Tests: new `app/test/diff-lines.test.tsx` (seven tests: the row kinds in order, the plus and minus marks, the
  numbers, the file and hunk lines as git wrote them, the color classes, wrapping with no `overflow-x`, and the view
  and first-change attributes). In `app/test/loop-view.test.tsx` the test "shows the patch of the picked file, as
  code" became "shows the patch of the picked file as lines: its file line, hunk, added, removed and kept lines"; the
  test "says a patch that was cut was cut" is unchanged and passes. New browser spec
  `app/browser/fake-review-diff.spec.ts` (two tests: the picked file's patch as lines with the added line marked and
  numbered, and a long line wrapping with no sideways scroll).
- Red at runtime: with `DiffLines` stubbed to the old behavior (a `<pre>` of the text), 8 tests failed on their
  assertions: all 7 in `diff-lines.test.tsx` and the new one in `loop-view.test.tsx`. The cut-patch test passed
  against the stub, as it should.
- Checks: `cargo build`, `cargo clippy -D warnings`, `cargo fmt --check`, `pnpm typecheck`,
  `pnpm --filter @collide/app build`, `pnpm build:packs` and `pnpm check` pass. App unit tests: 1994 pass. Pack and
  package tests pass except the 4 known `packs/plan` failures on the untracked spikes folders.
- The browser spec was written and typechecks, but I did not run it, or any Playwright spec: the installed Chrome is
  killed at launch (`kill EPERM`) on this machine. Run `fake-review-diff.spec.ts` and `fake-diff.spec.ts` in the
  gates. The spec's wrap check (row height, right edge inside the window) is the part most worth watching.

### Decisions for the owner

- The patch is drawn in full, in the page's own flow, with no height cap, as the `<pre>` was. A long patch makes a
  long card. Alternative: a max height with its own scroll. Recommend leaving it until a patch is seen to be too long.
- The card scrolls to no line (`first` is -1); only the window scrolls to the first change. Alternative: mark it on
  the card too. Recommend not: the card's patch is the one picked file's, and it starts at the top.
- Both views share one component and its `data-diff` attribute, so a browser selector on `[data-diff]` now matches
  the card as well as the window. The existing specs scope to the dialog, so none changes. Recommend keeping it.

### Not done, by design

- Opening the diff window from the card (the card's file buttons stay as they are): the Notes name it as a later
  choice, since the window takes a run as its source. No item is filed for it yet.

Coordinator: reviewed with no change. The browser specs, `fake-review-diff.spec.ts` included, did not run here: the
installed Chrome would not start (`kill EPERM` at launch).
