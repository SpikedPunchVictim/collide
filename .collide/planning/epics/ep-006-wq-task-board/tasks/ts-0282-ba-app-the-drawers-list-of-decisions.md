---
id: ts-0282-ba
kind: task
status: ready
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
