---
id: ts-0435-hk
kind: task
status: ready
title: "Run task hooks and checklists on writes from the app"
owners: []
links:
  - { type: blocked-by, to: ts-0373-fa }
  - { type: blocked-by, to: ts-0395-kk }
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Fire the task points for a person's own writes, and mark checklists in the drawer (0.10).

## Success criteria

- A gate that times out on a drawer write leaves it unapplied, naming the hook. An `after_status` hook that fails
  leaves the write and adds a Queue item.
- A suggested checklist item shows its evidence and does not satisfy the gate until a person marks it.
- An agent phase that edits a checklist state file, or a planning file's `status` or `by:` line, fails at phase end.
- A view with `queue: true` shows as a lane in the Queue; `waiting-on-me` uses it.

## Tests

- One test per criterion; the lane's reducer.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
