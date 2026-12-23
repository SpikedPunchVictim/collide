---
id: ts-0282-ba
kind: task
status: done
title: "App: the drawer's list of decisions"
owners: []
links:
  - { type: blocked-by, to: ts-0281-um }
---

## Goal

Stage 6d, the board as mock round 14 draws it (note 91; owner, 2026-12-06): the drawer lists the questions linked to a
task as its decisions, open and answered, newest first, with a superseded one struck through. The part is read only.
Open: its options with the recommended one first, tagged "(Recommended)", and a button "Answer in the Queue" that shows
the Queue tab. Answered: "Chose <option>" (with "(Recommended)" when it was) or "In your words: ...". A ruling that
replaces another says "Replaces <id>", and the old one says "Superseded by <id>".

The Queue's own list of options and Take recommendation are Stage 9a's. This item reads what `ts-0271-pd` (links) and
`ts-0274-pa` (options, `choice`) write.

## Success criteria

- A `Decisions` part in `partsOf` (`app/src/drawer/model.ts`; a new `PartId` `decisions`), with the count of open ones
  on its bar, drawn only when the task has at least one linked question. A question is linked when it has an outgoing
  `raised-by` or `informs` link to this task (so it is an incoming link of the task in `got.links`). Its row says how:
  "raised by run <fields.run>" or "informs this task".
- Each row: the question's short id, how it is linked, its title, and its options as chips with the recommended one
  first (an open one), or its answer (an answered one). A `dropped` question is drawn as answered with no choice:
  "Dropped". The recommended chip carries "(Recommended)" in words.
- The answer is the question's `## Decision` text. It is "Chose <text>" when it equals one of `options`, else "In your
  words: <text>". The text is read through `task.bodies` for the answered questions of the part, at most the first 20
  (`TASK_BODIES_MAX`), newest first; a part with more says how many are not shown. Nothing is fetched for a task with no
  answered question.
