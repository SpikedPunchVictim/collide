---
id: ts-0227-ch
kind: task
status: ready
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
