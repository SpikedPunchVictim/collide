---
id: ts-0565-mn
kind: task
status: ready
title: "Keep the model each phase ran on"
owners: []
links: []
---

## Goal

A run says which model did each of its phases. `run.list` has a place for it (`instances[].model`) that is always empty:
`host/src/run_summary.rs` puts none there, though Claude names its model on every response.

## Success criteria

- A response's usage carries the model that gave it, as the agent names it. An agent that names none leaves it out.
- The store keeps it with the usage, and `run.list` and `run.get` give each phase the last model its own session ran on.
  A helper agent's model is not taken for the phase's.
- A store from before opens, keeps its runs, and shows no model for them.

## Tests

- The Claude session: the model of a response, and of a helper agent's. The store: kept, read and migrated.
- The summary: the last model of each phase, and none.

## Notes

- `ts-0566-rw` shows it. `ts-0562-us` and `ts-0563-sp` need it to compare models.
