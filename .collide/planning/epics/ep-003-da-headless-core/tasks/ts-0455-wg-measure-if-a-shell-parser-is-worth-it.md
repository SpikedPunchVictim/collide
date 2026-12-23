---
id: ts-0455-wg
kind: task
status: ready
title: "Measure whether a shell parser would save asks"
owners: []
links:
  - { type: blocked-by, to: ts-0452-gb }
---

## Goal

Replay an agent's recorded asks and decide on a shell parser and keyed allows.

## Success criteria

- The record gives how many asks a parser and the keyed rule would each save, beside S15 E1's figures (1 and 6 of 70).
- With no real saving the item closes with "not built". With one, it proposes the crate to the owner and files the
  build item, whose test is the red-team corpus never being allowed.

## Tests

- The replay script over recorded asks.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3g: The policy engine for other agents.
- Needs recorded asks from another agent. Do not build the parser here.
