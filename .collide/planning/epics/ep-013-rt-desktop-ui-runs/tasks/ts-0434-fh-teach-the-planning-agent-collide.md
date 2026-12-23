---
id: ts-0434-fh
kind: task
status: ready
title: "Teach the planning agent Collide, and where an idea goes"
owners: []
links:
  - { type: blocked-by, to: ts-0433-fz }
---

## Goal

Give Plan… its charter and `collide guide plan` (notes 36 and 37).

## Success criteria

- The launch carries the charter, still in the system prompt after a scripted `/compact`. It names the proposal, the
  person-only operations and the topic.
- `collide guide plan` prints from the CLI's own table, and a test fails when a planning command is added without it.
- A scripted in-scope idea becomes an Unsorted feature, an out-of-scope one a private follow-up, and a choice a
  question in "Decisions needed".

## Tests

- The three scripted ideas; the guide's table test.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
- Moved up to follow the Desk (owner, 2026-12-23): both need the same live chat.
