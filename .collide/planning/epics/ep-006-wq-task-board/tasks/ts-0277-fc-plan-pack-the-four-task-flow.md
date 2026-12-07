---
id: ts-0277-fc
kind: task
status: done
title: "Plan pack: the four task flow views"
owners: []
links:
  - { type: blocked-by, to: ts-0276-pd }
---

## Goal

Stage 6d, 0.10 (Task flow, Views): the plan pack declares four views in `packs/plan/pack.yaml`, next to `spikes`,
`decisions-needed` and `follow-ups`. Each reads one task at a time (CEL `where`) over the fields the earlier items add.

- `waiting-on-me`: `category == 'review' && fields.waiting == 'person'`. It feeds a Queue lane from Stage 9d, which
  brings lanes from views.
- `reopened`: items outside `done` whose `moved_from` is `done` (`ts-0270-ds`).
- `superseded`: items that an incoming `supersedes` link names, by `superseded_by` (`ts-0273-ng`).
- `done-with-carries`: done items whose `open_carries` is above 0 (`ts-0273-ng`).

## Success criteria

- The four views are adopted by name as the other three are (`collide/plan/waiting-on-me`, or `waiting-on-me` while no
  other pack has the name) and listed by `task.views` and `collide tasks --view <name>`.
- `waiting-on-me` lists only items in `review` that wait on a person. An item in `active` that waits, one in `review`
  that waits on an agent or on an outside thing, and one in `review` that waits on nothing are not listed. Open in the
  stage: whether it sets `queue: true` now; Stage 9d's lane reads it, and `decisions-needed` already has it. This item
  does not set it (nothing reads a view's `queue` in the app today), and says so in a comment.
- `done-with-carries` lists a done task whose carried item is open, and drops it once that item is done or dropped.
- `reopened` lists an item moved out of `done` with a reason, until it is done again (D2).
- `superseded` lists an item that an incoming `supersedes` link names, and no other: a proposal or a spike that a later
  one supersedes is listed too (the link exists for them already; inferred from `superseded_by` covering all four kinds;
  said here so the owner sees it).
- A view that names a field no item has lists nothing and is no error (`fields.x` on an absent key is an error per task
  in CEL; the expressions use `'x' in fields` guards or `has(...)` as `follow-ups` does, and the view's error counts
  stay 0 over the fixture board).
- The pack's `pack.yaml` comment names the four, in the style of the existing comments.

## Tests

Write first. CEL runs in Rust, so the views are tested in Rust over a board of the real plan provider, in the style of
`core/tests/plan_roles_and_views.rs` and `host/tests/daemon_plan_feature_links.rs`:

- A fixture board of about ten items: a review item that waits on a person, one on an agent, one in `active` that waits,
  one in `review` that waits on nothing; a done task carrying one open and one dropped item; a done task whose carried
  item is done; a task moved out of `done` with a reason; two items with an incoming `supersedes` (a task and a
  proposal). Each view lists exactly the items named, and each view's counts have no errors.
- The change that ends each listing: the carried task becomes done (`done-with-carries` drops it); the item leaves
  `review` (`waiting-on-me` drops it, and the wait is gone, `ts-0275-yq`); the item is done again (`reopened` drops it).
- `task.views` lists the four with their `where` text.
- `packs/plan` Vitest: the manifest parses and holds the four names (`provider.test.ts` or the manifest test).

## Notes

- Plan: 0.10, Task flow ("the plan pack's view `reopened`", "`waiting-on-me`", "`done-with-carries`") and the view text
  of 0.10 (a view reads one item at a time); Stage 6d criterion 5 (the views half).
- Area: `packs/plan/pack.yaml`; tests in `core/tests/` or `host/tests/` over the plan provider;
  `app/src-tauri/resources/builtin-packs/plan/pack.yaml` is a copy the build makes (check how `pnpm build:packs` fills
  it, and that the copy is not edited by hand).
- The app's view menu group for these is `ts-0283-ej`; their lines in words need `description` (`ts-0278-ae`).

### Built

- `packs/plan/pack.yaml`: four views under `views:`, after `follow-ups`, and the header comment names them. Each `where`
  names a `fields.x` only after `'x' in fields`:
  - `waiting-on-me`: `category == 'review' && 'waiting' in fields && fields.waiting == 'person'`.
  - `reopened`: `category != 'done' && 'moved_from' in fields && fields.moved_from == 'done'`.
  - `superseded`: `'superseded_by' in fields`.
  - `done-with-carries`: `category == 'done' && 'open_carries' in fields && fields.open_carries > 0`.
  None sets `queue: true`; a comment on `waiting-on-me` says why (nothing reads a view's `queue` in the app until Stage
  9d's lane, and that item sets it). No core, host, app or provider code changed, and no wire type, so no `pnpm gen`.
  The copy under `app/src-tauri/resources/builtin-packs/` is untracked and is filled by `pnpm build:packs` (it copies
  each pack's folder, `pack.yaml` included); it was not edited. `pnpm build:packs --out <temp>` carries the four views.
- Field shapes, read from `derivedFieldsOf` (`packs/plan/src/derived.ts`) and `move-fields.ts`: `waiting`,
  `moved_from` and `superseded_by` are strings that are absent from `fields` when not set (never null, never empty);
  `open_carries` is a number, present only on a done task with a `carries` link (0 when all are closed). A view's task
  always has a `fields` map (empty when the item has none), so `'x' in fields` is safe on every item.
- Tests, by name:
  - `core/tests/plan_roles_and_views.rs`: `the_pack_declares_seven_views_and_only_decisions_needed_feeds_the_queue`
    (replaces the three-view test), `waiting_on_me_lists_the_review_items_that_wait_on_a_person_and_no_item_errors`,
    `reopened_lists_items_outside_done_that_were_moved_out_of_done_and_no_item_errors`,
    `superseded_lists_the_items_with_a_superseded_by_and_no_item_errors`,
    `done_with_carries_lists_the_done_items_with_open_carries_above_zero_and_no_item_errors`,
    `the_flow_views_list_nothing_and_raise_no_error_on_a_board_whose_items_have_none_of_their_fields`. `plan_board` now
    goes through `board_of(items)`, with `review` and `done` added to its statuses. `members_of` already fails on any
    item error.
  - `host/tests/daemon_plan_flow_views.rs` (new; the real plan provider over a git repository, 16 items): the four
    lists, the bare names, `task.views` with each `where` text and no `queue`, error counts 0 on all four, and the
    endings made by the provider's own ops: carried item done, carried item dropped, item leaves review (and goes back
    to review with no wait), item done again (and its `moved_from` is gone from the file), plus two that start a
    listing (a `wait` on a person; a `setStatus` out of done with a `reason`).
  - `packs/plan/test/pack-views.test.ts` (new): the seven names, only `decisions-needed` feeds a queue, and each flow
    view holds its parts and guards every `fields.x` it reads.
- Seen red at runtime before the views: all 6 new core tests (missing view, and the seven-name list), all 13 host tests
  (the board's `task.list` of an unknown view, and `task.views` without the four), and the 5 manifest tests. Seen red
  for the guards: with the `in fields` guards taken out of the four expressions (for that run only, then restored), all
  five core view tests fail on item errors.
- View error counts over the 16-item fixture board: 0 for each of the four (`ViewEntry.error_count`, and the report's
  `errors` map is empty on each list). Over the core board of 15 items, 0 as well.
- The mixed number types are fine in CEL here: `fields.open_carries > 0` compared a JSON integer with an integer
  literal on `2`, `1` and `0` with no error.

### Decisions for the owner

- `reopened` follows the plan's words: any item that is not `done`, so a reopened item later dropped is listed until it
  is done. Alternative: leave out `dropped` too (`category in ['ready', 'active', 'review', 'backlog']`). Recommend: as
  built; a dropped item that came out of done is still worth seeing.
- `superseded` lists every kind that an incoming `supersedes` link names, in any category, including a proposal that is
  already `superseded` (dropped) and a dropped task. It does not test the status. Alternative: only items whose status
  is not final. Recommend: as built; the Superseded view is where a person finds what replaced what.
- `waiting-on-me` and the others have no `queue: true` (said in a comment). Stage 9d adds it for `waiting-on-me`.
- The host test uses the provider's `setStatus` and `wait` ops for the endings rather than editing files, so a wait
  that is gone is read back from the file. It leaves `moved_at` unasserted (the daemon's day is not this item's rule).
- Plan text: none needed. Two sentences the stage-end note already lists (wait clearing, "core unchanged") are not
  touched here.

### Not done, by design

- The views' `description` (lines in words) and `over:`: `ts-0278-ae`.
- The app's view menu group, and the Queue lane from `waiting-on-me`: `ts-0283-ej` and Stage 9d.
- The app's own CEL stand-in (`app/test/support/cel-lite.ts`) and its worlds do not know the four views; no app change
  here.