- Newest first. The stage gives no date, and the mock's date has no field (split D8). This item orders by the id's
  number, highest first (inferred: a question's number rises with time, `nextNumber` in `packs/plan/src/ids.ts`), and
  shows the resolved date from `resolved_by` for an answered one, and no date for an open one.
- A superseded question (an incoming `supersedes` from another question: `fields.superseded_by`, `ts-0273-ng`) is drawn
  with its title struck through and "Superseded by <id>"; the ruling that replaces it says "Replaces <id>" (its outgoing
  `supersedes`). Both ids open their tasks.
- The part has no form: it never writes. "Answer in the Queue" is a button that switches the frame's tab to the Queue
  (`show-queue` in `app/src/frame/actions.ts`).
- Options and `recommended` are read from the question's `fields` in the board's corpus (`FieldData.corpus`), so no call
  is made for them. A question that is not in the corpus (another board's, a private one not listed) is named by its id
  and title from `got.links`, with no options.

## Tests

Write first:

- `app/test/drawer-planning.test.tsx` or a new `drawer-decisions.test.tsx`: the rows over the `ts-0280-sf` world's
  fixtures, one of each state: open with a recommended option, answered with an option, answered in own words, answered
  with the recommended option, superseded, replacing, dropped, a `raised-by` and an `informs`; the order; the count on
  the bar; no part with no question; more than 20 answered ones.
- The bodies call: one `task.bodies` for the answered ones, none when all are open.
- `app/browser/fake-drawer.spec.ts`: the part shows, the button changes the tab to the Queue, and an id opens its task.
- The decision text is plain text (no raw HTML).

## Notes

- Plan: Stage 6d bullet "The board" (the list of a task's decisions); criterion 7 (the first sentence); 0.10, Task flow
  ("The drawer lists the questions linked to a task as its decisions"). Area: `app/src/drawer/model.ts`,
  `DrawerView.tsx`, `load.ts` (a read of bodies), `frame/` (the tab switch).
- Dates: the mock shows a date on every row (`at`). A question has no creation date field. Options for the coordinator
  (split D8): drop the date for open ones (this item's choice); or write `raised_at` from the actor's `at` in `create`.
- The decisions a run files are private until resolved (`ts-0276-pd`), so a shared task's drawer on another machine does
  not list an unresolved private one. This is by design (0.10).

### Built

- `app/src/drawer/decisions.ts` (new, pure): `isDecisionLink` (an incoming `raised-by` or `informs` link from a
  question), `decisionText` (the `## Decision` section, up to the next heading), `decisionsOf(got, data, bodies)` (rows
  newest first by the id's number, the open count, the answered ones past 20 as `hidden`, and `bodyKeys`) and
  `TASK_BODIES_MAX`. Options and `recommended` come from the corpus's `fields`; a question the board does not hold is
  named by id and title from `got.links`, with no options.
- `app/src/drawer/model.ts`: `PartId` gained `decisions`. `partsOf` draws it first after Description, only with a linked
  question, with "N open" on its bar. `linkRows` leaves the decision links out.
- `app/src/drawer/load.ts`: `readDecisionBodies` (one `task.bodies`, none for no key) and `useDecisionBodies`.
- `app/src/drawer/DrawerView.tsx`: the `DecisionsPart` (rows, chips with "(Recommended)" in words, "Chose", "In your
  words", "Dropped", "Replaces", "Superseded by", "N more answered decisions are not shown") and two optional props,
  `bodies` and `onShowQueue`. All text is React text. There is no input, form or write.
- `app/src/drawer/Drawer.tsx`, `app/src/tasks/TasksPage.tsx`, `app/src/planning/PlanningPage.tsx`, `app/src/App.tsx`:
  `onShowQueue` is threaded from the frame's own `show-queue` action (`tabOfAction`), so there is no second way to
  switch tabs.
- Test world: `FieldWorld` answers `task.bodies` (`bodies` map); `worlds.ts` gained the `raised-by` and `informs` link
  types, `question`, `decisionBody` and eight question fixtures in `flowWorld` (the flow world, not a second one).
- Tests: `app/test/drawer-decisions.test.tsx` (32: part present or absent, bar count, order, links left out, open row,
  chips, answered rows, escaped text, reading, no text, dropped, replacing and superseded, a question the board does not
  hold, the `task.bodies` calls, 20 and 22 answered, `decisionText`) and four specs in
  `app/browser/fake-drawer.spec.ts` (the list and the bar, the button shows the Queue tab, the ids open tasks, a task
  with one open question and a task with none). The flow specs' Done and Dropped counts became 8 and 3.
- Red at runtime: against a stub `decisionsOf`, a stub `readDecisionBodies` and a view that drew nothing, 26 of the 32
  unit tests failed. The other 6 pass against the stub for the wrong reason (they assert something is absent or null),
  so they were not seen red. The four specs failed (timeouts on the missing part) with the part switched off in
  `partsOf`, and pass with it.
- UI check: the fake-owner specs, not the real dev app. They read the part, press "Answer in the Queue" and click an id.
  No screenshot was read.

### Decisions for the owner

- D8, as the split decided: an open question has no date. Order is by the id's number, highest first. An answered one
  shows the day of `human:<day>` from `resolved_by`; if an item settled it, the row says "settled by <id>". Alternative:
  write `raised_at` in `create`. Recommend keeping this until a date is wanted.
- A question shown in Decisions is left out of the Links part (a spike's `informs` link stays in Links). The
  Supersedes and Superseded by link parts sit on the question tasks, not on this task, so they do not overlap.
- Answered questions past 20 are not listed; the part says how many. Alternative: page them. Recommend keeping.
- "Answer in the Queue" is drawn only where the page gives `onShowQueue` (the Tasks page and Planning do). Recommend
  keeping.
- A question found by `got.links` but not in the corpus is "open" or not by its link's category, with no options.
- The answered text is "Chose <text>" only when it equals an option exactly. A case-only difference reads as "In your
  words", although `choice` writes the option's own label, so this does not arise from the app.
- Fixture change: the flow world now has 5 more done and 1 more dropped task, so `fake-flow` and `fake-drawer` count
  Done 8 and Dropped 3.
- Plan text: none.

### Not done, by design

- The Queue's own list of options and Take recommendation are Stage 9a's.
- A decision's own task opens in the drawer; the path back from it is `ts-0284-xk`.
