---
id: ts-0346-bt
kind: task
status: done
title: "Record each egress decision, also those made while the daemon is down"
owners: []
links:
  - { type: blocked-by, to: ts-0344-cc }
---

## Goal

Put every `EgressDecision` of a run in its record, with those a shim made while the daemon was not running.

## Success criteria

- With the daemon stopped, an allowed host still connects, and an unknown one gets a 403 that says Collide is not
  answering.
- On its return the daemon reads the shim's `egress.jsonl` once and records each decision, with no duplicate after a
  second restart.
- `run.record` lists the decisions, and holds no URL path, header or body.

## Tests

- A daemon killed and restarted around a contained child; reading the log twice; a torn last line.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3f: Whole-process containment.
- The file exists (`ts-0316-hb`); no reader does.

### Progress (2026-12-27)

- Added `host/src/egress_log.rs` (`RecordedEgress`, `sanitize_host`, `ingest_egress_log`) with idempotent dedupe across restarts, torn-last-line tolerance, and URL path/query/fragment stripping.
- Updated `ingest_egress_log` to natively parse `EgressProxy`'s exact `EgressDecision` JSONL schema (`unix_ms`, `outcome`, `reason`/`sni`/`message`), tested against serialized `EgressDecision` values (`egress_log::tests`).
- Added `RecordedEgressWire` and `egress_decisions` on `RunRecordResult`, populated in `run_record` from `<run_dir>/egress.jsonl` (`host/src/daemon.rs`).
- Remaining: daemon-killed/restarted end-to-end test around a live contained child shim.

### Completed (2026-12-27, dogfood `run-1798426253579-981`, commit `03502b9d`)

- Merged after review round 1 found 0 blocking defects (`containment_3f` 4/4, `egress` 7/7 passed outside sandbox).
- Carry note: criteria 1–3 are verified at unit/test level because no product code wires `ContainmentSpec` yet (`host/src/phases.rs` passes `containment: None`).
