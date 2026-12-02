---
id: ts-0242-dl
kind: task
status: ready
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
