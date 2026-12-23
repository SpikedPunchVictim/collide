---
id: ts-0535-ym
kind: task
status: ready
run: "run-1798057002831-0"
suggest: "fold:ts-0372-qr"
title: "Record the workflow's on_start and on_end writes"
owners: []
links:
  - { type: raised-by, to: ts-0358-tu }
---

## Goal

IMPLEMENTATION_PLAN.md 0.10 says workflow ops record automatically. In host/src/daemon.rs move_task only the move to done goes through write_and_commit (line lock, busy root, commit). The other moves (on_start, on_end, on_discarded) call source.apply directly: they ignore a busy root and leave the task file uncommitted.

## Success criteria

Each workflow task write holds the line lock, waits in the Queue while the root is busy, and ends in one commit of the files it reported. A host test covers on_start.

## Tests

## Notes
