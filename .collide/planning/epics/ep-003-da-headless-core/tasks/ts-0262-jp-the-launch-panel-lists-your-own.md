---
id: ts-0262-jp
kind: task
status: done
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

### Built

App only. No Rust or wire change.

- `app/src/loop/guard.ts`: `FLAGS_HEADING`; `shownFlags(choice, guard, boardId)` gives the flags of the read that is
  for this board and this mode, else none; `flagParts(flag)` cuts a sentence into text and code pieces.
- `app/src/loop/types.ts`: `UserFlag`, and `GuardRead` (`board`, `asked`, `facts`) for the kept answer.
- `app/src/loop/state.ts`: `guard` is a `GuardRead`; `guard_read` carries `asked`. The reducer drops an answer unless
  its board is the board shown and its `asked` is the mode the person has chosen now.
- `app/src/loop/loop.ts`: `refreshGuard` asks `run.guard` with `guard_mode` when the person has chosen one, and stamps
  the answer with the board and the mode it asked. `setGuardMode` now reads again (`readGuardSoon`), so `idle` waits for
  it. A board chosen later is read with the mode already chosen.
- `app/src/loop/PromptBox.tsx`, `LoopPage.tsx`: a `flags` prop. A block headed "From your own Claude settings" sits
  under the mode line, before "Don't wait for me": a list, one line each, in the daemon's order, nothing when empty.
  Names are `<code>` text nodes (no `dangerouslySetInnerHTML`). The list uses the theme's `text-muted-foreground`, as
  the guard lines do, and wraps anywhere, so a long rule fits the narrow panel.
- Keying: an answer is kept for (board, asked mode). Flags show only when `asked` equals the current choice, so between
  a switch and its answer the block is empty rather than showing the old mode's words.
- Test support: `World.guardFlags`, `World.guardGate`, and `run.guard` in `test/support/loop-world.ts` answers a named
  `guard_mode` as source `launch` (unless the author is untrusted) with that mode's flags; new fake world `guard-flags`
  in `test/support/worlds.ts`.

Tests (`app/test/loop-page.test.ts`, `app/test/loop-view.test.tsx`, `app/browser/fake-guard.spec.ts`):

- loop-page: "the flags of the person's own Claude settings": read with the board; a mode switch asks with the new mode;
  nothing shown between the switch and the answer; a late answer for the old mode is dropped; a board chosen after a
  mode is read with it; none when none or the read fails. "a sentence of a flag, as the parts it is drawn from": five
  tests (code and text, markup in a name, a backtick in a name, no name in the sentence, no backtick).
- loop-view: heading and one line each in order; no block for an empty list, none given, or no read; markup in a name
  shown as written; a read for another mode shows nothing.
- browser: lines and code names with a `<b>` name giving no element; a mode switch asks again and changes the lines; a
  board with no flags shows no block.
- Seen red at runtime: with `shownFlags` and `flagParts` stubbed to the old behaviour, 11 unit tests failed on their
  assertions (nine in loop-page, two in loop-view; the "none shown" tests pass on old behaviour by design). With
  only the `asked` check taken out of the reducer, "a late answer ... is dropped" failed. With `LoopPage` passing no
  flags, the three new browser tests failed.

### Decisions for the owner

- **Empty block while the new mode's answer is on its way.** The alternative is to keep the old mode's lines until the
  answer comes. Those are the wrong words for the mode shown, so I chose the brief gap. Recommend as built.
- **A chosen mode is sent with every read, also on a board change.** Without it the flags of a board would come back for
  the daemon's mode, not the mode shown. The answer's source then reads "launch"; the field already shows "This launch"
  for a chosen mode, so nothing changes on screen. Recommend as built.
- **A name with a backtick in it** (a rule like `Bash(echo `date`)`) is found by the whole name first, then the
  sentence is split on its backticks. Alternative: split on backticks only, which breaks such a name in two. Recommend
  as built.
- **No kind icon or grouping**, as the mock has none. The `kind` is unused by the app.

### Not done, by design

- No screenshot check of both themes or the narrow width: the block uses only the theme's own classes and no fixed
  width. The owner's look at the next launch is the check.
