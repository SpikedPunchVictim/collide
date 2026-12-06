---
id: ts-0273-ng
kind: task
status: ready
title: "Plan pack: open carries, superseded by, not carried"
owners: []
links:
  - { type: blocked-by, to: ts-0272-ru }
---

## Goal

Stage 6d, 0.10 (Task flow, "Done with carries"; mock round 14 notes 92, 93 and 97): the plan pack derives, for each task
it lists, the fields a view and a card cannot compute from one task alone, and writes none of them to a file:

- `open_carries` on a done task: how many of the items it `carries` are neither done nor dropped;
- `superseded_by` on an item: the id of the item whose `supersedes` link names it;
- `not_carried`: how many bullets sit under a heading exactly `Not done` of a done task that has no `carries` link.

`toTask` in `packs/plan/src/scan.ts` already builds `fields` and receives every item (`items`), so the derivation is
there. Mock note 97 and revision 39 name the first two. The third is a gap the stage leaves: its warning (Stage 6d's
bullet on views: "the board's warning on a done item") needs a number on the card, and a list has no body (see Notes).

## Success criteria

- `open_carries` is on `fields` of a done task that has at least one `carries` link, counting the targets whose category
  is not `done` or `dropped`. It is absent on a task that is not done (so the `done-with-carries` view `ts-0277-fc`
  needs only `category == 'done' && fields.open_carries > 0`). A target that names no item counts as open (inferred).
  It drops when the carried item is done or dropped, and the carrying task's `version` is unchanged (the file did not
  change), so the watcher must still report the task as changed (see Tests).
- `superseded_by` is on `fields` of an item that an incoming `supersedes` link names: the id of the first such item in
  id order (a second is allowed; the field holds one id, and the drawer lists all through `task.get`'s links). It covers
  proposals, spikes, tasks and questions, since the link now exists for all four.
- `not_carried` is on `fields` of a done task. The rule is the mock's `notCarried`: a heading `#` to `######` whose text
  is exactly `Not done`; the bullets (`-` or `*` at the start of a line, optionally indented) up to the next heading;
  zero when the task has any `carries` link. `### Not done, by design` is another heading and never counts. Open in the
  stage: whether the pack derives this number or the app reads the body in the drawer only (split D6). This item takes
  the pack deriving it, so the card chip works from a list.
- A derived field the file also holds is replaced by the derived one, as `fields.root` replaces a file's `root`.
- The derived fields are in the list and in `task.get`, and they appear in the CLI's `collide task <id>` field lines.
- A `watch` notice is sent for a task whose derived field changed because another item changed, with the new field
  values (`compare` in `packs/plan/src/changes.ts` already diffs `fields.*`).

## Tests

Write first, in `packs/plan/test/` (a new `derived-fields.test.ts`; fixtures in `fixtures/` or built with `helpers.ts`):

- A done task that carries two open tasks has `open_carries: 2`; after one is done, 1; after both, 0, and the task is
  still listed.
- A task that is not done has no `open_carries`. A carried task that does not exist counts as open.
- `superseded_by` on each of the four kinds; none on an item with no incoming link.
- `not_carried` on bodies with: a `### Not done` heading and two bullets (2); the same plus a `carries` link (0); `###
  Not done, by design` (0); `## Not done` at another level (counts); a bullet after the next heading (not counted); no
  heading (absent or 0, whichever the item says).
- `watch.test.ts` style: the carried task goes done, and one notice names the carrying task with its new field.
- A frontmatter `open_carries` written by hand is replaced.

## Notes

- Plan: 0.10, Task flow ("Done with carries", the view paragraph); revision 39, "Found while drawing"; Stage 6d criteria
  5 and 6 (the warning shows on a done fixture with `### Not done` and a bullet but no `carries` link).
- Area: `packs/plan/src/scan.ts` (`toTask`), a new `packs/plan/src/derived.ts`, `changes.ts`.
- Cost: `toTask` runs for each item with the whole list. Index the `carries` and `supersedes` links once per scan, not
  once per item, or a 1,800-item board is quadratic. The pack's own test for scan speed (`provider.test.ts`) should
  still pass.
- The bodies of a list are not read (the list has no body): `not_carried` needs the pack to read it while it scans.
  `found.body` is available in `toTask`.
- `core` is unchanged. The `fields` map is arbitrary JSON, and a view reads it as `fields.open_carries`.
