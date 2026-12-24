---
id: ts-0496-pj
kind: task
status: ready
title: "Ease the changes between pages, panels and cards"
owners: []
links:
  - { type: blocked-by, to: ts-0495-gm }
---

## Goal

Changes of what is on screen are eased and not hard cuts (owner, 2026-12-23: "we need more animations, and less of a
hard transition between user visuals").

## Success criteria

- These ease: a change of page and of the Tasks page's layout; the drawer and the side panels; dialogs, menus and
    popovers; a section that folds; a card that moves column, or comes or goes; a run's change of state on the Overview
  and in
  the Queue.
- Each uses the motion tokens, is 300 ms or less, and answers the press at once: nothing waits for a motion to end, and
  a second press in the middle of one is not lost.
- A live update never moves what the person is about to press, and a list with many changes at once does not animate
  each of them.
- Reduced motion turns all of it off, as today.
- No new package, unless the item shows what CSS and the browser's view transitions cannot do.

## Tests

- Browser cases: one for each kind above, for its end state, a second press in the middle, and reduced motion.
- The browser suite takes no longer than before by more than a few seconds.

## Notes

- Show the owner a recording of each kind before the rest is done. `app/src/index.css` holds the motion tokens.
- The pill of `ts-0494-tf` opens with the same motion as the drawer.
