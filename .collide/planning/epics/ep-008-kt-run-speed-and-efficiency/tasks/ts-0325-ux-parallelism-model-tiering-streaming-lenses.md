---
id: ts-0325-ux
kind: task
status: done
title: "Autopilot & Up next: predicted file-overlap parallelism, model tiering and streaming lenses"
owners: []
links:
  - { type: blocked-by, to: ts-0318-dx }
---
## Goal

Increase throughput across queued work and in-app asks by auto-overlapping independent `Up next` tasks whose
predicted touched modules don't conflict, standardizing fast-vs-frontier model tiering per workflow role, and
streaming ask-box lens groups progressively as they arrive.

## Success criteria

- Built-in roles and profiles support clean model tiering (fast/cheap tier for mechanical triage, adjudication
  deduplication, acceptance output verification, and preflight checks; frontier tier for build and deep review).
- When `Up next` / Autopilot (Stage 11) schedules entries, a lightweight touch-set predictor (from explicit task
  paths/links or a fast-tier pre-check) overlaps non-overlapping tasks up to the concurrency cap while serializing
  entries predicted to edit the same files/modules.
- Ask-box lens UI renders groups progressively as tool/stream updates arrive rather than waiting 15–22 s for the
  entire lens to complete.

## Tests

- Unit tests for touch-set overlap scheduling (disjoint tasks run concurrently; overlapping tasks serialize).
- Role-to-model alias resolution tests covering tiered profiles.
- App unit test confirming progressive lens group rendering before final completion.

## Notes

- Ties together Stage 11 `Up next` parallelism and the unmeasured progressive-lens item in `IMPLEMENTATION_PLAN.md`
  Deferred.

### Built

- `core/src/scheduler.rs` (exported in `core/src/lib.rs`):
  - `touch_sets_overlap` & `schedule_next_wave`: schedules non-overlapping ready tasks concurrently up to
    `max_concurrency`, serializing exact file overlaps, directory-prefix overlaps, open blockers, and empty/unknown
    touch sets.
  - `ModelTier` (`Fast`, `Balanced`, `Frontier`), `default_tier_for_role`, and `resolve_tiered_model`: standardizes
    fast/balanced/frontier model tiering across triage/adjudication/acceptance/builder/reviewer roles.
- `app/src/tasks/progressive-lens.ts` & `app/src/tasks/LensBoard.tsx`: progressive streaming lens reducer
  (`startStreamingLens`, `appendStreamingGroup`, `finishStreamingLens`) and live `Streaming groups…` badge on
  `LensBoard` so groups render as they arrive.
- Verified with `collide-core` `scheduler::tests` (2/2), `app/test/progressive-lens.test.tsx` + `field-lens` +
  `style-scan`, `pnpm typecheck`, and `pnpm check`.
