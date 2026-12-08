---
id: ts-0172-xc
kind: task
status: done
title: "GitHub pack: the pack, the gh token, the API client and the scope check"
owners: []
links:
  - { type: blocked-by, to: ts-0171-ds }
---

## Goal

The built-in pack `collide/github` exists, starts on every board, reads the person's `gh` token, talks to the REST API
through a small client, and checks at `initialize` that the token can do what Issues needs, naming the fix when it
cannot. It lists nothing yet. The first-run page's `gh` check is `ts-0289-fe`.

What exists. Nothing of the pack: `packs/` holds only `plan`. The built-in list is fixed in `host/src/builtin_packs.rs`
(`BUILTIN` is `[(&str, &str); 2]` and `names()` returns `[&'static str; 2]`); `scripts/build-packs.ts` builds every
folder of `packs/` and `app/src-tauri/tauri.conf.json` copies the whole built-in folder, so neither has a list to edit.
Every built-in pack loads on every board (`host/src/board_load.rs` loops `BuiltinPacks::names()`), so this provider
starts on every board, on the `node` of the login shell's `PATH` (`requires.tools`: node 22.18 or later). The pieces to
build on do exist: `@collide/pack-sdk` (`packages/pack-sdk/src/provider.ts`, `context.ts`) serves the protocol over
stdio, and `packs/plan` is the model of a pack: `pack.yaml`, `package.json` (`@collide/pack-plan`; dependencies
`@collide/pack-sdk` (workspace) and `yaml`; scripts `sdk`, `test`, `typecheck`), `tsconfig.json`,
`tsconfig.build.json`, `vitest.config.ts` (`testTimeout` 30 s), `src/main.ts`, `src/provider.ts` and
`test/provider-stdio.test.ts` (its stdio test). A provider gets `initialize { config, root, board }` (`ts-0168-tq`)
with the pack settings through the layers, `COLLIDE_PACK_DATA` as its data folder and the login shell's `PATH`
(`host/src/provider_launch.rs`, `host/tests/base_env.rs`). The source's name is the key of the pack's `providers:` map
in `pack.yaml`. `ts-0169-mn` gives a per-user setting. `ts-0171-ds` turns a `source.stale` with a cause into a Queue
item. `CheckId::GhLoggedIn` is declared in `core/src/owner/board.rs` and never produced.

What this adds.
- `packs/github/`: `pack.yaml` (name `collide/github`, `providers: github: { script: src/main.ts }` as `plan` declares
  its own, `config:` keys `account` (string, `perUser`), `apiUrl` (string, `perUser`, default
  `https://api.github.com`), `pollSeconds` (default 30, minimum 1), `reconcileSeconds` (default 3600, minimum 5),
  `closedDays` (default 30, minimum 1); the last three are `overridable`), `package.json` (workspace package
  `@collide/pack-github`, the same dependencies and scripts as `@collide/pack-plan`, no new one), `src/main.ts`, and
  the `tsconfig.json`, `tsconfig.build.json` and `vitest.config.ts` of `packs/plan`.
- Built-in: one more entry in `BUILTIN` and in `names()` of `host/src/builtin_packs.rs` (both become three). Every test
  that counts the built-ins or lists their names is updated: `host/tests/builtin_packs.rs` asserts
  `["collide", "collide/plan"]` today, and `pack_update.rs`, `pack_manage.rs` and `board_load.rs` use `names()`.
- `initialize` declares scope `global`, id pattern `<owner>/<repo>#<number>`, kinds `issue` and `pull-request`, statuses
  `open`, `closed` and `not_planned` with `categoryStatus` (ready is `open`, done is `closed`, dropped is
  `not_planned`), the fields `repo`, `number`, `url`, `state_reason`, `launchable` and `launch_reason`, the ops
  `setStatus` and `comment` (declared; `ts-0175-gz` implements them), and `capabilities.watch` true, with no `create`,
  `collections` or `preview`. `list` answers an empty list and `get` answers none until `ts-0173-ku`.
