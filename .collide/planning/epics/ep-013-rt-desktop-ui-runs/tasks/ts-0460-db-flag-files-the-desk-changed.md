---
id: ts-0460-db
kind: task
status: done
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
- Dogfooded via `collide/review-agy` (`run-1798629936058-300`, `3669d551`); c1–c2 both met. Verified: `desk_watch`+`desk::`+`promote_ruling` lib tests 11/11, `collide-host --test desk_watch` 29/29, `names: ok`.
