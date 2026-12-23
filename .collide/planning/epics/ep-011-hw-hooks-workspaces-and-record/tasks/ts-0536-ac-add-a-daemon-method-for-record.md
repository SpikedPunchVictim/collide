---
id: ts-0536-ac
kind: task
status: ready
run: "run-1798057002831-0"
suggest: "fold:ts-0387-wu"
title: "Add a daemon method for Record and run the pack record hook"
owners: []
links:
  - { type: raised-by, to: ts-0358-tu }
---

## Goal

host/src/record.rs record_touched can commit, but no owner method lets the UI press Record (task.apply refuses commit, host/src/daemon.rs task_apply), and the pack keys record.paths and record.script (core/src/pack.rs:166) are not used by any record path.

## Success criteria

A person can record the uncommitted task edits of a checkout through the daemon, is shown the files and why a busy root waits, and a pack with a record hook has it run under the line lock, limited to record.paths.

## Tests

## Notes
