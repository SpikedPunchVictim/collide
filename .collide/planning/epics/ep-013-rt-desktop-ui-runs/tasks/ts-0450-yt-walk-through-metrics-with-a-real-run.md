---
id: ts-0450-yt
kind: task
status: ready
title: "Walk through metrics on a real run (owner)"
owners: []
links:
  - { type: blocked-by, to: ts-0445-gd }
  - { type: blocked-by, to: ts-0446-jf }
  - { type: blocked-by, to: ts-0447-mw }
  - { type: blocked-by, to: ts-0449-mg }
  - { type: blocked-by, to: ts-0401-cj }
---

## Goal

The owner checks Stage 9c.

## Success criteria

- S6 scenario 6 passes as a browser spec with the fake adapter.
- The finished run of scenario 1 shows tokens, cache hit rate, CPU time, peak memory, disk and its context findings.
- Every Stage 9c criterion names its test, in a table here; the walkthrough is owner judgement.

## Tests

- The scenario's spec.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.
- The owner's item. It uses a run that exists, so it needs no new spend.