- The effective repo set: `board.repos` when it is not empty; otherwise `[board.origin]` when `board.origin` is not
  null; otherwise empty. This is the no-setup open's GitHub source (moved from 6a; revision 25): a board whose
  `board.yaml` names no repos takes its `origin` repository as its source when `origin` is on GitHub.
- An empty effective set (no repos and no GitHub `origin`): the provider answers an empty list, runs no `gh`, makes no
  request and is never stale. Opening such a board costs nothing and shows no error (0.11, no-setup open).
- A non-empty set with `gh` failing (signed out, not installed, an unknown account): `source.stale` with cause `auth`
  and the sign-in words, and a Queue item (`ts-0171-ds`). The origin-only set is the exception (owner, 2026-12-07):
  its notice is `quiet` (`ts-0168-tq`), so the cached issues stay (a stale source removes nothing) and no Queue item is
  raised. The hint of 0.11 there is the first-run `gh` check failing with its fix and the empty board's line
  (`ts-0289-fe`); a person who does not use `gh` is never asked. A stale notice is used, not an empty list, because an
  empty list from a fresh source would make the corpus remove every cached issue.
- The token: `src/gh.ts` runs `gh auth token --user <account>` with `node:child_process` `execFile` (no shell), with
  the provider's own `PATH`. An unset `account` runs `gh auth token` for the account `gh` has active. The token stays
  in memory, never in a log, an error, the pack data or a task. A failure gives cause `auth` and the words "run `gh
  auth login`" (with `--user <account>` when set; "install `gh`" when it is not found).
- The client: `src/api.ts` is a thin wrapper on Node's `fetch` with `Authorization`, `Accept:
  application/vnd.github+json`, `X-GitHub-Api-Version`, a User-Agent of `collide-github`, a timeout, `Link` next-page
  following, ETag and `If-None-Match` support (used by `ts-0174-wf`) and rate-limit headers read on every response.
  It classifies failures: network, 401 as `auth`, 403 with `x-ratelimit-remaining: 0` as `rate_limit` (with the reset
  time), 404 as `missing` (a private repository the token cannot see, a renamed or deleted one), other as `other`.
  Every error text is scrubbed of the token.
- `apiUrl` may only be `https://api.github.com` or a loopback address (`http://127.0.0.1:<port>` or
  `http://localhost:<port>`); anything else makes `initialize` fail with the reason. The token is never sent to another
  host. A repo's files cannot set it (per user).
- The scope check at `initialize`, once for each repo of the effective set: `GET /repos/<repo>`. A classic token's
  `X-OAuth-Scopes` must hold `repo` for a private repo; for a public one nothing is needed to read. A fine-grained
  token has no scopes header, so it is judged by the answer to `GET /repos/<repo>/issues?per_page=1` (404 or 403 names
  "the token needs Issues: read and write on <repo>"). A failure sends `source.stale` with cause `auth` (or `missing`),
  names the fix (`gh auth refresh -s repo`) and answers requests with an error. The write scope is judged at the write,
  in `ts-0175-gz`.
- Test support in `packs/github/test/support/`: a fake `gh` (a script written into the test's own temp folder that
  prints a fixed fake token for `auth token [--user <name>]`, exits 1 for an unknown account or in an "expired"
  mode, and logs each call) and a fake GitHub API on a loopback `node:http` server (serves the
  fixtures, counts requests, speaks ETag, `Link`, `X-OAuth-Scopes` and the rate-limit headers, and keeps mutable
  state for the later items).
- The daemon-test seam for the fake `gh`: a variant of `clean_shell` in `host/tests/common/mod.rs` that takes a
  folder and puts it first on the `PATH` the clean shell prints. `clean_shell(root)` writes a `clean-shell` script that
  prints `env -i HOME=.. COLLIDE_DAEMON_ROOT=.. PATH=<the tests' PATH>`, and tests set `options.shell` to it, so the
  base environment the daemon captures (`host/src/base_env.rs`) holds that `PATH`. Items 0173, 0175 and 0176 use the
  variant. There is no `.zprofile` involved.
