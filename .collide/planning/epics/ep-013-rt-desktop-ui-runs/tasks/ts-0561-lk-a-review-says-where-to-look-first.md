---
id: ts-0561-lk
kind: task
status: done
title: "A review says where to look first"
owners: []
links:
  - { type: blocked-by, to: ts-0559-oc }
---

## Goal

A review opens with a short list of the places to read first, each with why. The mock draws it as "Look here first". The
app has nothing to put there: a run's report names no such places.

## Success criteria

- The agent can name places in its report: a file, a line when it has one, and why. They are the agent's words, shown as
  such. A review without them has no such box.
- The box is ocean, at the top of the review. Picking a place shows that file's change.

## Tests

- Host: a report with places, with none, and with a file the run did not change.
- One browser case: the list, and a place that is picked.

## Notes

- Found while building `ts-0559-oc`. Drawn in `docs/mockups/board.html`: Overview, a run to review.

### Built (2026-12-27)

- Added `parseLookHereFirst` in `app/src/loop/review.ts` to extract optional file/line/reason bullets from a report's `## Look here first` section, filtered strictly to files present in the run's diff.
- Rendered the ocean-tinted "Look here first" box (`bg-ask-tint border-ask-edge`) between "What it did" and "Checks" in `app/src/loop/Queue.tsx`; clicking any place selects that file's patch.
- Tests: `app/test/review-summary.test.ts` and `app/test/loop-view.test.tsx` passed.
