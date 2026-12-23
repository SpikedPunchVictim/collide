---
id: ts-0549-mn
kind: task
status: ready
title: "Mention a task, run or file in a chat with @"
owners: []
links:
  - { type: blocked-by, to: ts-0545-ch }
---

## Goal

Point at a thing without looking up its id.

## Success criteria

- Typing @ opens a list of tasks, runs and files that narrows as the person types. The keyboard is enough to use it.
- What is picked shows by name in the message, and opens on a press. The agent gets its id or path.
- An @ inside a word, such as an email address, opens nothing.

## Tests

- Unit tests for when the list opens and how it narrows. Browser cases: pick by keyboard; what is sent.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. Agreed by the owner on 2026-12-23 as a later addition to the shared chat.
