---
id: ts-0419-na
kind: task
status: ready
title: "Commit the Orchard pack in the Orchard repo (owner)"
owners: []
links:
  - { type: blocked-by, to: ts-0360-dv }
  - { type: blocked-by, to: ts-0384-pb }
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Move the pack to its home, `.collide/packs/orchard/` in the Orchard repo, and refresh Collide's fixture copy from it.

## Success criteria

- The owner commits the pack there; the commit is named here.
- Collide's fixture copy matches it, and a check or a script says when the two differ.
- The pack loads on that repo with no unresolved name.

## Tests

- The fixture's pack check, after the refresh.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 10: Orchard loop end-to-end.
- The Orchard repo is the owner's: a build agent prepares the files in Collide's fixture folder and never writes
  there.
