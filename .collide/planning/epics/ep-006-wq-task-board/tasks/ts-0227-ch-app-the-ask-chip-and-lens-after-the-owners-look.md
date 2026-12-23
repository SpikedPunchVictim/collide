---
id: ts-0227-ch
kind: task
status: done
title: "App: the ask chip and the lens after the owner's look"
owners: []
links:
  - { type: blocked-by, to: ts-0226-ec }
---

## Goal

Four differences from the owner's look (`ts-0205-qh`, results of 2026-11-29), each made to match the mock and the
notes.

1. The lens chip's first line is Collide's statement as note 50 has it: "N groups, M tasks; K not grouped". The app
   says "show_groups: 4 groups, 10 tasks, the rest dimmed" (`app/src/ui/reducer.ts`, the chip statement). Whether the
   rest is dimmed or hidden is shown by the lens itself.
2. "Close the lens" is drawn as a button, as in the mock's lens, and does not wrap into the first chip. Today it reads
   as plain text at the top right.
3. Undo stays after "Save as a view…", as it does after Save snapshot (the owner's decision, 2026-11-29). Undo puts the
   screen back to before the ask; the saved view stays saved and in the view menu. Today the chip says "Undo ended:
   you changed the view" and offers only Keep.
4. The agent's closing words, cut at 600 characters (`MAX_WORDS`, the owner's choice in `ts-0203-xn`), end in a mark
   of the cut ("…") when they were cut. Today they stop mid-word with no mark.

## Success criteria

- Over the `lens` recording on the fixture board, the chip's first line is "4 groups, 10 tasks; 2 not grouped".
- "Close the lens" is a `button` with the chip's button style.
- After Save as a view, Undo is offered; pressing it restores the screen before the ask, and the view file remains.
- Closing words longer than 600 characters show 600 and then "…"; shorter ones show no mark.
- `pnpm test` passes, and `docs/mockups/board.html` needs no change.

## Tests

Write these first.
- The reducer: a `show_groups` call's statement over the larder tasks.
- The lens component: "Close the lens" has the role button and the button class.
- The chip: Save as a view, then Undo is offered, and Undo restores the screen while the saved view stays listed.
- The ask model: the cut words end in "…"; words of 600 or fewer have none.

## Notes

- Difference 5 (the Try examples are fixed text) matches note 47's mock, so it stays.
- The record's missing token counts (difference 6) were fixed in 930d058.

### Built

What changed.
- Difference 1, `app/src/ui/reducer.ts`, `applyShowGroups`: the chip statement is now "N groups, M tasks; K not grouped",
  with K the view's tasks (runs for a runs surface) no group names. The "show_groups:" prefix and "the rest dimmed/hidden"
  are gone, since the lens shows which. The statement is also the line in the ask box and the words of the agent's
  "Done. ..." reply (`ask/controller.ts` `lineOf`, `ui/call.ts` `saidOf`), so those read the same way now.
- Difference 2, `app/src/ask/AskChip.tsx`, `AskChip`: "Close the lens" and "Clear the marks" were the `ghost` variant,
  which has no border, so they read as text. They are the `outline` variant, as Undo and Save snapshot are. The first
  row is now two parts: the badge, statement and count wrap among themselves, and the buttons are a group of their own
  at the right, so the buttons no longer wrap into the first chip line.
- Difference 3, `app/src/tasks/useTasks.ts`, `saveView`, and `app/src/ask/AskChipSlot.tsx`: root cause was that Save as
  a view selected the saved view (`user/field_scoped` for the new scope, then `filter_set` of no filters), and both end
  the Undo. `saveView` takes `{ select: false }`; the chip passes it, so the screen is not touched, as after Save
  snapshot. The filter bar's own Save as a view still selects the view and is unchanged.
- Difference 4, `app/src/ask/model.ts`, new `closingWords`: words over `MAX_WORDS` end in "…" after the 600 characters;
  600 or fewer have no mark.

Tests added, each run red first for the right reason.
- `test/ask-chip-lens.test.tsx`: the statement over the larder tasks ("4 groups, 10 tasks; 2 not grouped", the same for
  `rest: hide`, singular and 0 cases); Close the lens and Clear the marks are `button`s with the same class as Undo;
  a saved view chip still offers Undo (this one passed before: the chip was never the cause).
- `test/ask-model.test.ts`: a cut ends in "…"; 600 characters or fewer have none; the existing cut test now expects 601.
- `browser/fake-ask.spec.ts`: Save as a view, then Undo is offered, restores the screen, and the view stays listed and
  was saved once. It failed first with "Undo ended: you changed the view".
- Specs updated for the new statement only: `test/ui-reducer.test.ts`, `test/ui-tools-agent.test.ts` (two),
  `test/ask-controller.test.ts`.

Checks. `pnpm typecheck` clean. `cd app && npx vitest run`: 67 files, 1475 tests passed. `cd app && npx playwright test`:
254 passed, 0 failed (9.7 min). One earlier single-spec run of `fake-ask` had one unrelated timeout ("the box names the
agent the settings pick ...") while the look window was also running; it passed in the full run.

In the real window (look, fake Claude, fixture board, 800 px wide). Lens recording: the chip's first line is "4 groups,
10 tasks; 2 not grouped", and Undo, Save snapshot and Close the lens are three outlined buttons at the right of the
first line. Filter recording: Save as a view then showed "Saved as a view: My view" with Undo still offered; Undo put
the board back to 12 tasks and removed the chip, and the view menu still listed "My view yours". Both looks were stopped
and removed.

Decisions.
- After Save as a view from the chip, the saved view is listed but not selected, and the filter chips stay on the screen
  (that is what keeps Undo to "the screen before the ask"). The alternative, selecting the saved view and having Undo
  reselect the old one, needs Undo to hold the view choice too; not done.
- K is counted over the view's tasks before the filter bar, the set the lens's Not grouped column holds
  (`field/lens.ts`) and the mock's `rest`. Changed in review: the build counted the whole board, so over a view the
  chip and the column disagreed.
- Clear the marks was changed with Close the lens: same control, same fault.

Reviewed. One fix: `Corpus` has `inView`, the Tasks page's tasks through its view (`corpusOf(tasks, inView)`, fed by
`ToolsView.inView` from `App`), and `applyShowGroups` counts K over it. Its test, red first ("10 not grouped" over a
view of 4): "counts the tasks left out over the view" in `test/ask-chip-lens.test.tsx`. `pnpm typecheck` clean;
Vitest 1476 passed; `pnpm test` passed
(Playwright 254, plan pack 955, fixtures 519).
