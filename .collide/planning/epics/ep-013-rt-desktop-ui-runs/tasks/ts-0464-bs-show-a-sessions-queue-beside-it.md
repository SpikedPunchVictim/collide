---
id: ts-0464-bs
kind: task
status: ready
title: "Show a session's queue beside it, and after a compaction"
owners: []
links:
  - { type: blocked-by, to: ts-0463-jg }
  - { type: blocked-by, to: ts-0411-kt }
  - { type: blocked-by, to: ts-0457-up }
---

## Goal

Draw the queue in the app and print it back after a compaction.

## Success criteria

- It shows beside each interactive session's window. An entry for a task shows a chip for each session on that task;
  each Comms row shows the count and the current entry.
- If S13 found that the `SessionStart` compact hook works, a compaction with the fake adapter prints the queue back.
  If not, the item says what is done instead.

## Tests

- Vitest for the chips and counts; the hook's output.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
