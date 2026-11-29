---
id: ts-0231-gg
kind: task
status: ready
title: "Small fixes after the agent walkthrough"
owners: []
links:
  - { type: blocked-by, to: ts-0230-yq }
---

## Goal

The four small differences `ts-0228-dw` found, fixed.

## Success criteria

- The chip names reads and searches apart: an ask with one glob and one grep and no read does not say "2 files read".
  `afterEvent` (`app/src/ask/model.ts`) keeps the two counts and `readsWords` (`app/src/ask/chip.ts`) says both.
- A clicked example or suggestion puts its words in the Ask box before it asks (`app/src/ask/AskBox.tsx`), so the
  box never shows the earlier request while the new one runs.
- `TESTED.through` (`host/src/adapters/claude/version.rs`) is 2.1.332, the version `ts-0213-as`'s contract test
  passed on three of three (0.3).
- A Test whose agent made no answered tool call says so, and not that it did not reach the endpoint
  (`resultRows`, `app/src/settings/agents-model.ts`).

## Tests

- The chip words for reads only, searches only, both, and neither.
- Clicking an example sets the box's text and asks once.
- The range words and the in-range status for 2.1.332, and outside for 2.1.333.
- The Test row for no answered tool call.
