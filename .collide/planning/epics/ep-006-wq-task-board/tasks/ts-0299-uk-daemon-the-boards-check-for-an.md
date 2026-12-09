---
id: ts-0299-uk
kind: task
status: done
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

### Built

- Core: `QueueKind::StatusCheck`; `status_check_title` ("<status> is not mapped in <source>") and
  `status_check_detail` ("Map `<status>` in `status_mapping.github` of `board.yaml`."); `QueueItem.status` (optional,
  skipped when empty); `Corpus::unmapped_statuses` (each source in name order, each status once in the order it
  declared them, kind statuses included). `core/tests/status_check.rs`: 10 tests.
- Host: `BoardCorpus::status_checks` and `dismiss_status_check` (dismissal and first-seen time per source and
  status, forgotten when the status is no longer declared unmapped); `status_check_items` and `status_check_answer`
  in the daemon; `queue.list` lists them (kind filter, none for a run's list), the count of `queue.changed` includes
  them, and Dismiss is the one answer. The kind is in the four `QueueList*` schemas and generated types
  (`pnpm gen`, no diff after). The app has `QUEUE_KIND_WORDS.status_check` ("Status not mapped") and a test; the
  card is `ts-0300-rw`.
- Host tests (10, in `host/tests/daemon_corpus.rs`): two items naming each status and the fix, no task or run,
  none for none, filter and whole Queue, dismiss, a wrong answer refused, dismissal kept over a restart of the pack,
  item back (newer) when mapped and unmapped again, back after a daemon restart, mapping and removing an option, and
  `queue.changed` added, removed and count.
- Red first, at runtime: core 6 of 10 against stubs; host 11 of 12 selected tests against the old behaviour (the
  12th, "no unmapped status gives none", is green by nature).
- `collide queue` needs no change: it reads `queue.list` for one run only, and a run's list has no board checks.

### Decisions for the owner

1. `QueueItem` has a new `status` field instead of the app parsing the title. Cost: one optional field.
2. Ids are `status-check:<board>:<source>:<status>`. The two id builders moved from the daemon to `corpus_service`
   so `queue.changed` can carry ids of both kinds; the hook now takes ids, not source names.
3. Dismissal is per item, in memory, and forgotten once the source stops declaring the status unmapped (mapped,
   removed, or a stale source that declares none). It does not survive a daemon restart, as `SourceCheck`'s.
4. A status that returns after being mapped is a new item (new `since_ms`), so it is listed after older ones.
5. Status checks send `queue.changed` as source checks do.
6. Wording is mine: "<status> is not mapped in <source>" and the detail above.
7. A status of a kind counts, once per source, beside the source's own.

Proposed plan text (0.10, "A status no one mapped"): "Each status a source declares `unmapped` is one Queue item of
kind `status_check`, naming the source and the status and saying to map it in `status_mapping.github` of
`board.yaml`. It takes Dismiss only, is gone once the pack declares the status mapped or does not declare it, and
names no task."

- Reviewer (2026-12-08): took the Decisions as recommended; the title matches mock note 108's card. One effect of
  Decision 3 to know: a source that restarts while GitHub cannot be read declares no unmapped status, so a dismissed
  item comes back once it reads again. Kept, as `SourceCheck` behaves alike over a daemon restart. Re-ran
  `status_check` (10), `daemon_corpus` (122) and the app's words test (4). With the derivation finding no unmapped
  status, 4 core and 10 host tests were red; restored.

### Not done, by design

- The card and its look: `ts-0300-rw`. The generic "Also waiting" row shows the item until then.
- No assertion in `ts-0298-qa`'s scenario 4; the host tests cover the end to end through the fixture provider.
- No Retry answer: the fix is in `board.yaml`, and the pack restarts when it changes (`ts-0312-ge`).
