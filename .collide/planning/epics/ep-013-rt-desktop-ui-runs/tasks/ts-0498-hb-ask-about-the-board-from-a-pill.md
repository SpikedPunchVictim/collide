---
id: ts-0498-hb
kind: task
status: ready
title: "Ask about the board from a pill on the Field, and keep talking"
owners: []
links:
  - { type: blocked-by, to: ts-0494-tf }
---

## Goal

A second pill on the Field opens a conversation about the board (owner, 2026-12-23). "Can we focus on this feature" leaves
only that feature's tasks on the board, and the next words are about those tasks. Today "Describe what to show" answers
one request and forgets it.

## Success criteria

- The pill "Ask" is beside "Filters and epics", and opens a panel in the same place. One is open at a time.
- "Focus on <feature>" shows only that feature's tasks, as chips a person can edit or undo, with the count. When no epic
  or label says which tasks belong, the agent picks them, says why for each, and the person can add or take out one.
- What follows is read with the tasks in view and what was said before. "Whole board" ends the focus.
- What the words cannot do yet is said plainly, with the nearest thing that can be done.
- The agent here reads and arranges the board. It writes no file and starts no run.
- A conversation is kept for its board until the person clears it, and its cost shows.

## Tests

- Host: a second request holds the first one's words and the tasks in view; the tools stay the read-only ones.
- Browser cases with a fake agent: focus, a follow-up on it, a task taken out, undo, whole board.

## Notes

- IMPLEMENTATION_PLAN.md: 0.11 (the ask box; Describe what to show), Stage 6b. `app/src/ask/`.
- When the Desk is built (Stage 9e, `ts-0459-nj`), the panel becomes the Desk's, so there is one place to talk.
