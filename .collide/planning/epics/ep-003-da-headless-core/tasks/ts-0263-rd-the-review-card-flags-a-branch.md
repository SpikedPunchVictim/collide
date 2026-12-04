---
id: ts-0263-rd
kind: task
status: ready
title: "The review card flags a branch that moved"
owners: []
links:
  - { type: blocked-by, to: ts-0258-ue }
---

## Goal

A run's review card shows the red line of mock note 77 when the run's record has ref findings (`ts-0258-ue`:
`RunRecordResult.ref_findings`). The owner approved the card as drawn (2026-12-04), with the sentence that does not
say the run moved the branch: Collide cannot tell the run's moves from the person's.

## Success criteria

- On the Queue's review item (`app/src/loop/Queue.tsx`, `ReviewItem`) of a run whose record has findings, a red line
  under the changed-files line, one sentence a finding:
  - moved: "Branch `main` moved while this run worked, and Collide did not move it. It was at `3f2a91c` at launch and
    is at `8d04e7b` now. If you did not move it either, the run did. Check before you accept." A tag says "Tag".
  - created: "Branch `x` was made while this run worked, and Collide did not make it. If you did not make it either,
    the run did. Check before you accept."
  - deleted: "Branch `x` was deleted while this run worked, and Collide did not delete it. If you did not delete it
    either, the run did. Check before you accept."
  - more: "N more branches and tags changed."
  - not checked: "Collide could not check the other branches and tags: <reason>." with the record's reason.
- Names show without `refs/heads/` or `refs/tags/`, as code, and as the person's own text (nothing read as markup).
  Ids are 7 characters.
- Accept, Send back and Discard stay. Under Accept: "Still yours. The flag stays on the run's record."
- A run with no findings shows the card as today.

## Tests

Write these first:

- unit: the sentence of each finding kind, a branch and a tag, the short ids, a name with markup in it shown as
  written, and no line for an empty list;
- browser (the fake-owner specs): a review item whose run record has a moved `main` shows the line and keeps Accept.

## Notes

- `RefFinding` and `RunRecordResult` in `packages/pack-sdk/src/generated/`; how the card gets the run's record is the
  builder's choice (the record call the card already makes, or one when the item shows), stated in the item.
- Mock: `gMovedHtml` in `docs/mockups/board.html` (note 77).
