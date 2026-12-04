---
id: ts-0263-rd
kind: task
status: done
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

### Built

- `app/src/loop/ref-findings.ts` (new): `refFindingPieces(finding)` gives the sentence of one `RefFinding` as pieces
  (plain text, bold lead, or code), `piecesText` joins them with backticks around the code, and `FLAG_STAYS_WORDS` is
  the sentence under Accept. A name loses `refs/heads/` or `refs/tags/`; a tag says "Tag"; ids are cut to 7 characters.
- `app/src/loop/types.ts`: `RefFinding`, named from `RunRecord['ref_findings']`.
- `app/src/loop/Queue.tsx`: `RefFindings` draws one red line (a `role="note"` group labelled "Branches the run
  changed") a finding, with names and ids in `<code>` as React text, never as markup. `ReviewItem` shows it after the
  changed-files section and before the follow-ups, and shows `FLAG_STAYS_WORDS` under Accept when there are findings.
  A record with no findings, an empty list or no record shows the card as before.
- The card gets the findings from `record`, the `run.record` read it already makes for the cost. No new call, no
  Rust, no wire or generated change.
- Tests: `app/test/ref-findings.test.ts` (each kind, a branch and a tag, short ids, markup kept as written, one more
  and many more, not checked); `app/test/loop-view.test.tsx` "the line for a branch the run moved (ts-0263-rd)"
  (sentence under the files with the name as code, the three buttons and the caption, markup shown as text, one line
  a finding, nothing for no findings, an empty list or no record); `app/browser/fake-review-moved.spec.ts` (a moved
  `main` shows the line and Accept stays; a tag with markup in its name and a deleted branch), with `movedBranchWorld`
  in `app/test/support/worlds.ts`.
- Red at runtime: with `refFindingPieces` returning no pieces, all 10 tests of `ref-findings.test.ts` failed; with
  the card's `flagged` forced false, the 4 new `loop-view` tests that need the line and both browser specs failed.
  The "shows nothing for no findings" test is green before and after, as it guards the old card.

### Decisions for the owner

- **Where the line sits.** Under the changed-files list (and its "more" and folder lines), above a picked file's
  patch, so a long patch never pushes it down; when what changed could not be read, under that sentence. (Built first
  after the patch; moved at review, with tests that it comes before the patch and that it shows with no diff.)
- **One box a finding**, not one box for all. Each is a separate red box so a long list reads as items.
- **A count of one** says "1 more branch or tag changed." The item's words, "N more branches and tags changed.", would
  read "1 more branches". Recommend the singular.
- **A ref that is neither `refs/heads/` nor `refs/tags/`** shows its full name and the word "Ref". The daemon lists
  only branches and tags, so this is a guard, not a case.
- **`checked_out` is not shown**, as the item says.

### Not done, by design

- The card does not show the line on the Queue's other kinds of item, or on the run card after the review is
  answered: the item is the review item only.
- The reason of a `not_checked` finding is shown as the record gives it, with a full stop added; it is not reworded.
