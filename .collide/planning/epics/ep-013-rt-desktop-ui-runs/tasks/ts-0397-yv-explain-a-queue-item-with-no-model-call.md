---
id: ts-0397-yv
kind: task
status: ready
title: "Explain a Queue item with `i`, with no model call"
owners: []
links:
  - { type: blocked-by, to: ts-0393-nn }
---

## Goal

Build the Queue's context view (0.11, part L).

## Success criteria

- `i` opens it for every kind, built from the transcript, the corpus, the rules and the store. The fake adapter counts
  zero model requests.
- Collide's facts come first; the agent's words are escaped and marked as the agent's; a path outside the worktree is
  flagged.
- It says how often the same thing was asked before and what was answered.

## Tests

- A case per kind; hostile text. `queue.context` is served today: extend it.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
