---
id: ts-0271-pd
kind: task
status: done
title: "Plan pack: links for fold, carry and supersede"
owners: []
links:
  - { type: blocked-by, to: ts-0270-ds }
---

## Goal

Stage 6d, 0.10 (the plan pack's link types; Task flow): the plan pack gets two link types, `folded-into` and `carries`,
and widens `supersedes` to a task to a task and a question to a question. None blocks anything. Each names its other end
by `inverse`, so `task.get` and the CLI name an incoming link ("absorbed", "carried by", "superseded by"). This is the
link table only. The `fold` op is `ts-0272-ru`, the derived `open_carries` and `superseded_by` are `ts-0273-ng`.

Today `LINK_TYPES` in `packs/plan/src/item.ts` has no `folded-into` or `carries`, and `planningLinkRefusal` in
`write.ts` allows `supersedes` only from a proposal to a proposal or a spike to a spike (`SUPERSEDES_RULE`).

## Success criteria

- `LINK_TYPES` declares `folded-into` (inverse "absorbed") and `carries` (inverse "carried by"), both `dir: out`,
  `blocking: false`, target an item. The text of the 0.10 table of link types and `initialize`'s result agree.
- The `link` op writes `carries` and `folded-into` from a task to a task (`STORED_LINKS` in `write.ts`). The target must
  exist and may not be the item itself. A link from an epic, a proposal or a spike, or to one, is refused naming the
  rule. `folded-into` has at most one target on an item; a second is refused naming the first (an item is folded once).
  Open in the stage: the kinds `carries` may join; this item takes task to task.
- `supersedes` is also written from a task to a task and from a question to a question. A proposal still supersedes only
  a proposal, and a spike only a spike. A task cannot supersede a question. The refusal text names all four pairs.
- `readItem` reads both new types from frontmatter. A target that names no item is the same problem an unknown
  `blocked-by` is, and nothing here blocks: `ready` is unchanged (`core/src/ready.rs` reads blocking types only).
- `task.get` of the target of a `carries` names the incoming link "carried by"; of a `folded-into`, "absorbed"; of a
  `supersedes`, "superseded by". The CLI's `collide task <id>` shows the same words (`incoming_label` in
  `host/src/task_view.rs`).
- A frontmatter link of an unknown type is still refused as before.

## Tests

Write first, in `packs/plan/test/`:

- `link-types.test.ts`: the declared list holds the two new names with their inverses and `blocking: false`.
- A `link` write of each new type, the refusals above (self, unknown target, wrong kind, a second `folded-into`), and
  `supersedes` for the four pairs (two allowed anew, two refused).
- `readItem` over frontmatter that holds each new link; the item's links list holds them.
- `host/tests/daemon_plan_feature_links.rs` (or its neighbour): `task.get` on the target returns the inverse word in
  `link_types` and the link in `links`.
- `host/tests/task_cli.rs`: `collide task <id> link <to> type=carries` is read by `parse_task`.

## Notes

- Plan: 0.10, Task flow; the bullet on link types under the plan pack's kinds; Stage 6d bullet "Plan pack ops".
- Area: `packs/plan/src/item.ts` (`LINK_TYPES`, link constants), `write.ts` (`STORED_LINKS`, `planningLinkRefusal`,
  `SUPERSEDES_RULE`), `host/src/task_view.rs`. The app's drawer names incoming links from `link_types`, so it needs no
  change for the words (ts-0281-um adds the counts).
- A run's agent may `link` `carries` or `supersedes` (the `link` op is not person-only). The daemon's rule that a run's
  agent files items privately and that `link` may not name a private item from a shared one is unchanged.
- Check that adding a frontmatter link type does not break the watcher's diff (`changes.ts`: `diffOf`).
- Regenerate nothing: link types ride `initialize`, not the wire schema. If `pnpm gen` output changes, say why.

### Built

