---
id: ts-0432-ew
kind: task
status: ready
title: "Run a spike as a workflow in a private proposal"
owners: []
links:
  - { type: blocked-by, to: ts-0384-pb }
  - { type: blocked-by, to: ts-0393-nn }
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Build `collide/plan/spike`: pre-register with a kill criterion, run, verify, decide and write back.

## Success criteria

- A `human` phase approves the pre-registration, which writes `preregistered:`; a later edit shows as an amendment.
- The decide phase shows the record and the result beside the kill criterion, and writes the record's Decision
  section, marked `human:<date>`.
- Nothing appears in `git status`, and the proposal reopens where it stopped after an app and daemon restart.

## Tests

- The workflow end to end with the fake adapter.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
