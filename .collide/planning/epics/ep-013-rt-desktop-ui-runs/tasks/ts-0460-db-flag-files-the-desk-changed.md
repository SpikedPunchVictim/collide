---
id: ts-0460-db
kind: task
status: review
title: "Flag files the Desk changed in the main checkout"
owners: []
links:
  - { type: blocked-by, to: ts-0459-nj }
---

## Goal

Check the main checkout at the end of each Desk turn.

## Success criteria

- A changed file is flagged with its diff and left as it is.
- A `record` commit made during the turn, and the person's own earlier edits, are not flagged.

## Tests

- One test per case on a real repo.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
