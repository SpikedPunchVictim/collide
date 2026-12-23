---
id: ts-0424-ef
kind: task
status: ready
title: "Decide the next step, check the evidence and hand off"
owners: []
links:
  - { type: blocked-by, to: ts-0423-eg }
---

## Goal

Build the decision script, its gate and the end of the loop.

## Success criteria

- `workflow/next.ts` parses `**Next**` and returns `fix`, `close` or `stop`; an unreadable line is `error`, not
  `close`.
- The `iter-evidence` gate runs, and `unverified` holds the run.
- The builder hands off in the worktree. `on_end` sets category `review` only when the outcome is `closed`, and
  records.
- Each `ask_human` carries a cause from the pack's stop rules or a builder's stop-and-report.

## Tests

- One case per token and per malformed line.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 10: Orchard loop end-to-end.
