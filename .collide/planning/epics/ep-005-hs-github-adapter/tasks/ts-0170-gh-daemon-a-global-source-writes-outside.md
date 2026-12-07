---
id: ts-0170-gh
kind: task
status: done
title: "Daemon: a global source writes outside a checkout and restarts with its block"
owners: []
links:
  - { type: blocked-by, to: ts-0169-mn }
---

## Goal

A source whose tasks are global (GitHub) writes without waiting for a checkout, records its change as remote, and
restarts when the repos or settings it was started with change.

What exists. `host/src/sources.rs` `Source::writes_checkout()` is true for every pack, so a write waits for a busy
checkout and for the line lock (`host/src/write_guard.rs`, `ts-0114-hr`), and `Source::write_cause()` is `Worktree`
for every pack. `Source::declared()` gives the `InitializeResult`, and its `scope` is `global` or `ref`. A `Slot`'s
identity is its pack, provider and folder only (`Identity` in `sources.rs`): `Sources::refresh` keeps a running
provider when the identity matches, and `Source::start` reads `config` once, so a change to the board's repos or to a
pack setting does not reach a running provider. `ts-0168-tq` gives a provider `board.repos` and `board.origin` in
`initialize`. The corpus already holds a global source's tasks with no checkout (`ApplyParams.checkout` is optional).

What this adds.
- For a source that declared `scope: global`: `writes_checkout()` is false and `write_cause()` is `Remote`. A write
  goes straight to the provider with no `checkout`. It does not wait for a busy checkout or the line lock, and a queued
  write is not made for it. A `ref` source (`plan`) is unchanged.
- The slot's identity also holds a digest of what `start` sends: the board block and the pack's settings as the layers
  give them. `plan` computes it. A change makes `refresh` stop the old provider and the next use start a new one with
  the new `initialize`; the source is relisted, so the corpus follows (tasks of a repo that left the block are removed
  by the full list). An unchanged digest keeps the process.

## Success criteria

- A write to a global source is applied while the checkout the board sits on is busy with a run, and while the line
  lock is held. A write to the `plan` source in the same state still waits.
- The change event of a global write has cause `remote`, and the provider got no `checkout`.
- Editing `sources.github.repos` in the line's `board.yaml` restarts the provider once, and the next list shows the new
  repo's tasks and none of the removed repo's.
- Changing a pack setting through `collide config set` restarts the provider once. A recheck with nothing changed does
  not restart it.

## Tests

Write these first.

- A fake global provider in `host/tests/fixtures/` (scope `global`, counts its `initialize` calls, returns its params
  and a task or two for each repo it was given), run through the daemon as `host/tests/daemon_sources.rs` does.
- The busy-checkout case of `ts-0114-hr` repeated for a global source (applied) and for `plan` (waits).
- Event cause: the recorded event of a global write is `remote`.
- Restart: edit the board file, assert one more `initialize` with the new repos; edit a setting, assert the same; a
  recheck, assert none.

## Notes

- Area: `host/src/sources.rs` (`Source`, `Identity`, `refresh`, `plan`, `start`), `host/src/daemon.rs` (`write`,
  `judged_write`, `apply_and_record`), `host/src/write_guard.rs`, `host/tests/`.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test that
  runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp
  root, as `host/tests/common/mod.rs` `TempRoot` does. Settings files are fixtures. A temp repository sets
  `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` to empty files.
- Stage 5 items run one at a time, in link order. Nothing here runs a real `claude`. No dependency is added.
- The cause `remote` for Collide's own write is a recommendation: the change lives on the remote side, and the next poll
  sees the same version and emits nothing. The alternative is a new cause, which widens the contract for no reader.
- A global source's write comes from a provider the daemon started with the captured base environment, outside any run's
  sandbox. It is not a run's write, and no run's agent reaches it except through the daemon's task write path (plan open
  question 13). Nothing here widens a run's reach.
- Owner decisions: none recorded yet. The recommendations stand until the owner answers at the split.

### Built

