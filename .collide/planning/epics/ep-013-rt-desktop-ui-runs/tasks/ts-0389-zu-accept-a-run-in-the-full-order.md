---
id: ts-0389-zu
kind: task
status: ready
title: "Accept a run in the full order, with its points and gates"
owners: []
links:
  - { type: blocked-by, to: ts-0374-fm }
  - { type: blocked-by, to: ts-0368-qu }
  - { type: blocked-by, to: ts-0351-ky }
---

## Goal

Give accept the order of 0.4: the merge check, the `before_*` points of the source and of the run's task files,
`run.before_integrate`, integrate, `run.after_integrate`, the source's operations, then `record`.

## Success criteria

- A task file set to `in_review` in the worktree fires `task.before_status: review`. A refusing gate leaves the base
  ref unchanged (`git log`), and the Queue says why. A `done` gate refuses before anything merges.
- An accept that would conflict goes to the Queue, and no checkout changes (`git status`).
- An integrate that edits the agent tool's config, and the next run that would load a changed working-copy pack, each
  wait for an acknowledgement.

## Tests

- Order recorded by a fixture pack; each refusal; a kill at each step.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
