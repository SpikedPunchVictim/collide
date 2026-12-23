---
id: ts-0357-rk
kind: task
status: ready
title: "Store the spans, progress and metrics hooks and gates report"
owners: []
links:
  - { type: blocked-by, to: ts-0351-ky }
---

## Goal

Read a hook's and a gate's report file into the store, so later surfaces can show it. `collide report` and
`ReportCollector` exist; nothing stores their result for a run.

## Success criteria

- A shell script two processes below a hook reports a span that nests under the hook's, and one inside that span nests
  under it.
- A line without `t` and a 5 KB line are refused and counted; an open span is marked `unclosed`; the size and rate
  caps hold.
- Only the hook's own line can be the primary metric. A `metric` that claims tokens saved is labelled reported and
  changes no measured total.

## Tests

- The above through the daemon; two writers on one file; `collide report` outside Collide.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
