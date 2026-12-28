---
id: ts-0562-us
kind: task
status: done
title: "Show usage across runs in the metrics sheet"
owners: []
links:
  - { type: blocked-by, to: ts-0394-we }
  - { type: blocked-by, to: ts-0442-er }
  - { type: blocked-by, to: ts-0564-sb }
---

## Goal

A person sees what their agents cost, what they got for it, and how close each limit is, over every project (owner,
2026-12-26).

## Success criteria

- The status bar shows today's cost and the tightest limit. Either opens Usage, a tab of the metrics sheet.
- Usage shows the limits first. Each says whether it lasts until its reset at this pace. An agent that reports no limit
  says so, and no figure is guessed.
- The person picks a range and a grouping: project, epic, workflow, phase or model; and cost, tokens or agent time.
- The totals are the cost, the cost per accepted run (runs thrown away included), the runs accepted, how many were
  accepted first time, and the wait for the person. Each is set beside the period before it.
- The chart's columns, the table under it and the totals are added up from the same rows, and agree.
- Cost says it is an estimate, and not what a subscription bills.
- The chart is read by mouse and by keyboard. Its colours pass the colour-blind and contrast checks in both modes.

## Tests

- The sums, the groupings and the pace of a limit, as plain functions over stored rows.
- A run across midnight, a run with no cost reported, and an empty store.
- One browser case: open it from the bar, change the range and the grouping, read a column by keyboard.

## Notes

- Drawn in `docs/mockups/board.html`, note 112. The rows are in `host/src/metrics_store.rs`.
- The Desk can answer from the same query.
- The ideas come from a GPL-3.0 usage monitor for another tool. Take no code from it.

### Progress (2026-12-27)

- Added `aggregateUsage` and `limitLastsUntilReset` in `app/src/runs/usage.ts` (groupings, cost per accepted run including discarded, first-time accept rate, limit pace forecast, empty store handling; `app/test/usage-metrics.test.ts` passed).
- Remaining: mount Usage tab in `StatusBar` metrics sheet, wire daemon usage query + bar cost/limit items, chart with keyboard navigation, and browser spec.

### Done (2026-12-28)

- Merged dogfood run `run-1798463489710-140` (`2defea72`, `c781e6ab`, `3e1f7fbf`, `7ca1f47d`, 9 phases / 3 rounds, ~$6.00) wiring `run.usage` daemon RPC (`host/src/usage_query.rs`, `host/src/metrics_store.rs`, `host/src/run_store.rs`, `host/src/store.rs`), `UsagePanel.tsx`, `useUsage.ts`, `StatusBar.tsx`, and `app/browser/fake-status-bar.spec.ts`.
- Fixed `r3-A-1` (emit `accepted`/`first_time` once on a settlement step at `merged_ms` in `host/src/usage_query.rs`; exclude settlement-only rows from `atLeast` in `app/src/runs/usage.ts`) and `r1-A-5` (shifted `--us4` to amber `#c27803`/`#e39d25` and adjusted `--us5` contrast in `app/src/index.css`).
- Carries: live check that real agent emits `utilization` limits; `r3-A-2` (`run.usage` rereads full history on run-list change); running Playwright `fake-status-bar.spec.ts` end-to-end.
