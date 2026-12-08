---
id: ts-0299-uk
kind: task
status: ready
title: "Daemon: the board's check for an unmapped status"
owners: []
links:
  - { type: blocked-by, to: ts-0298-qa }
---

## Goal

The board's checks name a Projects status that `board.yaml` does not map, with the fix, in the Queue. Core and daemon
only; the app card is `ts-0300-rw`.

What exists. Nothing names an unmapped status today. `StatusDecl.unmapped` (`ts-0291-ej`) and the pack's declaration
of it (`ts-0294-uv`) are built. A task whose status was not declared is listed as an invalid entry (`core/src/corpus.rs`
`add_invalid`), which does not apply here: an unmapped option is declared. `QueueKind::SourceCheck`
(`core/src/owner/queue.rs`; `ts-0171-ds`) is derived from the corpus for a source that could not check:
`source_check_title`,
`SourceCheck` and `source_checks` and `dismiss_source_check` in `host/src/corpus_service.rs`, `source_check_id` and
`source_check_items` in `host/src/daemon.rs`, listed by `queue.list`. `check_board` in `core/src/board.rs` validates
`board.yaml` as written and cannot know a project's options (they come from the network).

What this adds (plan: Stage 6c last criterion; 0.10, "A status no one mapped", "The board's checks name it, with the
fix: map it in `board.yaml`"). The plan names no home for these checks; this item takes the one the split
recommends (Decision 3, a Queue item derived as `source_check` is). Build as the owner decided.
- A new `QueueKind::StatusCheck`, derived from the corpus: for each source with a declared status marked `unmapped`,
  one item per such status, with the source and the status name. Its title says the status is not mapped and its
  detail holds the fix: "map `<status>` in `status_mapping.github` of `board.yaml`". The words are the builder's;
  keep them short, and match the wording of `source_check_title`.
- Listed by `queue.list` (kind filter included), counted in the Queue count as `source_check_items` are, dismissed
  as `dismiss_source_check` is, and gone when the status is mapped (the pack restarts when the mapping changes) or
  the option is removed from the project.
- The daemon's `queue.list` JSON and its schema carry the kind; the CLI's `collide queue` shows it (the CLI reads the
  same call, so check that no change is needed).
- A task of an unmapped status still counts as `backlog` and a category op never writes it (`ts-0294-uv`,
  `ts-0297-jv`); this item does not change either.

## Success criteria

- A source with two unmapped statuses gives two `StatusCheck` items; with none gives none; mapping one removes its
  item after the pack restarts.
- The item names the status and says to map it in `board.yaml`; it names no task.
- A dismissed item does not come back until the status set changes (mirror `SourceCheck`'s rule).
- `queue.list` counts, filters and schemas include the new kind; the generated client types match.
- The Stage 5 `SourceCheck` tests stay green.

## Tests

Write these first.
- Rust, core: the derivation and title over a corpus with declared `unmapped` statuses.
- Rust, host: `queue.list` over a corpus service with such a source, the count, the dismiss, and a mapping change.
- If a daemon scenario of `ts-0298-qa` is the natural place for the end-to-end case, add it there (scenario 4 may
  assert the check).

## Notes

- Area: `core/src/owner/queue.rs`, `host/src/corpus_service.rs`, `host/src/daemon.rs`, the generated schemas.
- Needs the owner's wording only if the words are not enough: the card's look is `ts-0300-rw`, behind a mock note.
- The test rule of Stage 5 applies: no test touches the real home, a real daemon, the keychain or the network.
- Owner decisions: the split's Decision 3 (where the checks live).
