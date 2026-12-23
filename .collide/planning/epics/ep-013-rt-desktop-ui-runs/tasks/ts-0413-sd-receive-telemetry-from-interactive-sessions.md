---
id: ts-0413-sd
kind: task
status: ready
title: "Receive telemetry from interactive sessions"
owners: []
links: []
---

## Goal

Serve the OTLP receiver that `host/src/otlp.rs` declares (0.2, 0.13; R5).

## Success criteria

- It listens on `127.0.0.1` only (`lsof`) and refuses a foreign `Host`, a missing or wrong run token, and a body over
  the cap.
- Records are kept by session, run and phase, with the account's identity dropped before anything is stored.
- A user's own `OTEL_EXPORTER_OTLP_ENDPOINT` is seen before the strip, and the preview names it.

## Tests

- One test per refusal over a real socket; a search of the store for a seeded identity.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
- An HTTP dependency is the owner's to approve; check first what `egress_proxy.rs` or an existing crate covers.
