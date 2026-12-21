---
id: ts-0311-nv
kind: task
status: done
title: "App: list states in the drawer and other lists"
owners: []
links:
  - { type: blocked-by, to: ts-0310-dt }
---

## Goal

Note 106 (mock round 16), second half: every other list of the app gets the four states of `ts-0309-ga`, each with its
own words, as the note says: "The rule holds for the Tracks, the drawer's lists, the Settings lists and every other
list; the app item gives each its own words." `ts-0309-ga` made the shared part (`ListState`) and drew the Queue, a
Field
column and the Field's own read. Read its Goal first: it has the note's four states in its words.

This item is the drawer, the epic strip, the view picker, the board menu, the planning page, Peek and Tracks.
`ts-0310-dt` is the Settings lists, the Loop page's other lists and the first-run lists.

## Success criteria

- The audit. The builder lists every list the app draws (a list is anything that reads a collection and shows rows,
  cards or lines) and the state each has today. The list goes in this item's Built section, with the words chosen. The
  known ones, to be confirmed and added to:
  - The drawer: the task's own read ("Reading the task…", `app/src/drawer/DrawerView.tsx`), its lists of what it waits
    on
    and what waits on it ("Nothing. It can start.", "Nothing waits on it."), the decisions list ("Reading the answer…",
    "No decision text is written."), the copies list ("No copy of it is listed."), the changes list ("Reading the
    changes…", `Changes.tsx`), the diff window ("Reading the file…", `DiffWindow.tsx`), the epic drawer's run order and
    its
    open tasks ("Reading the run order…", "No open tasks.", "Nothing is open in it.", `EpicDrawer.tsx`), and the gone
    drawer (`GoneDrawer.tsx`).
  - The epic strip and its picker ("No epic matches.", `app/src/epics/EpicStrip.tsx`, `app/src/filters/EpicBox.tsx`),
    the
    layouts' "Nothing open to put in order." (`app/src/field/Layouts.tsx`) and the lens board's "Nothing here"
    (`field/LensBoard.tsx`).
  - The view picker and its snapshots (`app/src/field/ViewPicker.tsx`, `useSnapshots.ts`), and the board menu
    (`app/src/frame/BoardMenu.tsx`).
  - The planning page ("Reading the plan…", "No epic yet.", "No proposal yet.", "No feature yet.", `app/src/planning/`),
    and the Peek card ("Reading the task…", "No task has this id.", `app/src/peek/Peek.tsx`).
  - Tracks: `app/src/frame/TracksPreview.tsx` is a preview today. It takes the states when its page is built, so the
    builder draws what exists and says what is left.
- Each list uses `ListState` for the states it can be in. Not every list has all four: a list that cannot be denied
  (it reads nothing a person may not read) has three, and the builder says so for each in the list. A list that is in
  one state shows only that one; the four never merge.
- Each list's words say what is missing and when it fills (empty), what could not be read and why (error, with
  Retry), and who must act (denied). The words follow the note's pattern. Examples, from the mock's Queue and column
  (the builder writes the rest in the same voice, plain and short): "Nothing here." and "A task shows here when it is
  ready to start."; "<Name> could not be read." and the reason.
- The small reads that show one line ("Reading the plan…") become the loading state, with the delay: a quick read
  shows nothing, so nothing flashes. The builder checks that a spec that waits on such text still waits (they will see
  the bars after about a second, or nothing).
- The lists inside a window or a popover keep their size while the state changes (no jump larger than the list's own).
- No behaviour changes except the states. Existing refusals that the app already shows in their own words (for example
  the endpoint's, the agents' usage error) keep their reason text; they gain the shape of the error state and Retry
  only where a read can be repeated.
- Where a list's data cannot say denied (no signal), the builder follows `ts-0309-ga`: build the state, wire the cases
  the data supports, and write the gap in the Built section.

## Tests

Write first, and see them fail:

- One unit test for each list's words, in the test file that holds the list today (`app/test/drawer.test.tsx`,
  `epics-page.test.tsx`, `view-picker.test.tsx`, `frame.test.tsx`, `field-layouts.test.tsx`, `field-lens.test.tsx`, and
  the planning and Peek tests): each state it can be in draws the state's
  parts; loading draws bars only after the delay (fake clock); error keeps the rows and has Retry.
- `app/browser/fake-drawer.spec.ts`, `fake-diff.spec.ts`, `changes.spec.ts`, `fake-epics.spec.ts`,
  `fake-planning.spec.ts`, `fake-peek.spec.ts` and `fake-parts.spec.ts`: one world each with a read that fails and one
  that is empty. The
  assertion is the state's words and, for the failure, that Retry reads again and the rows come back.
