---
id: qu-0002-ag
kind: question
status: open
run: "run-1798052581513-0"
options: ["keep","warn","rerun"]
recommended: "warn"
suggest: "keep"
title: "After a rewind past a finished phase, what should resume do?"
owners: []
links:
  - { type: raised-by, to: ts-0399-wn }
---

## Question

ts-0399-wn added run.rewind (host/src/file_run/rewinding.rs). It moves only the branch: the run stays paused in its current phase, the agent session keeps its memory of the undone work, and the stored phase heads are unchanged. So rewinding past a finished phase and then resuming runs only the current phase, and the finished phase is not run again. Decide: keep = leave it (the person decides what to do with the branch); warn = keep the behaviour and say so in the confirm dialog; rerun = move the workflow back to the phase of the checkpoint, with a fresh session.

## Decision
