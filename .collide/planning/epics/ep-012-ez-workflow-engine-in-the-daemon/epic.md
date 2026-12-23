---
id: ep-012-ez
alias: stage-8
kind: epic
status: ready
title: "Stage 8: Workflow engine in the daemon"
owners: []
links: []
---

## Goal

The daemon runs every workflow through the engine of `ts-0318-dx`: phases, decisions, rounds, gates, waits, fan-outs
and workspaces, tested with fakes.

## Success criteria

- Stage 8: Workflow engine (driven by fakes): every success criterion of that section in IMPLEMENTATION_PLAN.md holds
  (`ts-0361-yk` to `ts-0384-pb`).

## Notes

Split on 2026-12-23, the whole of each stage at once. The order inside a stage is its `blocked-by` links, then the id.
The order is provisional until the dogfood (`ts-0320-zv`) has measured where time goes; re-rank then, and keep every
item.
