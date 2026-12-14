---
id: ts-0324-rn
kind: task
status: ready
title: "Queue: cache-expiry countdown and fresh-session handoff on cold resume"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

Avoid paying 20–80× cold-cache context rewrites and slow resumptions when a live run pauses in the Queue past
Claude's 1-hour prompt cache TTL by surfacing a countdown badge on Queue items and defaulting expired resumes to a
fresh session seeded with a deterministic handoff note.

## Success criteria

- Daemon tracks the last prompt-cache write timestamp for each live session and exposes `cacheExpiresAt` on Queue
  items and active runs.
- Queue UI displays a subtle countdown badge for warm paused runs (highlighting items with <10 minutes remaining so
  the user can answer before expiry).
- When resuming a run whose cache TTL has already elapsed, Collide offers (and defaults to) starting a fresh session
  seeded with a deterministic handoff note (task goal, git diff summary, prior tool/phase outcomes, open question,
  and the user's answer) with an option to resume the full transcript instead.

## Tests

- Daemon unit tests for cache-expiry timestamp tracking and cold-resume handoff note generation (no model call).
- App Vitest tests for the Queue countdown badge, warning threshold (<10m), and cold-resume mode toggle.

## Notes

- Implements the cold-cache lever evaluated in `docs/research/tokens-and-context.md` §2–§3.
