---
id: ts-0358-tu
kind: task
status: ready
title: "Finish `record`: the busy root, the wait and the exact files"
owners: []
links: []
---

## Goal

Finish `record` (0.5, 0.8). The commit of touched files, the ref check and the line lock are built (`ts-0317-qn`).

## Success criteria

- A `setStatus` at the board root followed by Record makes one commit with exactly the task file and what its provider
  regenerated. An unrelated edit stays uncommitted.
- Two calls on one root run one after the other.
- A root in the middle of a rebase or merge waits, and the caller is told why. A root off its ref is refused.

## Tests

- Host tests on real git repos for each case, with an unrelated dirty file present.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
