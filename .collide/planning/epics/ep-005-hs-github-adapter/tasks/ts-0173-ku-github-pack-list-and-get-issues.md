---
id: ts-0173-ku
kind: task
status: done
title: "GitHub pack: list and get issues and pull requests"
owners: []
links:
  - { type: blocked-by, to: ts-0289-fe }
---

## Goal

The pack reads the issues and pull requests of the board's repositories into tasks: a full `list`, a `get` by id, the
status mapping, the provenance, and the reason a task cannot be launched.

What exists. `ts-0172-xc` gives the pack, the token, the client (paging, ETag, failure classes), the declared
contract, the fake `gh` and fake API, and the fixtures; `list` answers empty and `get` answers none. `ts-0168-tq`
gives `board.repos`, `board.origin` and `Task.provenance`. `core/src/provider.rs` has the `Task` and `ItemState`
shapes. The corpus reconciles a full `list` against its cache and removes what is absent, for a source that is not
stale (`reconcile_by_source`).

What this adds.
- The repos read are the effective set of `ts-0172-xc`: `board.repos`, or `[board.origin]` when that is empty and the
  origin is on GitHub. `list` and `get` below use it wherever they say "the board's repos".
- `list`: for each repo of that set, two listings with `per_page=100`: every open issue
  (`state=open&sort=updated&direction=desc`) and the issues closed in the last `closedDays` days
  (`state=closed&since=<now - closedDays>`). A closed issue older than the window is not in the corpus. The issues
  endpoint also returns pull requests (an entry with a `pull_request` object), and they are kept.
- The task for an issue: key `github:<owner>/<repo>#<n>`, id `<owner>/<repo>#<n>`, `title`, `body` (null reads as
  none), `version` the issue's `updated_at`, `labels` the label names, `owners` the assignees' logins, `links` none,
  `kind` `issue` or `pull-request`, and `fields` `repo`, `number`, `url` (the `html_url`), `state_reason`,
  `launchable` and `launch_reason`. Status: open is `open` (category ready); closed with `state_reason` `not_planned`
  is `not_planned` (dropped); any other closed is `closed` (done). Milestones are not mapped to collections.
- `provenance`: `author` is the issue's `user.login`, `association` its `author_association`.
- Launchability: an issue is launchable only when its repo is `board.origin`. Any other repo's issue has
  `launchable: false` and a `launch_reason` ("No board here for <repo>: launch from a board in that repository"), and
  so has every pull request ("A pull request is read-only here"). With no origin the reason says the checkout has no
  GitHub origin. Core reads neither field yet.
- `get(id)`: `GET /repos/<repo>/issues/<n>`; it returns the same task as `list`. A 404 or 410 (deleted) and a 301
  (transferred) answer "no such task". An id of a repo that is not in the set answers none.
- Limits: a listing that would pass 1000 issues for one repo stops with a `source.stale` of cause `other` whose reason
  says to lower `closedDays`; nothing partial is returned.
- A repo that cannot be read (404, 401, 403, network) fails the whole `list` with the cause classes of `ts-0172-xc`, so
  the corpus never reconciles against a partial list. The rate-limit headers are read; at zero remaining the call
  fails with `rate_limit` and the reset time.

## Success criteria

- `list` over two fixture repos returns each issue with the right key, id, title, labels, assignees, version, `fields`
  and status: open, closed as completed, and closed as not planned map to `open`, `closed` and `not_planned`, and so to
  ready, done and dropped.
- A pull request in the issues list is a `pull-request` task, `launchable` false, with its reason. An issue of the
  origin repo is launchable; an issue of another repo is not, and says why. A null body gives no body.
- The eight `author_association` values of the fixtures reach `provenance.association`; the `trust` variable of a view
  (`ts-0168-tq`) is `trusted` for the first three and `untrusted` for the rest.
- Paging over three pages returns all issues once. A closed issue outside the window is absent. A listing over the cap
  is a stale source with a reason, not a short list.
- `get` returns the task `list` returned, and answers none for a deleted, transferred or unknown id.
- With one repo unreadable the whole `list` fails with the cause, and a core reconcile against it removes nothing.

## Tests

Write these first.

- `packs/github/test/` mapping tests from fixture issues to tasks (a table over status, state reason, null body, labels,
  assignees, association, pull request, origin and other repo, no origin).
- Provider tests over stdio against the fake API: `list` with paging, the closed window (the fake checks `since`),
  the cap, an unreadable repo, `get` for found, 404, 410 and 301.
