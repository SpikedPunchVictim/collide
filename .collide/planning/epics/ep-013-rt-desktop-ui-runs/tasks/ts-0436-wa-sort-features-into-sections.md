---
id: ts-0436-wa
kind: task
status: active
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
