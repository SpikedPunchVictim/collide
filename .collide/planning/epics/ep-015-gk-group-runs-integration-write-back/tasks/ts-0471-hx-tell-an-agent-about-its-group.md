---
id: ts-0471-hx
kind: task
status: ready
title: "Tell an agent about its group, and run a group as one"
owners: []
links:
  - { type: blocked-by, to: ts-0469-gy }
---

## Goal

Build the modes `per_task` and `whole`, with `COLLIDE_GROUP` and the brief (revisions 21 and 25).

## Success criteria

- The group's name, kind, source handle, tasks in order with status, which are this run's, and what earlier tasks
  landed as reach the agent.
- `whole` is one run on one branch, with one test, one review and one landing; each task's status moves.
- A workflow lists the modes it takes, the first its default, and an entry offers only those.

## Tests

- The brief's snapshot; a whole group landed and one refused.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
- The list form of `group:` is this item's decision: write it here.
