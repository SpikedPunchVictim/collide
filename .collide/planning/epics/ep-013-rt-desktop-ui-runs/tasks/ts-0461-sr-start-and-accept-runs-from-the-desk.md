---
id: ts-0461-sr
kind: task
status: ready
title: "Start runs from the Desk, and confirm what it asks"
owners: []
links:
  - { type: blocked-by, to: ts-0459-nj }
---

## Goal

Let the Desk act through the CLI, with the person's click where one is needed.

## Success criteria

- `collide run` from the Desk starts a run labelled "from the Desk" and highlighted on the Overview.
- `accept` from the Desk waits as a one-click Queue confirmation, names the run, and applies only on the click.
- A confirmation whose run changed since is refused, not applied.

## Tests

- The fake adapter scripting both; the stale confirmation.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
- Moved up to follow Tracks (owner, 2026-12-23). It confirms today's accept; `ts-0389-zu` later changes what accept
  does.
