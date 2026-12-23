---
id: ts-0362-mp
kind: task
status: ready
title: "Write the pack files of `collide/review`"
owners: []
links:
  - { type: blocked-by, to: ts-0361-yk }
  - { type: blocked-by, to: ts-0350-aq }
---

## Goal

Give the built-in pack what its `review` table names: the reviewer, adjudicator and fixer roles, their prompts, the
decision script and the acceptance phase, in the shape of revision 35.

## Success criteria

- `packs/collide/pack.yaml` declares build, review, adjudicate, fix, the closing fix and acceptance, and loads with no
  unresolved name.
- The decision script calls the rules of `core/src/review_loop.rs` or is held to them by a test, one per row of the
  decide table.
- The reviewer is `readOnly`, and its report's required sections are declared.

## Tests

- The pack check; the table test; prompt snapshots.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
- `docs/REVIEW_STRATEGY_BEST_PRACTICES.md` is the guide. The words of the prompts are shown to the owner before they
  are called done.
