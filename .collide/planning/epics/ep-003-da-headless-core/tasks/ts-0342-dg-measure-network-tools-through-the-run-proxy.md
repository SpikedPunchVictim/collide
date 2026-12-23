---
id: ts-0342-dg
kind: task
status: ready
title: "Measure git, curl, python and node through the run's proxy"
owners: []
links: []
---

## Goal

Measure how the tools a run uses reach the network when only Collide's egress proxy is reachable (S14 Q5 and Q9), so
the profile and the hosts list rest on numbers.

## Success criteria

- A spike record answers, each claim labelled measured, inferred or unmeasured: `git` over HTTPS, curl, python, and
  node `fetch` with and without `NODE_USE_ENV_PROXY=1`, through the proxy with direct HTTPS and DNS denied; a raw
  socket is refused.
- The same set is measured with an upstream proxy behind Collide's.
- The record says whether any process needs DNS (Q9), and the plan's Stage 3f text is corrected where the result
  differs.

## Tests

- The spike's scripts run from a clean checkout and print their measurements. No model is called.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3f: Whole-process containment.
- Reuse the unrun scripts of S14 and `host/src/egress_proxy.rs`. The scripts call curl: a person whose agent settings
  deny it runs that part.
