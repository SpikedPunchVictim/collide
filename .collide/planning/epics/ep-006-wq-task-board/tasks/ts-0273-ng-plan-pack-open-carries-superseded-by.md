---
id: ts-0273-ng
kind: task
status: done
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

### Built

- `packs/plan/src/derived.ts` (new): `derivedFieldsOf(found, items)` and `DERIVED_FIELDS`. A scan's index (items by
  id, and the first superseding id for each target) is made once per `items` array, in a `WeakMap`, so the cost is one
  pass over the scan and not one per item. `open_carries` is set on a done task that has a `carries` link; `not_carried`
  on every done task; `superseded_by` on any item a `supersedes` link names (the least id wins). `not_carried` follows
  the mock's `notCarried`: the first heading `#` to `######` that is exactly `Not done`, the bullets up to the next
  heading, and 0 when the task has any `carries` link.
- `packs/plan/src/scan.ts`, `toTask`: the file's own `open_carries`, `superseded_by` and `not_carried` are dropped, the
  derived fields are added, and a private item's `root` still goes last. The fields are in `list`, `get` and every
  write's reply, because all of them build the task through `toTask`.
- `changes.ts` is unchanged: `compare` already diffs `fields.*` and sends a notice when a task differs, whatever its
  version. The carrying task's `version` does not change when the carried one is done; the notice still comes.
- `host/src/task_view.rs` is unchanged: `show_text` already prints every field and `field_text` prints a number.
- `host/tests/task_cli.rs`, `task_says_why_an_item_is_not_ready`: a done task now shows a `not_carried 0` line, and its
  name is the widest, so the other field names pad to it. The test now expects the padded `ready` line and that line.
- `packs/plan/test/derived-fields.test.ts` (new, 33 tests): `open_carries` (two open, one, none, dropped, a missing
  target, each not-done status, no carries link, `get`, the unchanged version, a hand-written value replaced and
  dropped); `superseded_by` on all four kinds, none without a link, the first of two, another link type ignored, a
  hand-written value replaced and dropped; `not_carried` (two bullets, with a `carries` link, `Not done, by design`,
  other levels, a bullet after the next heading, both bullet marks and an indent, no heading, a task not done, a
  hand-written value, and the list without a body); the file's own field kept beside the derived ones; and one
  `watch` test: the carried task goes done and one notice names the carrying task with
  `fields.open_carries` from 1 to 0 and its unchanged version.
- Red at runtime: written first, before `derived.ts`, and run against the old `toTask`. All 25 tests that look for a
  derived value failed on the missing field (for example `expected undefined to be 2`, and the watch test timed out
  with only the carried task's notice). The 8 that assert an absence passed, as they should. After the change all 33
  pass. The existing `packs/plan` suite is green (1104 tests).
- Cost, from the same machine on a made-up board of 1,800 tasks (a third done, with `carries` and `supersedes` links
  and a 40-line body), median of 7 runs, node 24: scan and parse 480 to 537 ms before and 416 to 556 ms after (the
  spread is the load, about 14); `listedOf`, which is where `toTask` runs, 2.6 to 3.1 ms before and 3.0 to 3.6 ms
  after. The pack has no scan-speed test in `provider.test.ts` (none of its tests times a scan), so the numbers are from
  a throwaway script outside the repository.

### Decisions for the owner

- `not_carried` is on every done task, as 0 when there is nothing. Alternative: leave it off at 0, which keeps the
  fields of an ordinary done task as they were. The item says "is on `fields` of a done task", and a view reads both
  the same (`fields.not_carried > 0`). The cost: every done task's `collide task <id>` output gains a
  `not_carried 0` line and the column widens. Recommend: as built.
- `open_carries` is only on a done task that has a `carries` link, as the item says; a done task with none has no
  field, not 0.
- A hand-written `open_carries`, `superseded_by` or `not_carried` is dropped even where the pack derives none (a task
  not done, an item nobody supersedes), so a stale value in a file never shows. Alternative: keep it where nothing is
  derived. Recommend: as built; the three names are the pack's.
- Only a task is a done task for `open_carries` and `not_carried`. A resolved question or an accepted proposal gets
  neither. `taskLinkRefusal` only lets a task carry. `superseded_by` is for any kind.
- Plan text: none needed.

### Not done, by design

- The four task flow views that read these fields: `ts-0277-fc`.
- The card chips that show them: `ts-0280-sf`. The drawer callouts: `ts-0281-um`.
- `not_carried` counts bullets under the first `Not done` heading only, as the mock does, and does not skip fenced
  code. A second `Not done` heading in one body is not counted.
