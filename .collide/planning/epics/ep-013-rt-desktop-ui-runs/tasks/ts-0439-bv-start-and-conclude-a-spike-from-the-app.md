---
id: ts-0439-bv
kind: task
status: ready
title: "Start and conclude a spike from the app"
owners: []
links:
  - { type: blocked-by, to: ts-0432-ew }
  - { type: blocked-by, to: ts-0433-fz }
---

## Goal

Build Spike… (0.11; revision 24).

## Success criteria

- Spike… on a question makes a `planned` spike linked `informs` to it. The drafted pre-registration is locked once
  approved.
- The agent's `conclude` is refused, and the panel's Conclude writes it.
- After accept the spike's `out/` files are in the main checkout's spike folder and not committed.

## Tests

- The fake adapter end to end.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
