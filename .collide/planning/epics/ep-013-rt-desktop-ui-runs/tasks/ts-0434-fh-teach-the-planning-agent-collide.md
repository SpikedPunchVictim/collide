---
id: ts-0434-fh
kind: task
status: active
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

### Progress (2026-12-27)

- Added `PLAN_CLI_COMMANDS`, `guide_plan_text`, `planning_charter`, and `route_idea` in `host/src/plan_session.rs` (`plan_session::tests` passed).
- Wired `collide guide plan` in `host/src/bin/collide.rs`.
- Remaining: wire `planning_charter` into the planning session launch line and run scripted three-idea integration test.

### Progress (2026-12-28)

- The launch already carried the charter (ts-0433-fz). It now names all five person-only operations and how to file a follow-up.
- `collide guide plan` lists `resolve`, `accept`, `defer`, `sections`, `renameSection` and the follow-up. `packs/plan/test/guide-plan.test.ts` fails when the plan source declares an op the table lacks.
- `route_idea` is gone. The three ideas run through the CLI in `host/tests/task_cli_plan.rs`, and `host/tests/desk.rs` covers the charter after `/compact` and on resume.
