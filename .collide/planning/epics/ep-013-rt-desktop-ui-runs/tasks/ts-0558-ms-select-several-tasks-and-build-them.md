---
id: ts-0558-ms
kind: task
status: active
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

### Progress (2026-12-27)

- Added pure selection and ordering helpers in `app/src/tasks/selection.ts` (`toggleSelection`, `rangeSelection`, `buildGroupPreview`) with unit tests in `app/test/task-selection.test.ts`.
- Added `app/src/tasks/GroupBuildBar.tsx` ("Build these N tasks…" and "Clear the selection").
- Remaining: wire Cmd/Ctrl/Shift/keyboard selection into board/run-order/graph views, build the group launch dialog, and connect to the daemon group RPC from `ts-0467-ym`.
