---
id: ts-0394-we
kind: task
status: done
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

### Built (2026-12-27)

- Extended `describeCacheWindow` in `app/src/loop/CacheCountdown.tsx` to include `resume_cost` (USD) in warm, expiring, and cold states, and added `formatResetTime` showing reset time and automatic resume.
- Updated the generic `Item` card in `app/src/loop/Queue.tsx` to show `CacheBadge`, usage-limit reset time from `item.reset_ms`, and blocked-prompt hook messages from `item.detail ?? item.title`.
- Tests: `app/test/cache-countdown.test.ts` and `app/test/loop-view.test.tsx` passed.
