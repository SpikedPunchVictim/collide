---
id: ts-0345-kv
kind: task
status: ready
title: "Ask the person about an unknown host the shim's proxy sees"
owners: []
links:
  - { type: blocked-by, to: ts-0344-cc }
---

## Goal

Let a contained command's unknown host reach the host card of Stage 3e. The shim cannot ask the daemon anything today,
so this adds one message to the shim protocol.

## Success criteria

- With a person present, an unknown host waits on the card; Allow for this run lets the next connection through, for
  every shim of that run.
- With presence absent, it is refused with a 403 that names the host and the rule, and is recorded.
- Revoke on the Overview applies to a live shim.

## Tests

- Shim protocol round trip; the proxy waiting on a fake decider; allow, refuse and revoke against a local fake server.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3f: Whole-process containment.
- `HostDecider` in `host/src/egress_proxy.rs` is the seam. The shim protocol is versioned: an older shim must still
  answer.