- `host/src/sources.rs`
  - `Source::is_global` (the provider declared `scope: global`). `writes_checkout()` is false for a global source and
    `write_cause()` is `Remote`. `Source::checkout_of` gives none for a global source; `Source::apply` and `preview`
    strip `checkout` from what the provider gets (`for_provider`). A `ref` source, `plan` included, is unchanged.
  - `Planned.digest`, `Identity.digest`, `Slot::new`. `plan` stays pure and leaves the digest empty;
    `Sources::digested` fills it in `Sources::source` before `refresh`. The digest is a hash of the pack's settings
    through the layers (secrets left out) and the `BoardInfo`. A changed digest makes `refresh` stop the old
    provider; the next use starts a new one with the new `initialize`, and the corpus relists.
  - `start` takes the `BoardInfo` that `source` read, so the digest and the `initialize` hold the same block.
- `host/src/daemon.rs`: `apply_and_record` gives the corpus `source.checkout_of(apply)` (none for a global write).
  `write` needed no change: it already skips the guard when `writes_checkout()` is false.
- `host/src/config_get.rs`: `pack_settings_without_secrets` (a secret is a store read; the digest must not do one on
  every request). `pack_config` is unchanged in what it returns.
- `host/tests/fixtures/fake_global_provider.mjs`: scope `global`; counts starts in `started`, keeps `init.json`, lists
  two tasks per repo of `board.repos`, logs each `apply`'s params to `applies.jsonl`.
- `host/tests/daemon_sources.rs`, tests (red at runtime on the unchanged code, with the failure):
  - `a_write_to_a_global_source_is_applied_while_the_checkout_is_in_a_rebase_and_a_ref_source_waits`: red, the global
    write was queued (it also asserts the ref source `fake` still waits, with the same reason as before).
  - `a_write_to_a_global_source_does_not_wait_for_the_line_lock_and_a_ref_source_does`: red, the global write timed
    out waiting for the line lock.
  - `a_global_write_records_a_remote_change_and_the_provider_is_given_no_checkout`: red, cause `Worktree`, not
    `Remote`.
  - `a_trusted_edit_of_the_repos_reaches_the_provider_at_the_next_call_with_one_more_initialize`: red, the provider
    still held `acme/shop`.
  - `a_pack_setting_edited_in_the_users_file_restarts_the_provider_once`: red, the provider still had `hello`.
  - Green before the change too (the code already restarts here, by another path), kept as guards:
    `editing_the_repos_of_the_board_restarts_the_provider_once_and_the_list_follows` (a trust change stops the
    provider while the board file edit is untrusted),
    `a_pack_setting_changed_through_config_set_restarts_the_provider_once`
    (`config.set` calls `stop_pack`), `a_recheck_with_nothing_changed_does_not_restart_the_provider`.
- Origin reads. Before, `plan` read nothing and the checkout's `origin` (`git config --get remote.origin.url`, one git
  process) was read once per provider start. Now it is read once per `Sources::source` call, that is once per task
  get, apply, preview and per source on each corpus recheck. The digest also reads the user config files and resolves
  each planned source's settings once per call.
- Measured: 200 `task.get` round trips on the test board, per request: 828, 857 and 838 ms with the digest, 851 ms
  with it switched off. The difference is inside the noise of the round trip, so the added cost cannot be told apart
  here. It is one git process (a few ms) and file reads per call.

### Decisions for the owner

- **Where the digest is computed.** The item says `plan` computes it. `plan` takes a line only and has no settings
  or checkout, so it stays pure and `Sources::digested` fills the field. Alternative: give `plan` a context argument.
  Recommend: as built (the same `plan` is used by readers that must not read a checkout).
- **Secrets are not in the digest.** A changed secret does not restart the provider until it restarts for another
  reason or `config set` of that pack stops it. Alternative: read the store on each look (a keychain read per call).
  Recommend: as built.
- **`origin` read per call.** An alternative is to cache it per board for a few seconds. Recommend: as built until a
  measure shows a cost; the one git process is small beside the provider round trip.
- **Global write has no checkout.** `apply` and `preview` drop the caller's `checkout` for a global source, so a
  caller that names one is not refused. Alternative: refuse it. Recommend: as built.
- **Plan text.** Added at review to 0.10's protocol list, after the start reconcile.

### Not done, by design

- The GitHub provider itself (its `list`, `apply` and polling): the next items of Stage 5, after `ts-0170-gh`.
- A restart on a changed secret (see Decisions).
- A real-GitHub write: no test reaches the network.
