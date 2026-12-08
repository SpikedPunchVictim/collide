---
id: ts-0171-ds
kind: task
status: done
title: "Daemon: a source that could not check has one Queue item"
owners: []
links:
  - { type: blocked-by, to: ts-0170-gh }
---

## Goal

A source that "could not check" (an expired token, no network, a repository that moved) keeps its tasks, removes
nothing, and raises one Queue item that names the cause and the fix and lets the person retry. Plan section 0.2 ("A
check that cannot finish") describes it.

What exists. The corpus half is built: `Corpus::mark_stale` keeps a source's last tasks, `reconcile_by_source` skips a
stale source so a full list never removes on its account, and `task.list` lists `stale_sources` with the reason. The
daemon marks a source stale on `source.stale` and when a start fails (`failed_to_start`, `mark_source_stale` in
`host/src/corpus_service.rs`), and rechecks a stale source with a backoff (`relist`). `ts-0168-tq` gives the stale mark
a cause. There is no Queue item for it. `QueueKind` (`core/src/owner/queue.rs`) has 19 kinds, among them `Conflict`,
`Confirmation` and `NetworkHost`, and no "could not check" text exists for a source. `AnswerKind` has `Retry`, `Proceed`
and `Dismiss`. `QueueItem` has no board or source field, and `QueueListParams.board` is not read: the daemon's
`queue_list` (`host/src/daemon.rs`) returns the file runs' items (`shared.file_runs.queue_items`) filtered by kind.
`host/src/queue.rs` is the persisted store of stored items. `queue_answer` handles confirmations, queued writes and file
runs. The app renders a kind in `app/src/loop/Queue.tsx`, and `QUEUE_KIND_WORDS` in `app/src/components/words.ts` is a
total map over `QueueKind` (it already has `unverified: 'Could not be checked'`, which is another kind's words).

What this adds.
- `QueueKind::SourceCheck`: one item for each stale source of a board. It is derived from the corpus, not stored: it
  exists while the source is stale and is gone when the source is fresh. The title is Collide's own words for the cause
  (`auth`: "Sign in again to check <source>"; `network`: "Could not reach <source>"; `rate_limit`: "<source> is rate
  limited"; `missing`: "Locate the repository of <source>"; `other`: "<source> could not be checked"). The reason the
  source gave is the detail, as plain text; it already names the fix (for GitHub, `ts-0172-xc` writes it). No task text
  is in either.
- An additive optional field on `QueueItem` for the source's name (for example `source`), set only by this kind. The
  daemon's `queue_list` merges the derived items of the board's stale sources with the file runs' items, filtered by the
  same kinds, with an id that stays the same for the same source while it is stale. `queue_answer` gets a branch for an
  item of this kind: it finds the source by that field.
- Answers `Retry` (relist that source now; a success makes it fresh and removes the item, a failure leaves one item)
  and `Dismiss` (hides it until the source is fresh and stale again; held in memory, so a restart shows it again).
- A source that fails to start (its program is missing) raises the same item with cause `other`.
- A stale source whose notice is `quiet` (`ts-0168-tq`) raises no item: it is stale and keeps its tasks, and nothing
  is in the Queue for it. The GitHub pack sends it for a board whose repos come from its `origin` alone with `gh`
  signed out, where the hint is the first-run check and the empty board's line (owner, 2026-12-07).
- `Queue.tsx` renders the kind with its title, detail and the two answers. The kind's words go in
  `QUEUE_KIND_WORDS` (`app/src/components/words.ts`) and, if it holds a per-kind table, `app/src/loop/words.ts`; the
  words for `source_check` are not the words of `unverified`.
- "Continue anyway" (`Proceed`) is not added. Nothing is held yet (no run, Up next or hold exists before Stage 9), so
  there is nothing to release. It is carried to Stage 9.

## Success criteria

- A fake provider's `source.stale` with cause `auth` gives exactly one Queue item in `queue.list`, with the title above
  and the reason as detail. A second notification does not add another.
- While stale, a full `list` that returns nothing removes no task, and `task.list` still shows the cached ones.
- `Retry` relists. With the provider healthy, the source is fresh and the item is gone. With it still failing, there is
  still one item.
- `Dismiss` hides the item. After the source is fresh and stale again, it is back.
- A source that cannot start has one item with cause `other`, and the board's other sources are unaffected.
- A board with a stale source and a file run in the Queue lists both, each once.
- A `quiet` stale notice gives no Queue item, and the source's tasks stay.

## Tests

Write these first.

- Socket tests in `host/tests/` with a fake provider (`host/tests/fixtures/`) that goes stale, recovers and fails
  again on command, the shape of `daemon_corpus.rs`: item count, title, detail, Retry, Dismiss, a restart, a source
  that does not start, and a stale source beside a file run.
- A `core` serde test of `QueueKind::SourceCheck` and of the new field, and the schema and generated-type checks.
- `Queue.tsx` component test for the kind, as `app/test/loop-view.test.tsx` does for confirmations, and the total-map
  check of `QUEUE_KIND_WORDS` still passing.

## Notes

- Area: `core/src/owner/queue.rs`, `host/src/corpus_service.rs`, `host/src/daemon.rs` (`queue_list`, `queue_answer`),
  `app/src/loop/Queue.tsx`, `app/src/components/words.ts`, `app/src/loop/words.ts`, `app/test/`, `host/tests/`.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test that
  runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp
  root, as `host/tests/common/mod.rs` `TempRoot` does. A temp repository sets `GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` to empty files.
- Stage 5 items run one at a time, in link order. Nothing here runs a real `claude`. No dependency is added.
- A start failure now raises a Queue item where before it only marked the source stale and logged it. The
  recommendation is yes, for one wording of one problem; the alternative is the item for a typed cause only.
- `ts-0113-ck` has a note about a keychain check of `gh`. The code has no such check (`CheckId::GhLoggedIn` in
  `core/src/owner/board.rs` is declared and never produced), so this item does not use it. `ts-0289-fe` produces it.
- Owner decisions: none recorded yet. The recommendations stand until the owner answers at the split.

### Built

- `core/src/owner/queue.rs`: `QueueKind::SourceCheck`; optional `source` and `detail` on `QueueItem` (set only by this
  kind, skipped when absent); `source_check_title(cause, source)` with the five titles. `core/src/corpus.rs`:
  `Corpus::stale_marks()`, which `list` now uses too.
- `host/src/corpus_service.rs`: `BoardCorpus::source_checks()`, `retry_source`, `dismiss_source_check`,
  `Corpora::started()`. A failed start of a declared source is a source check with cause `other`; a `quiet` stale
  source gives none, and its tasks stay. A dismissal is kept in memory and cleared when the source is fresh.
- `host/src/daemon.rs`: `queue_list` merges the derived items (id `source-check:<board>:<source>`, answers Retry and
  Dismiss, same `kinds` filter) with the file runs' items; `queue_answer` has a branch that finds the source by the
  item's `source`. Retry relists that source under the board's look lock: success removes the item, failure leaves one.
- `CorporaConfig.checks_changed` and `Inner::report_checks` (service) and its use in `make_corpora` (daemon): the
  `queue.changed` notice for a source check that came or went (see Decisions).
- Tests first, red seen at runtime (11 host tests failed before the derive existed; 4 `queue.changed` tests timed out
  before the hook existed): 17 socket tests in
  `host/tests/daemon_corpus.rs`, 4 serde and title tests in `core/tests/source_check.rs`, 2 in
  `app/test/queue-kind-words.test.ts`. `pnpm gen` refreshed `schemas/QueueList*` and the pack-sdk types.
- `app/src/components/words.ts`: `QUEUE_KIND_WORDS.source_check` is `Source unreachable` (mock note 100, approved).
- Existing tests that read the whole Queue now see the built-in `plan` source's item when its provider cannot start
  (bundle not built, or no `node` on the PATH): `host/tests/person_only.rs` leaves source checks out of its `queue()`
  helper; `app/browser/loop.spec.ts` puts `node` on the world's PATH so `plan` starts.
- Cost of `queue.list` on a board with no stale source: one lock of the board's state and a pass over its stale marks
  and failing starts, all in memory. No provider call, no I/O.
- Gates: build, clippy `-D warnings`, fmt, `pnpm build:packs` (also with `--out`), typecheck, `pnpm check`, app build,
  `pnpm test` (vitest 2343, Playwright 369 after the loop.spec fix) all green. Full nextest 6388 of 6393 passed; the 5
  failures were `person_only` (fixed as above; they pass, with the other 158 tests of the touched files).

### Decisions for the owner

- A start refused for trust (an untrusted pack, a line that does not load) raises no item: the trust flow settles it,
  and it is not a check that could not finish.
- The item's time (`since_ms`) is when this daemon first saw the source unable to check, so it restarts at a daemon
  restart, as does a Dismiss.
- A derived item sends one `queue.changed` when the set of a board's visible source-check items changes: `added` and
  `removed` are the ids (`source-check:<board>:<source>`), `count` is the whole Queue's size as `queue.list` with no
  params gives it. Nothing is sent when the set is the same (a recheck that finds the same stale source, a retry that
  fails again, a quiet notice). The way: `CorporaConfig.checks_changed`, a hook next to `record`. The service keeps the
  set it last reported and compares it at the points where a mark, a failing start or a dismissal can change it (the
  first listing, each look and retry, a relist, a failed start, a stale notice from the provider, a Dismiss), with no
  lock of the state held; the daemon turns the call into the notice through the hub, one at a time so the counts are in
  order. A hook was chosen over a poll in the daemon because the service is the only one that knows when a mark moves,
  and over recording a corpus event because the Queue's notice is not an event. A service that is ended and started
  again (a restart of the board's service) reports its items as added again.
- `queue.list` with an explicit `board` does not start that board's service, so a never-opened board shows none.
- The chip is `Source unreachable` (note 100). `Queue.tsx` keeps the generic card for this kind; the card is built in
  `ts-0289-fe`.
- In the browser worlds the plan source now needs `node` on the PATH or it shows as a Queue item: any new spec that
  asserts an empty Queue must use the `path` plan option.

### Not done, by design

- The mock (`docs/mockups/board.html`) is not edited.
- No Retry or Dismiss buttons and no new card in `Queue.tsx` (`ts-0289-fe`); the daemon answers exist for them.
- No `Proceed` ("Continue anyway"): carried to Stage 9.
- The IMPLEMENTATION_PLAN.md and the item's frontmatter are untouched.
- The `count` of a `queue.changed` the file runs' own Queue sends still counts its own items only; a source-check
  notice counts the whole Queue. No client reads `count` today (the app lists the Queue again on any notice), so the
  two are left as they are; one count for both is for the first client that shows it (reviewer, 2026-12-07).
