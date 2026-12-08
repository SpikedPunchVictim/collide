---
id: ts-0174-wf
kind: task
status: done
title: "GitHub pack: watch, ETags, the full reconcile and removals"
owners: []
links:
  - { type: blocked-by, to: ts-0173-ku }
---

## Goal

An edit on GitHub reaches the corpus within a poll, a deleted or transferred issue leaves it within a reconcile, and a
token that expires mid-run makes the source "could not check" with nothing removed.

What exists. `ts-0172-xc` gives the client with ETag and `If-None-Match` support, the cause classes and the rate-limit
headers. `ts-0173-ku` gives `list`, `get` and the task mapping. `core/src/provider.rs` has `task.changed` (with `from`,
`to`, `diff`, `cause: remote`), `task.removed` (`Deleted`, `Transferred`, `Unknown`) and `source.stale`. The daemon
applies `task.changed` with a `get` when the diff names more than the status (`apply_changed` in
`core/src/corpus.rs`), relists a stale source with a backoff, and at start lists every source in full. Core's startup
list already reconciles the persisted cache against the pack's `list` (`reconcile_by_source`, cause `unknown`), so
start-time removal of what is gone is done by `list` being a full read (revision 22, plan section 0.2).

What this adds.
- `watch`: one poll loop per repo, every `pollSeconds`. It lists `state=all&sort=updated&direction=desc` with
  `since` set to the newest `updated_at` seen less one second, and sends
  `If-None-Match` with the ETag of the first page. A 304 (free against the rate limit) changes nothing. An issue
  whose `updated_at` differs from the pack's known version gives a `task.changed` with `cause: remote`,
  `from` and `to` states, and a `diff` over status, title, labels and assignees; a new issue has
  `from: null`. The pack holds the known versions in memory, seeded by `list`.
- A full reconcile every `reconcileSeconds`, and at `watch` start when the last one (a timestamp in a file in
  `COLLIDE_PACK_DATA`) is older than the period. It re-lists the window of `ts-0173-ku` for every repo and, for each
  known key that is absent, asks `GET /repos/<repo>/issues/<n>`: 404 or 410 gives `task.removed` `Deleted`; 301 gives
  `Transferred`; 200 (the issue left the window, closed long ago) gives `Unknown`. A key that is present and changed
  gives a `task.changed`. A reconcile that could not read every repo emits nothing and records no time.
- Pacing from the rate-limit headers: below 50 remaining, the interval doubles until the reset; at zero, the source is
  stale with cause `rate_limit` and polling resumes at the reset.
- Failure: a 401, a network error or a missing repo sends `source.stale` with the cause class and the fix, once, and
  pauses polling. The daemon's relist (with its backoff) is the retry; a successful `list` resumes polling. Nothing is
  removed while it is paused.
- `actor` is left off `task.changed`: the issues list does not say who edited, and the events API costs a request for
  each issue.

## Success criteria

- A fixture issue edited on the fake API (title, label, close) gives one `task.changed` within one poll, with cause
  `remote`, the right diff and the new version. No change gives no notification.
- After the first poll the next one sends `If-None-Match`, the fake answers 304, and nothing is emitted.
- A new issue arrives with `from: null`.
- A deleted issue, a transferred one (the fake answers 301) and one that left the window give `task.removed` with
  `Deleted`, `Transferred` and `Unknown`, within one `reconcileSeconds`. A repo that fails during the reconcile
  removes nothing.
- A reconcile is due at start when the stored time is older than the period, and runs before the first poll; when it
  is younger, none runs until it is due.
- An expired token mid-watch (the fake API answers 401) sends one `source.stale` with cause `auth`, emits no removal,
  stops polling, and resumes after a successful `list`.
- A rate limit near zero slows polling and at zero marks the source stale with cause `rate_limit`.

## Tests

Write these first.

- `packs/github/test/` poll and reconcile tests with `vitest` fake timers and the fake API: edit, no change, 304, new
  issue, each removal cause, a failing repo, the due-at-start rule with a stored time, the token expiry and the resume,
  the rate-limit pacing. The loop takes its clock and timers as parameters of the provider's factory, so a test needs no
  real wait.
- A stdio test of `watch` with `pollSeconds: 1` and the fake API (a real wait of a few seconds, at most).
- A daemon test in `host/tests/`: the real pack with `pollSeconds` and `reconcileSeconds` small, an edit shows in
  `task.list`, a delete leaves it, and an expired token marks the source stale and leaves the tasks.

## Notes

- Area: `packs/github/src/` (a poll and a reconcile module), `packs/github/test/`, `host/tests/`.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test that
  runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp
  root, as `host/tests/common/mod.rs` `TempRoot` does. A temp repository sets `GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` to empty files. No test, build or builder runs the real `gh`, reads a real token or reaches
  GitHub: `gh` is a script in the test's own temp folder, first on the `PATH` the test builds, and the API is the fake
  server of `packs/github/test/support/` on a loopback port.
- `updated_at` has one-second granularity, so two edits in one second have one version and a write between the
  conflict check and the write is not seen (plan section 0.10 states the race). The one-second overlap of `since`
  and the known-version map make a repeat harmless. It is not removed here.
- Defaults are a recommendation: poll 30 s (a 60 s criterion has room for one slow poll), reconcile 3600 s. They are
  settings of the pack, per `ts-0172-xc`. The 60 s criterion itself is measured by the owner in `ts-0177-hd`.
- Stage 5 items run one at a time, in link order. Nothing here runs a real `claude`. No dependency is added.

### Built

