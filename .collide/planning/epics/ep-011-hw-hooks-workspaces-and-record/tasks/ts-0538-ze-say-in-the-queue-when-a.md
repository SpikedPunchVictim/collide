---
id: ts-0538-ze
kind: task
status: ready
run: "run-1798057002831-0"
suggest: "keep"
title: "Say in the Queue when a written task could not be committed"
owners: []
links:
  - { type: raised-by, to: ts-0358-tu }
---

## Goal

host/src/daemon.rs commit_write only logs a failed commit (a git hook refusing it, or the root changing between check and commit). The write is made, the file stays uncommitted, and no person is told.

## Success criteria

A failed record shows in the Queue with the reason and the files left uncommitted.

## Tests

## Notes