- A daemon test in `host/tests/` with the real pack on a temp board, the fake `gh` first on the `PATH` that the
  `clean_shell` variant of `ts-0172-xc` gives the daemon's base environment, and the fake API on loopback: `collide
  tasks` lists the issues, a view with `trust == "trusted"` (`ts-0168-tq`) keeps the right ones, and
  `task.list` carries the provenance.

## Notes

- Area: `packs/github/src/`, `packs/github/test/`, `host/tests/`.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test that
  runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp
  root, as `host/tests/common/mod.rs` `TempRoot` does. A temp repository sets `GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` to empty files. No test, build or builder runs the real `gh`, reads a real token or reaches
  GitHub: `gh` is a script in the test's own temp folder, first on the `PATH` the test builds, and the API is the fake
  server of `packs/github/test/support/` on a loopback port.
- Owner's choices in the proposal of the split: the closed window (recommend 30 days; the alternative is every closed
  issue, which costs many pages on an old repo), and "launchable means the board's own repository" (recommend; the
  alternative is every repo named in `board.yaml`, which Stage 9a cannot launch across boards anyway).
- Decisions: all-or-nothing `list` on an unreadable repo (recommend; the alternative, one stale mark for each repo, has
  no place in the protocol). A hand-made `fields.launchable` is the recommendation over a new core field, because
  cross-board launch is Deferred in the plan.
- Issue text is shown, never fed to an agent, in Stage 5: it reaches a run only from Stage 9 (0.9 trust rule), which is
  why the trust level is kept on every task.
- Stage 5 items run one at a time, in link order. Nothing here runs a real `claude`. No dependency is added.

### Built

- `packs/github/src/issues.ts` (new): reads one entry of the issues endpoint (`readIssue`; an entry it cannot read is
  an error), maps it to a task (`taskOf`: key, id, title, body, version, kind, labels, owners, `fields`, provenance,
  status, launch reason), and the closed-window helpers (`windowStart`, `closedBefore`).
- `packs/github/src/provider.ts`: `list` reads each repo of the effective set (open listing, then closed listing with
  `since`), `get` reads one issue, both over the client of `ts-0172-xc`. `initialize` reads `closedDays` (a positive
  whole number, else 30) and the board's `origin`.
- `packs/github/src/api.ts`: a page limit (`TooManyPages`, 10 pages of 100 per listing), a rate-limit pre-check, and a
  `get` that can refuse a redirect.
- Tests: `packs/github/test/issues.test.ts` (mapping), additions to `provider-stdio.test.ts`, `provider.test.ts` and
  `api.test.ts` (paging, window, cap, failures, `get`), fake API and fixtures extended. Daemon tests:
  `host/tests/daemon_github_issues.rs` with the fake API `host/tests/common/fake_github.rs`, and `Rig::restart` in
  `host/tests/common/plan_rig.rs`.
- Seen red at runtime: the stdio and direct provider tests against the empty-list provider, the mapping tests against
  the stub, and all six daemon tests with `list` made to return nothing. The `get` tests for 404, 410 and an unknown
  repo were green before the change (the old `get` answered none), so they are not red-provable; the 301 test is red
  without the redirect refusal, and the rate-limit tests are red without the pre-check.

### Decisions for the owner

The choices delegated on 2026-12-07 are taken as recommended:
- The closed window is `closedDays` (default 30).
- Launchable means the board's own `origin` repo.
- An unreadable repo fails the whole `list`.
- `fields.launchable` and `fields.launch_reason` are hand-made fields, not a new core field.

Choices made while building, each easy to change:
- Case. Repo names compare without case (the set, the origin, `get`). The task key and id keep the case GitHub
  returns, read from the issue's `html_url` when it names the requested repo ignoring case. A repo named twice in
  different case is read once.
- The cap. A listing is at most 10 pages of 100; an eleventh page is the cap. The open-listing reason states the
  limit and does not advise `closedDays`; the closed-listing reason says to lower `closedDays`. `source.stale` is sent
  first (cause `other`, quiet for an origin-only board), then `list` fails, so the corpus keeps what it had.
- Rate limit. After a response with zero remaining, a later call before the reset time fails at once with
  `rate_limit` and sends no request. A 403 that is not a rate limit has cause `auth`, naming the Issues permission.
- `get` refuses redirects: a 301 (transferred) answers none, as do 404 and 410. A closed issue outside the window is
  still returned by `get`; only `list` applies the window.
- A persistent failure does not repeat its stale notice; a recovery clears it.
- A malformed issue fails the whole `list` (cause `other`), like an unreadable repo.
- If an issue is in both listings, the closed one wins.

Proposed plan text (`IMPLEMENTATION_PLAN.md` is not edited here), for 0.10, GitHub:
"The GitHub pack lists each repo's open issues and pull requests and the issues closed in the last `closedDays` days
(default 30), at most 1000 per listing; a listing over that, or any repo that cannot be read, fails the whole `list`
after a `source.stale`, so the board keeps what it had. Repo names compare without case; the key keeps GitHub's case.
`fields.launchable` is true only for an issue of the board's own origin repo."

### Not done, by design

- No core field for launchability; core reads neither `launchable` nor `launch_reason` (the Queue and UI items do).
- No milestones as collections, no comments, no timeline, and no write to GitHub.
- No incremental reading by ETag or `since` for open issues: every `list` is whole.
- Issue text never reaches an agent in this item (Stage 9).