- `packs/github/src/watch.ts` (new): `createWatcher`, the loop. One timer chain: each `pass` is a reconcile when due,
  else a poll, and a poll that passed the cap becomes a reconcile. `poll` lists `state=all&sort=updated&direction=desc`
  with `since` (the newest known version of the repo less 1 s, never before the closed window) and the ETag of the
  first page; the poll keeps the ts-0173 closed window with `closedBefore`. `reconcile` re-reads the window with
  `list`'s own reader and asks `causeOf` (`GET /repos/<repo>/issues/<n>`: 404 and 410 `deleted`, 301 `transferred`,
  200 `unknown`) for each known key that is absent. Versions, ETags and the time are committed in `apply` only when the
  whole pass read well and no `list` came between (a `generation` counter). `nextAfter` paces from the rate-limit
  headers. `LAST_RECONCILE_FILE` (`last-reconcile`, epoch ms) is read at `start` and written by `writeLast` through a
  temp file and a rename. `realTimers` are unref'd.
- `packs/github/src/changes.ts` (new): `diffOf`, the `diff` of a `task.changed`.
- `packs/github/src/provider.ts`: `githubSource` is the factory (`githubProvider` is its handlers); it takes `timers`,
  `now` and `packData` (default `COLLIDE_PACK_DATA`, none when unset) and returns `{ handlers, stop, idle }`.
  `initialize` resets and configures the watcher (`pollSeconds` at least 1, default 30; `reconcileSeconds` at least 5,
  default 3600); `list` seeds it; `watch` starts it after the answer; `failed` makes a loop failure the source's stale
  cause and tells it once through `tell`. `serveGithub` stops the loop when stdin ends.
- Tests: `packs/github/test/watch.test.ts` (25, vitest fake timers over the fake API), the stdio test `watch with
  pollSeconds 1 tells an edit, ...` in `provider-stdio.test.ts`, and `host/tests/daemon_github_watch.rs` (3). Support:
  `packs/github/test/support/fake-github.ts` (`resetAt`, `hold`, a closed connection after each answer: a kept-alive
  socket stalled each test 6 s under fake timers) and `host/tests/common/fake_github.rs` (the read of one issue with
  `gone` answers 301 and 410, and `reject_token`).
- Seen red at runtime:
  - `watch.test.ts`: 21 of 24 failed against a provider whose watch did nothing; the 3 that passed there (no change, no
    request after a failure, no file with no data folder) cannot be red against a no-op and are guarded by the others.
    `a reconcile that overlaps a list is dropped` fails with the `generation` check removed. The poll-overlap test
    stays green without it (the poll compares after the list has seeded), so it is a behaviour test only.
  - The stdio test fails with the loop's start made a no-op (it times out waiting for `task.changed`). Removing
    `unref` alone does not fail it: stdin ending calls `stop`, which clears the timer.
  - The three daemon tests fail with the loop's start made a no-op (each waits out its 35 s deadline).

### Decisions for the owner

The choices delegated are taken as recommended: poll every 30 s, reconcile every 3600 s, `actor` left off.

Choices made while building, each easy to change:
- The cap. A poll whose pages pass 1000 does not emit what it read: the pass becomes a full reconcile. A first poll
  after a long gap is bounded the same way (a repo with more than 1000 changes since falls back to a reconcile). A
  reconcile that is also capped fails like `list`: stale with cause `other`, nothing removed. Alternative: emit the
  first 1000 and go on from the oldest seen; it loses order and needs a cursor. Recommend the fallback.
- Diff keys. They follow core's `diff_of`: `status`, `title`, `kind`, `fields.<name>`, `labels` and `owners` (the
  assignees). `body` is added; core has no such field, so a body edit makes the daemon `get` the task again, as any
  key other than status and category does.
- Pacing. Below 50 remaining the interval doubles once (not again and again) until the reset. At zero the pack tells
  `rate_limit` (cause class, reset time) and waits until the reset by itself. The other failures (401, network, missing
  repo) pause until the daemon's `list`. Alternative: pause on a rate limit too and wait for the daemon's relist,
  whose backoff may be longer than the reset. Recommend the own resume.
- A pass that overlaps a `list` is dropped whole; the list's answer stands. Nothing is lost: the next poll compares
  with what the list seeded.
- A reconcile that is due replaces that tick's poll, so it can run up to one poll interval late. A due reconcile at
  `watch` start runs at once.
- A failed write of the time file goes to stderr and is not a failure of the pass; the next reconcile is then due again
  at the next start.
- An issue that is known, closed before the window, and then touched is announced as a change, and the next reconcile
  removes it as `unknown`. The corpus already holds it, so this is the less surprising order.
- The timers and the clock are parameters of the factory (`GithubOptions.timers`, `now`), so a test steps a
  fake clock; a test ends the loop with `stop` and waits for it with `idle`.

Proposed plan text (`IMPLEMENTATION_PLAN.md` is not edited here), for 0.10, GitHub:
"The GitHub pack watches by polling: every `pollSeconds` (default 30) it lists each repo's issues updated since the
newest it knows (with the ETag of the first page, so an unchanged repo costs nothing), and tells a `task.changed` with
cause `remote` for each one whose `updated_at` differs; it never sends an `actor`. Every `reconcileSeconds` (default
3600, at least 5), and at start when the last one is older, it re-reads the whole window and removes each known issue
that is absent, with the cause GitHub gives for it (`deleted`, `transferred`, `unknown`); a reconcile that could not
read every repo removes nothing. The pace follows the rate-limit headers. A 401, a network error or a missing repo
sends one `source.stale` and pauses the watch until the daemon's next successful `list`; a poll that passes 1000
issues becomes a full reconcile."

### Not done, by design

- No write to GitHub (`ts-0175-gz`), and no `actor`.
- No webhooks and no events API: the watch is a poll.
- The 60 s edit-to-board time is measured by the owner in `ts-0177-hd`; here the tests use 1 s polls.
- No new UI: a stale cause from the watch is shown as the existing stale causes are.