- Fixtures in `packs/github/test/fixtures/`, written by hand from GitHub's documented REST shapes (a repo, an issue
  list page, an issue, a pull request in the issues list, an issue event, the error bodies), trimmed, with invented
  logins (`octocat`) and repositories (`acme/edge`). Each file names the REST page it follows in its first key.
- Containment, said once here for the pack: the provider is a daemon child with the captured base environment (not
  the scrubbed one of a run), and holds the token in memory. A run's environment has `GITHUB_TOKEN` and `GH_TOKEN`
  removed, git there has an empty `credential.helper`, and the never-list hook blocks `gh` write verbs (Stage 3e), so
  no run or agent path reaches the pack or its token. GitHub's hosts do not go on a board's allowed hosts for the
  provider: its calls are not a run's. Nothing here adds one.

## Success criteria

- `collide/github` is a built-in: `names()` has three, the bundle is built, and a board with no `sources.github`
  block and no GitHub `origin` lists it with no tasks, no stale mark and no `gh` call (the fake `gh`'s log is empty).
- `initialize` returns the declared contract, which the protocol's schema accepts, and `collide config get
  collide/github.account` shows it as a per-user setting.
- With a fake `gh`, the token is read with `--user <account>`; with no account, without it. A failing `gh` gives a stale
  source with cause `auth` and the sign-in words, and the token appears in no output of the test.
- With a GitHub `origin`, no repos and a signed-in fake `gh`, the effective set is the origin and the scope check runs
  for it. Signed out, the source is stale with cause `auth` and `quiet`, cached issues stay, no Queue item is listed and
  the board opens. With `repos` named and `gh` signed out, the stale notice is not quiet.
- A classic token without `repo` on a private fixture repo gives cause `auth` and the fix `gh auth refresh -s repo`. One
  with it passes. A fine-grained token with a 404 answer names the permission it needs. A repo that is gone gives
  `missing`.
- `apiUrl` of `https://example.com` is refused; the fake server's loopback address is accepted.
- The client follows a three-page `Link`, sends `If-None-Match` after an ETag, treats a 304 as "no change", reads the
  rate-limit headers, and classifies network, 401, rate-limited 403 and 404.
- With no `node` on the login shell's `PATH`, the board still opens and the GitHub source is stale with cause `other`
  (a start failure; `ts-0171-ds`); the other sources are unaffected.

## Tests

Write these first.

- `packs/github/test/` unit tests for `gh.ts` (account, no account, failure, not installed, scrubbing) and `api.ts`
  (each failure class, paging, ETag, timeout) against the fake server.
- `packs/github/test/provider-stdio.test.ts` in the shape of `packs/plan/test/provider-stdio.test.ts`: the pack over
  stdio through `initialize`, no repos, origin only, a scope pass and each scope failure.
- `host/tests/builtin_packs.rs` extended for the third built-in, and the other tests that count built-ins; a
  `host/tests/` case that opens a temp board with no github block and runs `collide tasks`, with the fake `gh` first on
  the `PATH` through the `clean_shell` variant, and its log asserted empty.
- The schema and settings checks of `pack.yaml`.

## Notes

- Area: `packs/github/`, `host/src/builtin_packs.rs`, `pnpm-workspace.yaml` (`packs/*` already covers it),
  `host/tests/` (including `common/mod.rs`).
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test that
  runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp
  root, as `host/tests/common/mod.rs` `TempRoot` does. A temp repository sets `GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` to empty files. No test, build or builder runs the real `gh`, reads a real token or reaches
  GitHub: `gh` is a script in the test's own temp folder, first on the `PATH` the test builds, and the API is the fake
  server of `packs/github/test/support/` on a loopback port. There is no environment variable that points the pack at
  a fake; the seams are `apiUrl` and `PATH`.
- Dependencies: none. Node's `fetch`, `node:child_process` and `node:http`, and the `vitest` and `typescript` the repo
  has. The alternative, `@octokit/rest` (the builder checks the version), would bring a retry and paging layer that
  the pack must still wrap and test; it is an Owner's choice only if the owner wants it. Test mock libraries (`nock`,
  `msw`) are not used.
