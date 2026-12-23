---
id: ts-0548-at
kind: task
status: ready
title: "Add files and pictures to a chat message"
owners: []
links:
  - { type: blocked-by, to: ts-0545-ch }
---

## Goal

Show the agent a picture or a file without leaving the box.

## Success criteria

- A file or picture can be dropped on the chat or pasted. It shows in the message with its name, and can be taken out.
- The agent can read what was sent, and nothing else beside it. A file outside the project is copied, not moved.
- Something the agent cannot take is refused before sending, with the reason.

## Tests

- Host: what the agent may read. Browser cases: drop, paste, take out, a refused file.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. Agreed by the owner on 2026-12-23 as a later addition to the shared chat.
