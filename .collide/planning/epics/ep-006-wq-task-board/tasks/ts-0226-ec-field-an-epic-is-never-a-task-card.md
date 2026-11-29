---
id: ts-0226-ec
kind: task
status: ready
title: "Field: an epic is never a task card"
owners: []
links:
  - { type: blocked-by, to: ts-0205-qh }
---

## Goal

The owner's look (`ts-0205-qh`, difference 1) found the larder epic "Larder: kitchen stock tracker" (`ep-001-lr`) drawn
as a card in Ready beside its twelve tasks. It was also the only card in the lens's "Not grouped" column, and counted
in the View chip's "2 of 13 tasks". The owner's decision (2026-11-29): an epic is never a task card. It stays in the
Epics region and as a filter value, and nowhere else on the Field.

What changes.
- The Field's status columns, the lens (its groups and "Not grouped") and every count ("N of M tasks", "Showing N of
  M") hold tasks only. An item the sources list as a collection (an epic) is left out of them.
- The UI tools follow the same rule: the corpus the window checks `ids` against holds tasks only, so `show_groups`,
  `highlight` or a filter's `ids` naming an epic is refused as an unknown task, and `query` gives tasks only. An epic
  is still a known `epic` filter value.
- The builder finds where the epic enters the Field's tasks (the listing's tasks and `collections`, `field/load.ts`)
  and leaves it out once, at that point, so each consumer does not filter it again.

## Success criteria

- On the larder fixture, Ready shows 12 cards, and the Epics region still lists the epic.
- The lens over the `lens` recording's groups has a "Not grouped" column of the two ungrouped tasks only.
- The step 16 request's chip says "2 of 12 tasks", and the filter bar says "Showing 2 of 12".
- `pnpm test` passes.

## Tests

Write these first.
- The Field over the larder fixture's listing: 12 cards in Ready, the epic in the Epics region only.
- The lens: "Not grouped" holds the tasks no group names, and never an epic.
- The tool corpus: an epic's key in `show_groups` or a filter's `ids` is refused as an unknown task; the epic is a
  known `epic` value.
- The counts in the View chip and the filter bar leave the epic out.

## Notes

- `ts-0205-qh`'s checklist expected "12 cards plus one epic"; the S6 tests' demo data (`app/test/support/larder.ts`)
  has no epic item, so they never saw it.
- The open question of drawing epic, label and source lanes on the Field is separate, and stays with the owner.
