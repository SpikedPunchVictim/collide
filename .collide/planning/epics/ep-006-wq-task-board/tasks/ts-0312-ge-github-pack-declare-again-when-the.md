---
id: ts-0312-ge
kind: task
status: done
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

### Built

- Core: `source.redeclare` (no params, unknown params refused) reads into `ProviderEvent::Redeclare`, beside
  `source.stale`; the schema registry has `SourceRedeclare`; `pnpm gen` wrote the SDK types and leaves no diff.
  `ProviderNotifications` in the pack SDK has the new name.
- Host: the pump of a source knows the start (`instance`) it reads. On `Redeclare` it stops only that start
  (`Sources::restart_source` and `Slot::stop_instance`), then wakes the look of the source, so the next use starts a
  new provider that declares and lists again. A redeclare from a start that was already replaced does nothing, so two
  in one start give one new start. A stop is not a crash and does not count toward the crash limit. No second restart
  mechanism: it is the digest-change path (stop, the next use starts).
- GitHub pack: `source.redeclare` is sent once per difference, never while the source is stale. It is sent when a
  recheck or a `list` finds that what the source would declare differs from what it last declared (a start that could
  not read GitHub, then a pass or recheck that can), or when a pass or a `list` reads an item whose Status option is
  not in the declared list. `watch.ts` has a `projectsRead` hook, called after a project pass is applied. The plan pack
  and scratch send nothing and are unchanged.
- Tests, each seen red at runtime before its code:
  - core: `source_redeclare_with_no_params_reads_into_its_event` (and the exhaustive lists that name each event).
  - host, on the fake provider script (`daemon_corpus.rs`):
    `a_source_redeclare_stops_the_provider_and_starts_it_again_which_declares_and_lists_again`,
    `a_source_redeclare_is_no_crash_so_the_source_can_ask_again_past_the_crash_limit`,
    `a_source_that_sends_redeclare_twice_in_one_start_is_started_once`.
  - pack, on the TS fake (`watch.test.ts`): 'a pack started while GitHub fails asks to be declared again at the first
    pass that reads', 'an option added to a project while the pack runs is one source.redeclare at the next pass',
    'a pass and a check that find nothing new send no source.redeclare'.
  - daemon, end to end (`daemon_github_watch.rs`):
    `a_source_that_started_stale_lists_a_task_in_an_option_the_mapping_omits_under_its_own_status_once_it_reads`.
    The Rust fake (`host/tests/common/fake_github.rs`) gained one Project over GraphQL (`ProjectLookup`,
    `ProjectItems`; any other operation is a 500). With the pack's send neutered, the test timed out waiting for the
    task: it was an invalid entry. Restored, it passes.

### Decisions for the owner

- Plan text for 0.10, in the provider notifications: "`source.redeclare` (no params): what the source would declare
  has changed; the host starts its provider again, which declares and lists again. It is not a crash."
- Restart at once or on the next use. Built: as a digest change does. The provider is stopped when the event is read
  and the source's look is woken, so the new start is made by the next use, which is at once for a source with a
  watch. The tests showed the list after a redeclare comes from the new start with no daemon restart, and that a
  second redeclare from the old start is ignored. Recommended: keep this; a restart inside the pump would be a second
  mechanism and would race the stop of the provider that is still being read.
- Only a source with `capabilities.watch` has a notification reader, so only it can send `source.redeclare`. The
  GitHub pack has it. Recommended: say so in the plan sentence, or let every source be read; the first costs nothing.

- Reviewer (2026-12-08): took the Decisions as recommended, the 0.10 sentence to say only a watching source sends
  it. Re-ran the github pack's tests (341), `provider_protocol` (97) and the four changed host test files (148); then
  `cargo build` and the whole `pnpm test` (381 browser specs), since the builder's last browser run came before its last
  host edit: all pass. With the host's restart taken out of `redeclare`, the three host tests and the daemon test were
  red; restored. Found: nothing bounds how often a source can ask, so a pack that asks on every start restarts without
  end. Filed as `ts-0313-vw`, before `ts-0298-qa`.

### Not done, by design

- A source without a watch cannot send it (no pump reads its notifications).
- An option added to a project and held by no item is seen at the next recheck of the start, not by a pass: a pass
  can only see an option an item holds.
- No change to the plan pack, scratch, the digest path or the crash limit. IMPLEMENTATION_PLAN.md is not edited.
