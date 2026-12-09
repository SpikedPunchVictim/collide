---
id: ts-0313-vw
kind: task
status: ready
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