- The pack name is `collide/github`, as `collide/plan` is; the plan's 0.10 table says `github`. The source and key
  prefix are `github`. A text change for 0.10 is in the proposal of the split.
- The fixtures are hand-written from the documented shapes, because no builder may reach GitHub. `ts-0177-hd` compares
  them with real responses and each difference becomes a fix item.
- Stage 5 items run one at a time, in link order. Nothing here runs a real `claude`.
- Owner decisions (2026-12-07): the hint for an origin-only board with `gh` signed out is quiet (above). The
  first-run `gh` check was split out of this item into `ts-0289-fe` when the items were checked against the code.

### Built

- `packs/github/`: the pack `collide/github` (`pack.yaml`, `package.json` as `@collide/pack-github`, tsconfigs,
  `vitest.config.ts`, `src/main.ts`, `provider.ts`, `gh.ts`, `api.ts`), with a fake `gh` and a fake GitHub API on a
  loopback `node:http` server under `test/support/`, and fixtures for `octocat` and `acme/edge` (each names its REST
  page in its first key).
- `initialize` answers the contract of the item: scope `global`, the `<owner>/<repo>#<number>` id pattern, kinds
  `issue` and `pull-request`, statuses `open`, `closed`, `not_planned`, the six fields, the ops `setStatus` and
  `comment` (declared only), `capabilities.watch`. `list` answers empty and `get` answers `{}` until `ts-0173-ku`.
- The effective repo set is `board.repos`, else `[board.origin]`, else empty. An empty set runs no `gh` and no request
  and is never stale. A failed check is `source.stale` with cause `auth` (`missing` for a repository that is gone,
  `network`, `rate_limit`); an origin-only set sends it with `quiet: true`.
- `gh.ts` runs `gh auth token [--user <account>]` with `execFile` and no shell; the token stays in memory. `api.ts` is
  the thin fetch wrapper (headers, timeout, Link paging, ETag and `If-None-Match`, rate-limit headers, failure classes,
  token scrubbed from every error text). `apiUrl` may only be `https://api.github.com` or a loopback address with a
  port; anything else makes `initialize` fail.
- The scope check at `initialize`, once per repo, as in the item (classic `X-OAuth-Scopes`, fine-grained by the issues
  list), naming `gh auth refresh -s repo` or "the token needs Issues: read and write on <repo>".
- Host: the third entry of `BUILTIN` and `names()` in `host/src/builtin_packs.rs`; `host/tests/builtin_packs.rs`
  extended; `clean_shell_with_path` and `clean_shell_printing` in `host/tests/common/mod.rs`; `common/fake_gh.rs`;
  `host/tests/daemon_github.rs` (a subscribed window sees no `queue.changed` of an origin-only board's source and a
  repos board's first Queue item has its cause title; no block and no origin and a
  non-GitHub origin run no `gh`; a GitHub origin with
  `gh` signed out is stale, cause `auth`, quiet, no Queue item; `repos` named is not quiet and has a Queue item; no
  `node` leaves the board open and the source not started with a `source_check` item; the token is in no output; a
  bad `apiUrl` stops the source; `collide config get collide/github.account`).
- Tests that count or list the built-in packs, sources, kinds, settings keys or pack folders were fixed in their
  setup or expectation (`board_load`, `config_command`, `config_get`, `daemon_corpus`, `daemon_plan_write`, `layout`,
  `scratch_tasks`, `task_cli`, `task_daemon_cli`). In `task_daemon_cli` the "no source started" test now gives the
  built-in `github` source an `apiUrl` that is not allowed, since that source starts on its own otherwise. No product
  rule was changed to make a test pass.
