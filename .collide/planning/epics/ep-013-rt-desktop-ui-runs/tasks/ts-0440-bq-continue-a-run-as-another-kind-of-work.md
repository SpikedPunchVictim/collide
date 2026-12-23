---
id: ts-0440-bq
kind: task
status: ready
title: "Continue a run as another kind of work"
owners: []
links:
  - { type: blocked-by, to: ts-0439-bv }
  - { type: blocked-by, to: ts-0388-ex }
---

## Goal

Build Continue as… (0.11; revision 24).

## Success criteria

- Continue as Spike writes the spike's record in the handoff turn, and the new run resumes the same session in the
  same worktree.
- The old run ends `continued`, with no Review item and no `on_end` operations; the reaper keeps the worktree while
  the spike is open; the old task's status is unchanged and the two are linked.
- An adapter without resume starts fresh with the handoff as its first prompt. A session over the size threshold shows
  the warning.

## Tests

- The fake adapter with and without resume.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
