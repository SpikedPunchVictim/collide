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

### Built (2026-12-23)

- A run keeps whether the Desk started it (`from_desk`). The Overview says "From the Desk" on it, and tints its row while
  it is going. A run made by sending work back is not marked: the person started that one.
- `collide accept <run>` calls `run.ask_accept`, which leaves a `Confirmation` item naming the run
  (`host/src/file_run/accept_ask.rs`) and exits with 12. It waits for the click whoever asks, a terminal included, because a
  terminal may be another agent's. Only the app may answer it, and a run's agent may not ask.
- The item keeps the commit the run ended at. If that changed since, or the run has no review left, the click is refused
  and the item goes. A merge that git or the checkout refuses keeps the item, so the person can click again.
- Deciding the run on its own review drops the item.
- Follow-ups of the run that are still private are asked about first, as for an accept on the review.
