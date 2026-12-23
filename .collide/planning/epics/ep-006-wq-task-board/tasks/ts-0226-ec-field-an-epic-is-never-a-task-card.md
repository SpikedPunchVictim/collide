---
id: ts-0226-ec
kind: task
status: done
title: "Tasks: an epic is never a task card"
owners: []
links:
  - { type: blocked-by, to: ts-0205-qh }
---

## Goal

The owner's look (`ts-0205-qh`, difference 1) found the larder epic "Larder: kitchen stock tracker" (`ep-001-lr`) drawn
as a card in Ready beside its twelve tasks. It was also the only card in the lens's "Not grouped" column, and counted
in the View chip's "2 of 13 tasks". The owner's decision (2026-11-29): an epic is never a task card. It stays in the
Epics region and as a filter value, and nowhere else on the Tasks page.

What changes.
- The Tasks page's status columns, the lens (its groups and "Not grouped") and every count ("N of M tasks", "Showing N
  of M") hold tasks only. An item the sources list as a collection (an epic) is left out of them.
- The UI tools follow the same rule: the corpus the window checks `ids` against holds tasks only, so `show_groups`,
  `highlight` or a filter's `ids` naming an epic is refused as an unknown task, and `query` gives tasks only. An epic
  is still a known `epic` filter value.
- The builder finds where the epic enters the Tasks page's tasks (the listing's tasks and `collections`,
  `field/load.ts`) and leaves it out once, at that point, so each consumer does not filter it again.

## Success criteria

- On the larder fixture, Ready shows 12 cards, and the Epics region still lists the epic.
- The lens over the `lens` recording's groups has a "Not grouped" column of the two ungrouped tasks only.
- The step 16 request's chip says "2 of 12 tasks", and the filter bar says "Showing 2 of 12".
- `pnpm test` passes.

## Tests

Write these first.
- The Tasks page over the larder fixture's listing: 12 cards in Ready, the epic in the Epics region only.
- The lens: "Not grouped" holds the tasks no group names, and never an epic.
- The tool corpus: an epic's key in `show_groups` or a filter's `ids` is refused as an unknown task; the epic is a
  known `epic` value.
- The counts in the View chip and the filter bar leave the epic out.

## Notes

- `ts-0205-qh`'s checklist expected "12 cards plus one epic"; the S6 tests' demo data (`app/test/support/larder.ts`)
  has no epic item, so they never saw it.
- The open question of drawing epic, label and source lanes on the Tasks page is separate, and stays with the owner.

### Built

What changed.
- `app/src/tasks/load.ts`, `listAll`: an item whose key is the id of a collection in the listing's `collections` (an
  epic) is dropped from the tasks of every listing, once. `loadField` builds `tasks`, `inView` and `corpus` from it, so
  the columns, the lens, the counts (View chip, "Showing N of M") and the tool corpus (`corpusOf(data.corpus)` in
  `App.tsx`) hold tasks only. `collections` is untouched, so the Epics region, the `epic` filter value and the epic's
  counts still work. No Rust change: the host lists the epic as an item and as a collection, as the spec says.
- `app/browser/field.spec.ts`, "the MVP view shows the tasks ...": the real `collide tasks --view edge-mvp --json`
  lists the plan's epic (it is `active`), so the spec now expects the Tasks page to show that list without the epic.

Tests added.
- `app/test/field-epic.test.tsx` (12): listing keeps the epic out of tasks, view and corpus and keeps it as a
  collection; the same for a filtered read; a board with no epic item keeps every task; 12 cards in Ready and none is
  the epic; the epic is in the Epics region only; "Showing 3 of 12", never 13; the epic card counts its 12 tasks; the
  chip's count over `data` is 12 of 12; the lens's "Not grouped" holds tasks 3 and 7 only; `show_groups`, `highlight`
  and a filter's `ids` refuse the epic as an unknown task; `query` returns no epic and `set_view` accepts the epic as an
  `epic` value.
- `app/test/support/larder.ts`: `LARDER_EPIC_ITEM` and `larderWorld()` (new; `LARDER_TASKS` is unchanged).
- The tests failed first for the right reason (13 tasks, the epic in `tasks`, "Not grouped" with three).

Checks.
- `pnpm typecheck`: exit 0.
- `cd app && npx vitest run`: 67 files, 1467 tests passed.
- `cd app && npx playwright test fake- field`: 193 passed, 1 failed (the MVP spec above, which expected the epic as a
  card); after the spec change it passes alone (1 passed).
- Reviewed run, 2026-11-29: `pnpm typecheck` exit 0; `pnpm test` exit 0 (Vitest in every package, the app's 1467;
  Playwright 253 passed as one batch).

Real window (`pnpm look start --app`, fake Claude `lens`): Ready "12 tasks"; the Epics region lists "Larder: kitchen
stock tracker, 0 of 12 done, 12 open"; the heading says "12 tasks"; the epic is on no card. After the lens request,
"Not grouped" held two tasks (0003, 0007). The step 16 chip was not asked (needs the `filter` recording); its count
is `data.tasks` of `data.corpus`, covered by the test. `look stop` removed the root.

Decision: the rule is "key is a collection id", not `kind == 'epic'`, as the spec words it (an item the sources list
as a collection). A spike, question or proposal is still a card.
