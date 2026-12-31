---
id: ts-0530-sh
kind: task
status: active
title: "Let an agent read the files it made in its own temporary folder"
owners: []
links: []
---

## Goal

An agent that takes a screenshot to check its work writes it to its temporary folder, and reading it back asks the
person. With nobody at the screen the run stops there: the dogfood run of `ts-0495-gm` waited for hours on a read of
its own `/tmp/claude-501/shot.png` (2026-12-23).

## Success criteria

- A run has a temporary folder of its own that its commands are pointed at, and reading, writing and editing there
  asks nobody.
- That folder is the run's alone: another run's folder, and the rest of the shared temporary folder, still ask.
- It is removed with the run's worktree.

## Tests

- Through the daemon: a write by a command and then a read by the agent in that folder makes no Queue item, and a read
  of another run's folder does.

## Notes

- Find first where Claude Code points `TMPDIR` when its commands are contained: the path above is its own choice.
