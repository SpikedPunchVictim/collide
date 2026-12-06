---
id: ts-0277-fc
kind: task
status: ready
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
