---
id: ts-0392-wd
kind: task
status: active
title: "Keep a run's questions where the board says"
owners: []
links:
  - { type: blocked-by, to: ts-0391-ep }
---

## Goal

Build `questions.keep` with its values `notes`, `items`, `local` and `none` (0.7, 0.8).

## Success criteria

- At each value an `ask_human`, a `human` phase and a follow-up question end up in the task's notes (a comment on a
  fake GitHub issue), as linked `qu-` items with their answers, in the store, or nowhere once the run ends.
- A source with no operation for the value keeps them `local`, and Settings says so.
- A pack with `questions: ask` raises one Queue item per board, and the answer goes to the user's file.

## Tests

- One test per value and source; an unanswered question at the run's end.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
- Merged from `run-1798654014530-854` (`7f04dd8f`, `c2` and `c3` `met`). Kept `active` for `c1` follow-up gaps: (1) at `questions.keep: none`, a follow-up `qu-` item written via `task.apply(create, kind="question")` is not deleted on run end (only the `run_questions` SQLite row is deleted); (2) `none` run-end deletion is tested via `store.delete_run_questions` directly instead of ending a run through the daemon lifecycle (neither `local` nor `none` has a `holds.rs` run-lifecycle test).
