---
id: ts-0379-wt
kind: task
status: ready
title: "Attach the worktrees an agent makes to its run"
owners: []
links:
  - { type: blocked-by, to: ts-0378-hc }
  - { type: blocked-by, to: ts-0354-dn }
---

## Goal

Notice a worktree an agent made with `git worktree add` and attach it as `adopted` (0.4; revision 22).

## Success criteria

- It is attached with its branch and diff. One made before the run is not, nor one a `create` hook is still making.
- With two live runs, `identify` decides; an answer that names neither run's task is ignored and counted; a timeout
  falls to the next rule.
- The baseline survives a killed daemon, and a worktree made meanwhile is attributed by `identify` or listed for a
  person.

## Tests

- Real git worktrees with fake agents, one test per rule.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
