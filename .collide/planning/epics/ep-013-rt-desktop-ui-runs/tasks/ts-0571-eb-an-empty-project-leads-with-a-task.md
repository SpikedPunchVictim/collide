---
id: ts-0571-eb
kind: task
status: done
title: "An empty project leads with what works"
owners: []
links: []
---

## Goal

A new project's first suggestion, "Plan it first: most people start here", is switched off and says "Arrives in Stage
9d". The first thing a person is told to do cannot be done.

## Success criteria

- "Start with a task" comes first and is the main choice. It takes the focus.
- Planning is not offered as a choice until it works, and no text names a stage of the plan.
- When planning works, the order is looked at again (`ts-0544-pc`).

## Tests

- Unit: what an empty project offers, and that each offered button is on. Browser: add the first task by keyboard.

## Notes

- From the UX review of the real app, 2026-12-26 (owner asked for the findings as tasks, 2026-12-27).
- `app/src/firstrun/EmptyBoard.tsx`. Drawn in `docs/mockups/board.html` (note 113; sample `empty`).

### Built (2026-12-27)

- Updated `app/src/firstrun/EmptyBoard.tsx` to lead with "Start with a task" as the primary focused choice, and removed the disabled "Plan it first" card and "Stage 9d" text.
- Updated and passed `app/test/first-run.test.tsx`.
