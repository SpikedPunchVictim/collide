---
id: ts-0284-xk
kind: task
status: ready
title: "App: a path back through the drawer"
owners: []
links:
  - { type: blocked-by, to: ts-0283-ej }
---

## Goal

Stage 6d, the board as mock round 14 draws it (note 99; asked by the owner, 2026-12-06): a path back through the drawer.
A task or an epic opened from the drawer takes its place, and adds the one it replaced to a path at the drawer's top, by
short id (an epic by its short name), with the title on hover. A crumb reopens that one and drops those after it. The
arrow, or ⌘[, goes one back. Opening one already on the path goes back to it. Past three earlier panels the middle ones
fold into one crumb ("…"), which unfolds the whole path in place. A task opened from the board, the Queue or a search
starts a new path, and closing the drawer ends it. One panel alone shows no path.

Today a task opened from the drawer's link rows replaces the drawer with no way back: `openTask` in
`app/src/field/FieldPage.tsx` calls `select`, and `Drawer` and `EpicDrawer` get `onOpenTask`. The page holds `selected`
(a card id) and `epicOpen`/`picked` (the epic), and `closeDrawer` ends both.

## Success criteria

- The path is state of the Field page (`FieldPage.tsx`), kept in a small pure model (`app/src/drawer/trail.ts`, new): a
  list of earlier drawer targets, each a task (card id) or an epic (collection id), with these steps:
  - `open` from the drawer: push the target being left, unless the new target is already on the path (then go back to
    it, dropping it and those after it), or is the one shown;
  - a crumb: show it and drop it and those after it; back: the last crumb;
  - a card click, the epics strip, the Queue or a search: clear the path first;
  - close: clear.
- The crumbs are drawn in a bar at the top of the drawer, above the task's title: a back button (the arrow) when the
  path is not empty, then one button per earlier target in order, each by `shortIdOf` (a task) or the epic's short name
  (the one the epics strip and `EpicDrawer` show now; the builder finds it), with the title in its `title` attribute.
  With more than three earlier targets: the first one, "…", then the last two. The "…" unfolds the whole path in place,
  and its title lists the folded ones by title; the next step folds it again. The current target ends the path as plain
  text (`aria-current="page"`), not a button. The back button's label and title say "Back to <title>", with "(⌘[)" in
  the title. No bar with an empty path (mock: `crumbsHtml`, `CRUMBS_SHOWN`).
- ⌘[ (Ctrl+[ off macOS) does back while the drawer has focus or is open and the path is not empty. It is a named action
  (`drawer-back` in `app/src/frame/actions.ts`, scope `drawer`; the list has no modifier field today, so it gains an
  optional one, and the palette's use of the list is unchanged). Escape still closes and ends the path.
- An epic is on the path when a task is opened from the epic's drawer (its task list): the task takes its place and the
  epic becomes a crumb. The task drawer's "Part of" badges stay plain text, as in the mock (see Notes). A task opened
  from an id's preview inside the drawer counts as opened from the drawer (mock: `PEEK.inPanel`).
- A target that leaves the board (its task was deleted, or the view left it out) is skipped when going back, and the
  drawer says so in the usual unavailable words. The path never holds more than 20 earlier targets (inferred bound; the
  oldest are dropped).
- Focus: after a crumb or back, the focus is on the drawer's heading, not lost to the page.

## Tests

Write first:

- `app/test/drawer-trail.test.ts` (new): the model's steps: open adds; open one on the path goes back and drops after; a
  crumb drops after; board click clears; close clears; the fold after three; one panel has no path; the bound.
- `app/test/drawer.test.tsx` and `field-page.test.tsx`: the crumbs by short id with the title on hover; clicking one
  shows that task; ⌘[ goes one back; "…" unfolds the middle ones; opening from the board starts a new path.
- `app/test/field-navigation.test.ts`: the named action and its key table (`actionForKey`, with the modifier).
- `app/browser/fake-drawer.spec.ts` (fake owner): open a task from a link row, then another, go back through a crumb,
  through ⌘[, then close and reopen from a card (no path).

## Notes

- Plan: Stage 6d bullet "The board" (the path sentence), criterion 10; revision 39 ("New (owner)"); note 99.
- Area: `app/src/field/FieldPage.tsx` (`select`, `openTask`, `closeDrawer`, `pick`), `drawer/Drawer.tsx`,
  `EpicDrawer.tsx`, `DrawerView.tsx` (the header), `frame/actions.ts`, `field/navigation.ts`.
- Epics (coordinator, 2026-12-06): in the mock the epic drawer is opened from the epics strip, and the task drawer's
  "Part of" chip is plain text. The app matches: `PartOfChips` in `DrawerView.tsx` stays plain, and the epic drawer is
  opened by the epics strip (`pick`). Making "Part of" open the epic is new UI, for a later mock round, not this item.
- The two drawers share a header and width. The path bar must keep the width store (`drawer/width.ts`) and the folds
  (`folds.ts`) as they are.
- Keep the path model free of React so that it is a plain unit test.