- `packs/plan/src/item.ts`: `FOLDED_INTO` and `CARRIES` constants; `LINK_TYPES` gains `folded-into` (inverse
  "absorbed") and `carries` (inverse "carried by"), both `dir: out`, `blocking: false`, target an item. They come last,
  after `raised-by`. `readItem` is unchanged: it already reads any link type from frontmatter.
- `packs/plan/src/write.ts`: `STORED_LINKS` and the `link` op's refusal text take the two types. New
  `taskLinkRefusal` (the target must exist and be a task; the source must be a task; no self link; no feature
  target; a second `folded-into` to another target is refused naming the first: "is already folded into <id>; an
  item is folded once"). The same target twice is the `nothing` outcome, as for the other types. `SUPERSEDES_RULE`
  now names all four pairs, and `planningLinkRefusal` allows `supersedes` between two items of one kind when that
  kind is a proposal, a spike, a task or a question (`SUPERSEDING_KINDS`). A task cannot supersede a question.
- `packs/plan/src/provider.ts`: the `link` op's `type` enum lists the two new types; the `INITIALIZE_RESULT` comment.
- `host/src/task_view.rs` needed no change: `incoming_label` already reads `inverse` from `link_types`.
- `changes.ts` (`diffOf`) is generic over fields, so the watcher needs no change; a test shows a gained `carries`
  link changes only `links`. `pnpm gen` output is unchanged: link types ride `initialize`, not the wire schema.
- Tests: new `packs/plan/test/task-flow-links.test.ts` (writes, refusals, the four `supersedes` pairs, `readItem`,
  a broken target does not block, `diffOf`); `link-types.test.ts` (declarations, nothing but `blocked-by` blocks);
  the enum and list assertions in `feature-links.test.ts`, `questions.test.ts`, `spikes.test.ts` and `write.test.ts`
  follow the new list (the question-to-question row of the refused `supersedes` table moved to a question to a
  proposal, since a question may now supersede a question). `host/tests/daemon_plan_feature_links.rs`: the
  declared list; `task.get` on the targets names "carried by", "superseded by" and "absorbed" through `link_types`;
  the new links block nothing. `host/tests/task_cli.rs`: `link_carries_and_folded_into_are_read_written_and_named_
  from_the_other_end` writes each type through `collide task <id> link <to> type=<type>` and reads both ends.
- Seen red at runtime. Before any code, 27 of the 31 tests in `task-flow-links.test.ts` failed (every write, every
  refusal, and the new `supersedes` pairs; the four that passed already held: the `readItem` test, the refusal of an
  unstored type, and the proposal and spike `supersedes` writes). The `diffOf` test was added after and passes.
  With `item.ts`, `write.ts` and `provider.ts` restored to HEAD, three Rust tests failed:
  `link_carries_and_folded_into_are_read_written_and_named_from_the_other_end`,
  `task_get_carries_the_link_types_of_the_plan_source_with_their_inverse` and
  `task_get_on_the_target_of_a_carry_a_fold_and_a_supersede_names_each_incoming_link`. `the_new_links_block_nothing`
  passes either way; it guards that `ready` is unchanged.

### Decisions for the owner

- `carries` and `folded-into` join a task to a task only (the coordinator's decision). Alternative: let `carries`
  also leave a task for a proposal or a spike. Recommend: keep it until a use shows.
- A second `folded-into` to another target is refused; the same target twice is a no-op. Alternative: let a person
  re-point a fold. Recommend: refuse (an item is folded once); `fold` (`ts-0272-ru`) is the one writer.
- The two types sit last in `LINK_TYPES` (after `raised-by`), so no existing order changes. Recommend: as built.
- `supersedes` between two tasks is allowed whatever their status. Alternative: require the source to be dropped or
  done. Recommend: leave it; the derived `superseded_by` is `ts-0273-ng`.
- Plan text: none needed; 0.10 already names both types and the four `supersedes` pairs.

### Not done, by design

- The `fold` op, the fold line in `## Success criteria` and the `dropped` write: `ts-0272-ru`.
- The derived `open_carries` and `superseded_by`: `ts-0273-ng`.
- The app's counts and the drawer's wording from `link_types`: `ts-0281-um`.