- Red at runtime, by mutation: `list` sending its notice after its answer (three pack tests); the host not applying
  the waiting notices (both new host tests, the origin-only one on a `queue.changed` added then removed);
  origin-only not quiet (host quiet test and two pack tests fail); an empty set still
  checked (two host tests and three pack tests); `--user` dropped (the host token test and four pack tests); no token
  scrub (one pack test only: no host path puts the token in an error text); `apiUrl` unchecked (the host test and two
  pack tests); no `If-None-Match` (one pack test).

### Decisions for the owner

- Plan text: in 0.10 the pack name in the GitHub table is `github`; it is `collide/github` (source and key prefix stay
  `github`). Add: "The pack is `collide/github`, the third built-in."
- The first mark of a failing source carries its cause and quiet flag (no transient blip). Done here, three parts:
  the SDK gives `notify` to every handler (`initialize`, `list`, `get`, `apply`, `preview`, `watch`) as a last
  parameter, not only to `watch`, and its comment says so; the pack's `list` sends `source.stale {reason, cause, quiet}`
  and then answers with the error (`watch` still sends it once, after its answer, and a repeat of the same failure is
  not sent twice); the host, when a first look or a relisting fails, first applies the `source.stale` notices already
  waiting in that source's notification channel (`SupervisedProvider::take_stale_notices`: the reader thread queues a
  notice before it passes on the next reply; the other notifications of that source go back in the same order, and no
  other source's channel is touched), then makes its own failed-call mark, which `mark_stale` skips when a mark
  exists. Result: an origin-only board with `gh` signed out never has a `source_check` item and never sends a
  `queue.changed` for it; a `repos`-named board's first item already has "Sign in again to check github". Chosen over
  error `data` carrying cause and quiet because that changes the protocol shape and the notice already exists in it.
  Limits: `get` sends no notice (it answers `{}` and fails nothing); and once a source's pump has the channel, a
  notice sent with a failing relisting is applied by the pump, which can run just after the failed-call mark of that
  relisting, but that source already has a mark from the pump's earlier notice then (a failure's first notice is
  always in the first look), so there is no blip. A signed-out check is repeated at each relisting, as before.
- `package.json` has no `yaml` dependency (the plan pack has one); this pack reads no YAML.
- Origin-only failures are quiet at every step (token, scope check, request), not only a signed-out `gh`.
- `apply` throws a plain Error naming `ts-0175-gz`; there is no protocol tag for "not implemented yet".
- HTTP 429 counts as `rate_limit`, as 403 with `X-RateLimit-Remaining: 0` does.
- `shortIdPattern` equals `idPattern`: the short id is the whole `owner/repo#number`.
- An account that `gh` does not know gets its own sign-in words ("run `gh auth login` as <account>").
- Redirects are followed by hand, at most three, and only to the same origin, so the token never leaves the host the
  `apiUrl` names. A Link `rel=next` URL must be the same origin too.
- A 404 on `GET /repos/<repo>` is cause `missing` and names the repository and "the token needs Issues: read and write
  on <repo>", as a private repository and a fine-grained token without access look the same from GitHub.

- Reviewer (2026-12-07): `take_stale_notices` sends the other events back into the channel after it drains it, so
  an event the reader thread queues in that moment comes before them. It runs only on a failed call before the
  channel is taken (before `watch`), when a provider has sent nothing but these notices, so it is accepted; a
  provider that sends task events before `watch` would need a held queue instead.
- The fixture repository of the private-repo cases is `acme/hidden` (reviewer's rename).

### Not done, by design

- `list` and `get` stay empty (`ts-0173-ku`); `setStatus` and `comment` are declared and not implemented
  (`ts-0175-gz`); no polling, ETag use in `watch`, reconcile or `closedDays` yet (`ts-0174-wf`).
- The first-run `gh` check and its Queue card (`ts-0289-fe`).
- No real `gh`, token, keychain or GitHub request ran. The fixtures are hand-written (`ts-0177-hd` compares them).
