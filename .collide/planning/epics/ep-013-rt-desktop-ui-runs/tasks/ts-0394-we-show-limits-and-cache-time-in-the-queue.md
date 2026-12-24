---
id: ts-0394-we
kind: task
status: ready
title: "Show usage limits, cache time and blocked prompts on the Overview"
owners: []
links:
  - { type: blocked-by, to: ts-0388-ex }
---

## Goal

Make waiting cost visible and let a limit pass with no click.

## Success criteria

- A usage limit shows its reset time, and the run resumes after it unasked.
- A waiting run shows how long its cache lives and what a resume would cost to write.
- A prompt a user hook blocked shows the hook's message.

## Tests

- A fake clock over the reset; view tests for warm, soon cold and cold.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
- The queue kinds and `CacheWindow` exist. Start from what already shows.
