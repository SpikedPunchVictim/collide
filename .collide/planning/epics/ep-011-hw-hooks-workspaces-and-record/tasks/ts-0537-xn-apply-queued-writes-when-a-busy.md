---
id: ts-0537-xn
kind: task
status: ready
run: "run-1798057002831-0"
suggest: "keep"
title: "Apply queued writes when a busy root becomes free"
owners: []
links:
  - { type: raised-by, to: ts-0358-tu }
---

## Goal

A write held because of a rebase or merge (host/src/write_guard.rs) is drained only when a phase ends, on Retry, or before the next write to that checkout (host/src/daemon.rs drain_checkout callers). Nothing notices that the rebase ended, so a done-marking and its commit can sit in the Queue until a person presses Retry.

## Success criteria

A queued write is applied within a short time after the rebase or merge ends, with no person action.

## Tests

## Notes
