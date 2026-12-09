---
id: ts-0313-vw
kind: task
status: done
title: "Host: bound how often a source can ask to be declared again"
owners: []
links:
  - { type: blocked-by, to: ts-0312-ge }
---

## Goal

A source that asks to be declared again over and over cannot restart its provider in a loop. Found in review of
`ts-0312-ge` (2026-12-08).

What exists. `ts-0312-ge` added `source.redeclare`: the host stops the provider that sent it and the next use starts a
new one (`corpus_service.rs` `redeclare`, `Sources::restart_source`). It is not a crash, by design, and its test
`a_source_redeclare_is_no_crash_so_the_source_can_ask_again_past_the_crash_limit` shows a source can ask past the
crash limit. Nothing bounds how often. A pack that sends it on every start (a bug, or a pack that is not built in)
restarts without end: a process start, an `initialize` and a full `list` each time, and for the GitHub pack a
GraphQL lookup and read of every project each time, which spends the owner's rate limit.

What this adds.
- A bound in the host: a source that sends `source.redeclare` more than 3 times within 10 minutes (counted per
  source, across starts) is not started again for it. The extra asks are logged with the source's name and dropped;
  the provider keeps running with what it declared. The window and count are constants in the code, not settings.
- A dropped ask raises nothing new in the app. The daemon log line names the source and says why.
- A daemon restart, or a change of the pack's settings or the board block (the digest path), clears the count.

## Success criteria

- Host, fake provider script that sends `source.redeclare` at once on every start: it is started at most 4 times
  (the first start and 3 asks) within the window; the log says the later asks were dropped; the source still lists.
- The `ts-0312-ge` tests stay green unchanged, the no-crash test included.
- A settings change after the bound is reached starts the provider again and the next ask is honoured.

## Tests

Write first, and see them fail at runtime: the loop test, the settings-change test. Tests that run a daemon use
`env_clear`, a temp HOME and a temp daemon root. `host/tests/gh_guard.rs` stays green.

## Notes

- Area: `host/src/corpus_service.rs` (`redeclare`), `host/src/sources.rs`, `host/tests/daemon_corpus.rs`, the fake
  provider fixture `host/tests/fixtures/corpus_pack_provider.mjs`.
- Plan text to propose under Decisions: the 0.10 sentence on `source.redeclare` gains "at most 3 times in 10 minutes
  per source; further asks are logged and dropped".
- Rust changes: run the full `cargo nextest run --workspace`.

### Built

- `host/src/sources.rs`: the constants `REDECLARE_LIMIT` (3) and `REDECLARE_WINDOW` (10 minutes). `Redeclares` keeps
  the times of the honoured asks of one source; `allow(now)` drops those older than the window, refuses at the limit,
  and does not count a refused ask. `Slot` has one `Redeclares`, so the count spans the source's starts.
  `Slot::redeclare` replaces `Slot::stop_instance`: a start already replaced is `Replaced` and is not counted, an
  ask over the bound is `Dropped` and stops nothing, any other stops the provider (`Restarted`).
  `Sources::restart_source` returns the new `Redeclared`.
- Clearing: the count lives in the slot, and a slot is replaced when its identity changes, which includes the digest
  of the pack's settings and the board block. A daemon restart starts with no slots. No new code was needed for either.
- `host/src/corpus_service.rs` `redeclare`: on `Dropped` it logs one line naming the source ("`<name>` asked to be
  declared again too often (more than 3 times in 10 minutes): this ask is dropped, and its provider keeps running with
  what it declared") and does not wake the look. Nothing else is raised in the app. Otherwise it is as before.
- Fixture `corpus_pack_provider.mjs`: when the data folder has `redeclare-on-start`, each `initialize` is followed at
  once by a `source.redeclare`.
- No injectable clock exists in the host, so `Redeclares::allow` takes `now` and its window is tested without sleeping.
- Tests, in `host/tests/daemon_corpus.rs`, both seen red at runtime before the code (each timed out waiting for the
  dropped-ask log line, the provider restarting without end):
  - `a_source_that_redeclares_at_every_start_is_started_four_times_and_its_later_asks_are_dropped`
  - `a_settings_change_after_the_bound_is_reached_starts_the_provider_again_and_its_next_ask_is_honoured`
- Unit tests in `sources.rs` (written with the code, not seen red):
  `a_source_may_ask_three_times_in_ten_minutes_and_the_fourth_is_not_allowed`,
  `an_ask_is_allowed_again_when_the_oldest_honoured_ask_is_ten_minutes_old`.
- The `ts-0312-ge` tests are unchanged and pass, the no-crash test included.

### Decisions for the owner

- Plan text for 0.10, on `source.redeclare`: add "at most 3 times in 10 minutes per source; further asks are logged
  and dropped".
- A dropped ask is not counted, so the window slides on the three honoured asks. Alternative: count every ask, which
  would keep a looping source dropped for as long as it kept asking. Recommended: as built; a source that stops asking
  is honoured again 10 minutes after its oldest honoured ask.
- A dropped ask logs on every drop. A provider that asks in a tight loop on one start could repeat the line; today a
  provider sends one ask per start, so it is one line. Alternative: log the first drop of a window only. Recommended:
  keep it, and revisit if a pack is seen to repeat.
- `stop_board` and a board's removal clear the count with the slots. Recommended: fine, they are board-level resets.

- Reviewer (2026-12-08): took the Decisions as recommended. Re-ran the host's unit tests and `daemon_corpus` (635
  pass). With the limit off by one, both unit tests and both daemon tests were red; with a window that never ends, the
  window's unit test was red; restored.

### Not done, by design

- No setting for the limit or the window, by the item.
- No app-side notice of a dropped ask, by the item.
