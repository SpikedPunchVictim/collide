---
id: ts-0262-jp
kind: task
status: ready
title: "The launch panel lists your own Claude settings"
owners: []
links:
  - { type: blocked-by, to: ts-0256-jw }
---

## Goal

The launch panel shows what in the person's own Claude settings can change how the run asks, as mock note 76 draws
it (`docs/mockups/board.html`, scenario "Launch: your own Claude settings"; the owner approved it as drawn,
2026-12-04). `ts-0256-jw` built the facts: `run.guard` returns `flags` (`UserFlag`: kind, name, sentence) for the
guard mode it is asked about. This item renders them.

## Success criteria

- Under the guard mode choice in the launch panel, a block headed "From your own Claude settings" lists each flag's
  sentence, one line each, in the order `run.guard` gives. Nothing shows when the list is empty.
- The sentences follow the mode: switching the mode asks `run.guard` with the new `guard_mode`, and the lines change
  to its answer. A late answer for the mode that was switched away from is dropped.
- A sentence is shown as text. A name in backticks (a rule, a mode, a hook, an `env` name) shows as code, and the
  name is the person's own text: nothing in it is read as markup.
- The block reads well in both themes and at the panel's narrow width, as the other guard lines do.

## Tests

Write these first:

- unit (`app/src`, next to the guard code): the block's lines for a list of flags, none for an empty list, a name with
  `<b>` or `*` in it shown as written, and a backticked name as code;
- unit: a mode switch shows the new mode's flags, and an answer for the old mode that comes late is dropped;
- browser (the fake-owner specs): a board whose `run.guard` answers flags shows them in the launch panel, and a mode
  switch changes them.

## Notes

- `app/src/loop/guard.ts`, `app/src/loop/types.ts`, `app/src/owner/methods.ts`, the launch panel's guard area
  (`PromptBox`); `RunGuardResult.flags` and `UserFlag` in `packages/pack-sdk/src/generated/`.
- Mock: `gFlagsHtml` and `gFlagWords` in `docs/mockups/board.html` (note 76).
