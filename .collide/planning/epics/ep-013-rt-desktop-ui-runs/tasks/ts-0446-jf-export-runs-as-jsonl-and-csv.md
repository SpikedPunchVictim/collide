---
id: ts-0446-jf
kind: task
status: done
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
- Dogfooded via `collide/review-agy` (`run-1798634424787-734`, `4fa2d9b7`); c1–c3 all met. Verified: `app_actions`+`call_cli` 12/12 (incl. `cache_handoff`), `app/src-tauri --test rpc` 62/62, `names: ok`, `@collide/app` typecheck + `runs-export`/`button-words`/`owner-methods` 49/49, live Chrome JSONL/CSV download + CSP check.