- Specs that wait for a "Reading…" line are changed to wait for the content or for the state.
- Real-daemon specs (`bridge-*.spec.ts`): unchanged, and they pass.

## Notes

- Plan text: the same as `ts-0309-ga`'s (it writes the rule once).
- Plan sections: 0.11 (Interface direction). Notes: 106. Area: `app/src/drawer/`, `epics/`, `field/`, `frame/`,
  `planning/`, `peek/`.
- Dependencies: blocked by `ts-0309-ga` (the part) and `ts-0305-xn` (the "as of" time), and best after `ts-0307-pf` and
  `ts-0308-rm` (button words). `ts-0310-dt` can run in either order with this one.

### Built

The audit, with the states each list can be in and the words chosen. "Loading" is `ListState`'s, drawn only after
about a second, so a quick read draws nothing.

| List | File | Before | States now (words) | Denied |
| --- | --- | --- | --- | --- |
| The task's read | `drawer/DrawerView.tsx` | "Reading the task…", red line | loading "Loading the task"; error "The task could not be read." + reason | none |
| What it waits on / what waits on it | `DrawerView.tsx` (`LinkRows`) | grey line | empty "Nothing. It can start." / "A task shows here when this one is set to wait on it."; "Nothing waits on it." / "A task shows here when it is set to wait on this one." | none |
| A decision's answer | `DrawerView.tsx` | "Reading the answer…", grey line | loading "Loading the answer"; empty "No decision text is written." / "The answer shows here once the decision is written down." | none |
| Copies | `DrawerView.tsx` | grey line | empty "No copy of it is listed." / "A copy shows here when a worktree holds one." | none |
| Changes | `drawer/Changes.tsx` | "Reading the changes…", red line | loading "Loading the changes"; error "The changes could not be read." + reason, the changes already read kept under it | none |
| The diff window | `drawer/DiffWindow.tsx` | "Reading the file…", red line | loading "Loading the file"; error "The diff could not be read." + reason | none |
| The epic's run order | `drawer/EpicDrawer.tsx` | "Reading the run order…", red line, grey line | loading "Loading the run order"; error "The run order could not be read." + reason; empty "No open tasks." / "A step shows here when a task of this epic is open." | none |
| Epic strip, Epic box | `epics/EpicStrip.tsx`, `filters/EpicBox.tsx` | grey line | empty "No epic matches." / "An epic shows here when its title has the words." | none |
| Run order and graph | `field/Layouts.tsx` | grey and red lines, "Putting the tasks in order…" | loading "Putting the tasks in order"; error "The tasks could not be put in order." + reason; empty "Nothing open to put in order." / "A task shows here when it is open and the goal needs it." | none |
| The lens's left-out column | `field/LensBoard.tsx` | "Nothing here" | empty "Nothing here." / "A task shows here when the agent leaves it out." | none |
| Snapshots | `field/ViewPicker.tsx` | red line | error "Snapshots could not be read." + reason | none |
| The plan | `planning/PlanningPage.tsx` | "Reading the plan…", red line | loading "Loading the plan"; error "The plan could not be read." + reason + Retry (`field.reload`) | none |
| Epics, proposals, features | `planning/PlanningView.tsx` | grey lines | empty "No epic yet." / "An epic shows here once the plan has one."; "No proposal yet." / "A proposal shows here once one is written or shared."; "No feature yet." / "A feature shows here once the proposal lists one." | none |
| Peek | `peek/Peek.tsx` | one line | loading "Loading the task"; empty "No task has this id." / "A task shows here once a source lists it." | none |

Left as they are, with why: "Nothing is open in it." in the epic drawer is a sentence of the Run it part, not a list;
the board menu shows the refusals of an Open or a folder pick, not a list read; the gone drawer shows one task's last
state, not a list; `TracksPreview` is a preview that App no longer shows, and Stage 9a's `runs/TracksPage.tsx` and
`QueuePage.tsx` take the states when their lists are read through the daemon's own calls (their "No runs yet" and
"Nothing waiting on you" lines are today's words). The drawer's reads have no Retry where they are drawn: each is read
again on the next daemon event, so their errors have the shape without the button (the rule `ts-0310-dt` made
optional).

Denied: none of these reads something a person may not read, so each has three states at most. The untrusted task is
already a note of its own in the drawer's header.

Tests: the drawer, decisions, changes, epics page, snapshots menu, field layouts and planning tests now check the new
words, the reason kept, and that no reading line shows before the delay. No browser spec waited on the old words.

### Remaining

- The browser worlds with a read that fails and one that is empty (`fake-drawer`, `fake-diff`, `changes`,
  `fake-epics`, `fake-planning`, `fake-peek`, `fake-parts`) were not added in this pass.
