---
id: ts-0496-pj
kind: task
status: active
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
- Merged `f611c2a4` from `collide/review-agy` run `run-1798577174650-908` (`build` Helium -> `r1a` Neon -> `r1b`
  Helium; `r1b` tripped read-only check only because `vitest` wrote `app/.vitest/json/output.json`, now gitignored).
- Fixed all 3 R1 blocking findings (`r1-A-1` window scroll delta, `r1-A-2` `folds.open`/`folds.shut` in `motionScope`,
  `r1-A-3`/`r1-B-1` cancel in-flight WAAPI animations before measuring) plus `::backdrop` under reduced motion.
- Verified: `@collide/app` typecheck ok, `motion.test.ts` 3/3, `style-scan.test.ts` 11/11,
  `browser/fake-motion.spec.ts` 6/6. Kept `active`: owner recording still needed, plus carries `SC-3` (hovered sibling
  DOM shift on live updates) and `r1-B-2` (`tasks-flash` transform snap-back).
