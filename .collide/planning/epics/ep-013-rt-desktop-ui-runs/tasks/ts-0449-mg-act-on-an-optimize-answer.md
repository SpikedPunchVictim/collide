---
id: ts-0449-mg
kind: task
status: done
title: "Schedule or discuss an Optimize answer"
owners: []
links:
  - { type: blocked-by, to: ts-0448-az }
  - { type: blocked-by, to: ts-0411-kt }
---

## Goal

Let the person act on the options.

## Success criteria

- Two picks and Schedule file two tasks, each with its research and sources.
- Discuss opens a Comms session named for the step, run and phase, with what was seen in its notes.
- Bake-off is not shown before Stage 15.

## Tests

- Both paths with a fake agent; one browser spec.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.
- Where Schedule files a task is this item's decision: write it here.

### Decision: where Schedule files a task

Schedule files each picked Optimize option as a `kind: 'task'` item in the board's **`private`** root (`root: 'private'`)
via `task.create`, matching follow-ups (`host/src/follow_ups.rs`) and `Plan…` (`app/src/planning/usePlan.ts`), so
scheduling optimization ideas never dirties the shared planning tree or git checkout until the person chooses to keep
them.

- **Epic resolution**: resolved from `task.list` on the run's board — first the run's task's epic (`ep-NNN-xx`
  collection), falling back to the board's first `kind: 'epic'` item matching `^ep-[0-9]{3,}-[a-z]{2}$`. If no epic
  exists on the board, Schedule refuses with a message instead of creating a task.
- **Content**: `title` is `Faster <step>: <option.title>`; `goal` holds `option.how` and the run/phase/timings context;
  `notes` holds saving, effort, risk, timings, research metadata, summary, and deduplicated sources (`option.sources` +
  top-level `answer.sources`); `run` is set to the run id; `raisedBy` is set only when the run's task id matches a
  planning item id. Text is sanitized for `collide/plan`'s section rules (no `#`/`##` headings, no unclosed fences, no
  forbidden control characters, within 8000 chars).
- **Bake-off**: intentionally not shown before Stage 15.
- Dogfooded via `collide/review-agy` (`run-1798643848452-980`, `ec183759`; `r1b` tripped accidental `pnpm test` Playwright run so we fixed all 4 Neon R1 findings directly after merging: `r1-A-1` switch Comms to Desk, `r1-A-2` sanitize `onSend` follow-ups, `r1-A-3` close code fences after truncation, `r1-A-4` unique `optimizeOptionKeys`, plus moved `settingsOpen` above `discuss`). Verified: `@collide/app` typecheck + `optimize`/`desk-discuss`/`comms-kept` 28/28, Playwright `fake-optimize`+`fake-discuss`+`fake-comms-notes-dock` 12/12.
