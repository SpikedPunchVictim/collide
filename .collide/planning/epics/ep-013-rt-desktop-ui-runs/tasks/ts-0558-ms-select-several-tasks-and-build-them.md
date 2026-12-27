---
id: ts-0558-ms
kind: task
status: done
title: "Select several tasks and build them"
owners: []
links:
  - { type: blocked-by, to: ts-0467-ym }
---

## Goal

On the Tasks page a person selects several tasks and starts building them with one button (owner, 2026-12-23).

## Success criteria

- Command-click (Control-click elsewhere) adds or drops a task. Shift-click takes all from the last one to this. It
  works on the board, the run order and the graph, and by keyboard.
- A bar says how many are selected, with "Build these N tasks…" and "Clear the selection". Escape clears it too, and a
  plain click opens the task as before.
- The button opens one window: the tasks in the order they will run, what each waits for, the workflow, who builds, how
  many at the same time, and one spending cap for all.
- A task that is done or being worked on is left out, and the window says so. When a task waits on one that is not
  selected, the window names it and offers to add it.

## Tests

- The order and what is left out, as plain functions.
- One browser case: select with both keys, build, see the runs start.

## Notes

- `ts-0467-ym` runs the group. Until then the app can start one task at a time.
- Drawn in `docs/mockups/board.html`, Tasks.

### Built (2026-12-27)

- Added `app/src/tasks/selection.ts` (`toggleSelection`, `rangeSelection`, `buildGroupPreview`), `app/src/tasks/GroupBuildBar.tsx`, and `app/src/tasks/GroupBuildDialog.tsx` (ordered ready tasks, left-out non-ready note, unselected blockers with Add button, workflow, concurrency cap, spending cap, wired to `group.start`).
- Wired Cmd/Ctrl/Shift multi-select and Escape-to-clear into `app/src/tasks/CardButton.tsx` and `app/src/tasks/TasksPage.tsx`.
- Tests: `app/test/task-selection.test.ts` and `pnpm -r typecheck` passed.
