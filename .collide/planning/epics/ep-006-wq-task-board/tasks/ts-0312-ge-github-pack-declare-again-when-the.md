---
id: ts-0312-ge
kind: task
status: ready
title: "GitHub pack: declare again when the statuses change"
owners: []
links:
  - { type: blocked-by, to: ts-0297-jv }
---

## Goal

A source whose statuses change while its pack runs is declared again, so no task hides as an invalid entry until the
daemon restarts. Found by `ts-0294-uv` (its Decision 1, taken as option (a) by the coordinator on 2026-12-08).

What exists. A source is declared only from its `initialize` result: `Corpus::declare_source` in `core/src/corpus.rs`,
called by `host/src/corpus_service.rs` when a provider starts. Nothing asks again. The GitHub pack declares in
`initialize` (`ts-0294-uv`, `packs/github/src/statuses.ts` `projectStatuses`): the Status options of each named
project, or, when it cannot read GitHub then, the Stage 5 three, `No status` and every name the mapping lists. So:
- A pack that starts while GitHub cannot be read, then recovers, keeps the fallback list. A task in an option the
  mapping does not list reads as "status `X` is not declared by source `S`" and is hidden.
- A project that gains an option while the pack runs has the same effect for the tasks in the new option.
A slot already restarts its provider when what it was started with changes (`host/src/sources.rs`, the digest of the
pack's settings and the board block): the slot stops the provider and the next use starts a new one, which declares
again and lists again.

What this adds (plan: 0.10, the provider notifications and "A status no one mapped"; Stage 6c).
- One provider notification, `source.redeclare`, with no params: "start me again; what I would declare has changed".
  Core parses it into a `ProviderEvent` beside `source.stale`; the SDK's types are regenerated (`pnpm gen`).
- The host takes it as a digest change takes it: the slot's provider is stopped and the next use starts a new one,
  through the same code. It is not a crash and does not count toward the crash limit. A source that sends it again
  within one start (before its new provider has answered `initialize`) is started once.
- The GitHub pack sends it when what it would declare now differs from what it declared:
  - a pass (the project pass of `ts-0296-av`, or a recheck) reads GitHub after an `initialize` that could not; or
  - a read finds an item whose Status option is not in the declared list.
  It sends it once per difference: the new provider declares the new list, so the next pass finds none.
- No other pack sends it. The plan pack and scratch are unchanged.

## Success criteria

- Core: `source.redeclare` parses to its event; unknown params are refused as for the other notifications.
- Host: a provider that sends it is stopped and started again once, with the same params; its source is declared from
  the new `initialize` and listed again; the crash count is unchanged. A test drives it with a fake provider script.
- GitHub pack, on the TS fake: a pack started while the fake fails, with a project whose option `Review` the mapping
  does not list, sends `source.redeclare` on the first pass that reads the project; a new pack started then declares
  `Review` in `backlog` with `unmapped`. An option added to the fake while the pack runs causes one `source.redeclare`
  on the next pass. A pass that finds nothing new sends none.
- Daemon, end to end on the fake: after a stale start and a recovery, the task in `Review` is listed under its own
  status (not an invalid entry) without a daemon restart.

## Tests

Write first, and see them fail at runtime: the core parse test; the host restart test with a fake provider; the
three pack tests above; the daemon test. `host/tests/gh_guard.rs` stays green. Stage 5 tests stay green unchanged.

## Notes

- Plan sections: 0.10 (provider notifications; "A status no one mapped"; GitHub adapter), Stage 6c. Propose the 0.10
  sentences under Decisions; the coordinator writes the plan. Proposed: "`source.redeclare` (no params): what the
  source would declare has changed; the host starts its provider again, which declares and lists again. It is not a
  crash."
- Area: `core/src/provider.rs` (the event), `host/src/sources.rs` and `host/src/corpus_service.rs` (the restart),
  `packs/github/src/watch.ts` and `provider.ts` (when to send), the generated SDK types.
- Rust changes: run the full `cargo nextest run --workspace`.
- Open choice for the builder (record under Decisions with what the tests showed): whether the host restarts at once
  or on the next use, as a digest change does today. Recommend the same as a digest change.
