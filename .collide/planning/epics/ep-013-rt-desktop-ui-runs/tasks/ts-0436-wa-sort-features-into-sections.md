---
id: ts-0436-wa
kind: task
status: done
title: "Sort features into sections, with Undo"
owners: []
links:
  - { type: blocked-by, to: ts-0434-fh }
---

## Goal

Build Sort for features (0.11; revision 14).

## Success criteria

- Over twelve features in four sections with one near-duplicate pair, Sort shows its groups and chips.
- A move chip writes through `moveFeature`, and Undo restores the file byte for byte.
- Merging the pair leaves one section in `collide sections`. Plan…'s prompt names the naming rule.

## Tests

- Reducer and tool tests with no model; the byte comparison.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
- Merged from `run-1798645418945-981` (`79fcdc1b`, `fix.2` resolved Round 2 `r1-A-1` and `r1-A-2`). Non-blocking carry `r1-A-3` (`r1-A-5` in R1): undoing a move of a sole headerless unsorted feature appends `### Unsorted` (no producer in product write ops).
