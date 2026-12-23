---
id: ts-0363-by
kind: task
status: ready
title: "Make `collide/review` review: rounds, fixes and acceptance"
owners: []
links:
  - { type: blocked-by, to: ts-0362-mp }
  - { type: blocked-by, to: ts-0365-ce }
  - { type: blocked-by, to: ts-0367-jn }
---

## Goal

Run the review loop in the daemon. Today `collide/review` runs one build phase whose prompt has an extra sentence
asking the agent to check its own work, while the preview names three phases (read in the code, 2026-12-23).

## Success criteria

- With scripted fakes, each row of the decide table is reached: a reversal asks; a blocking finding fixes, or asks at
  the budget; a closing fix runs at most once, and one that changed behaviour gets one more review; then acceptance.
- Round 2 leaving as many non-blocking findings as round 1 goes on to acceptance.
- Every finding ends in one destination, and the round record names `found_by` and `missed_in`.
- Reviewers start new sessions each round. A report missing a section is resumed once, then asks.
- "Allow N more rounds" raises the budget by N and fixes. An unmet acceptance item asks, with the list; all met ends
  the run `closed`.

## Tests

- Engine-through-daemon tests, one per criterion, with no real model.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
