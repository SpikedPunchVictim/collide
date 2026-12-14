---
id: ts-0324-rn
kind: task
status: done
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

### Built

- `host/src/cache_handoff.rs` (exported in `host/src/lib.rs`, wired into `FileRuns::queue_items` in
  `host/src/file_run.rs`):
  - `CacheWindowTracker` & `cache_window_since`: tracks 1-hour prompt-cache TTL (`PROMPT_CACHE_TTL_SECS = 3600`,
    warning threshold `600s`) and projects `CacheWindow` onto waiting run-scoped Queue items (`permission`,
    `network_host`, `review`, `budget`, `usage_limit`, `ask_human`).
  - `build_cold_handoff_note`: deterministic Markdown handoff builder (zero LLM calls) bundling task key/goal,
    branch diff summary, prior phase outcomes, waiting question, and owner answer.
- `app/src/loop/CacheCountdown.tsx` & `app/src/loop/Queue.tsx`: added `CacheBadge` (warm / `<10m` destructive
  expiring warning / cold), `ColdResumeToggle` (defaulting expired review re-prompts to fresh session handoff with
  option to resume full transcript), and `formatColdReprompt`.
- Verified with `collide-host` `cache_handoff::tests`, `app/test/cache-countdown.test.tsx` + `loop-view` +
  `style-scan`, `pnpm typecheck`, and `pnpm check`.
