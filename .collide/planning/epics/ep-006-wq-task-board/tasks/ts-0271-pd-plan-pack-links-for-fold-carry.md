---
id: ts-0271-pd
kind: task
status: ready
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
