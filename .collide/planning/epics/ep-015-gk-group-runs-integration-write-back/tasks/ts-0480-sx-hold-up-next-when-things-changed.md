---
id: ts-0480-sx
kind: task
status: ready
title: "Hold Up next when something changed while Collide was closed"
owners: []
links:
  - { type: blocked-by, to: ts-0469-gy }
  - { type: blocked-by, to: ts-0381-mj }
---

## Goal

Apply the catch-up of 0.2 to Up next.

## Success criteria

- With three entries, one task done elsewhere and the line's ref moved, the start takes that entry off, holds the list
  with a Queue item naming both, and starts nothing until the person resumes.
- A stop in which nothing under the list changed holds nothing.

## Tests

- Both cases, and a source that cannot be read.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
