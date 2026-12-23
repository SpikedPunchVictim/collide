---
id: ts-0437-ay
kind: task
status: ready
title: "Show how ready a plan is"
owners: []
links:
  - { type: blocked-by, to: ts-0433-fz }
---

## Goal

Build the Plan… panel: Readiness checklist, coverage map, Decision log and Assumption ledger (0.11; revision 18).

## Success criteria

- Each Readiness line matches a fixture, and every line is computed from files, not by a model.
- Lines marked as advice never stop a move to `proposed`.
- The Decision log and the ledger link to their items.

## Tests

- The panel over a ready, a half-ready and an empty proposal.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
