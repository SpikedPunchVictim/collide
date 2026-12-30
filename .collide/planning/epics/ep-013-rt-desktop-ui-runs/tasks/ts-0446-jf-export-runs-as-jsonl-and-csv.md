---
id: ts-0446-jf
kind: task
status: active
title: "Export runs as JSONL and CSV"
owners: []
links:
  - { type: blocked-by, to: ts-0442-er }
---

## Goal

Let a person take the data out.

## Success criteria

- The export of a filtered set of runs holds each figure shown, with its unit and whether it was measured or reported.
- JSONL reads back to the same values. CSV cells that start with a formula character are made safe.
- It holds no prompt, reply or tool text, checked with seeded strings.

## Tests

- The round trip; the seeded search; the formula cell.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.
