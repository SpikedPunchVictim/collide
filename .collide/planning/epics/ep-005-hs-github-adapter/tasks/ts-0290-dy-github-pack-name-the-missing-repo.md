---
id: ts-0290-dy
kind: task
status: done
title: "GitHub pack: name the missing repo scope when a private repository answers 404"
owners: []
links:
  - { type: blocked-by, to: ts-0176-ds }
---

## Goal

A classic token without the `repo` scope cannot see a private repository, and GitHub answers such a request with 404,
not with the repository (GitHub hides what a token cannot read). `scopeCheck` in `packs/github/src/provider.ts` names
the missing scope only when `GET /repos/{repo}` answers with `private: true`, which GitHub never does for that token.
So the real case falls to `staleOf`'s `missing` branch, whose words fit a fine-grained token ("the token needs Issues:
read and write on <repo>"), and the Stage 5 criterion "a classic token without `repo` on a private repository names
the missing scope and the fix" is not met. Found while writing `ts-0177-hd`'s checklist, from the code; the owner's
run there records GitHub's real answer.

The fakes have the same mistake: `scope_missing` in `host/tests/common/fake_github.rs` and the scopes of
`packs/github/test/support/fake-github.ts` answer a private repository with its body to a token without `repo`. So
`daemon_github_stage5.rs`'s scope test and the pack's own scope tests pass against an answer GitHub does not give.

What changes:
- `ApiError` carries the scopes of the failed answer (`scopes: string[] | null`, read as `Answer.scopes` is: null when
  the answer had no `X-OAuth-Scopes` header).
- `scopeCheck`: when `GET /repos/{repo}` fails with 404 and the error's scopes are not null (a classic token) and do
  not include `repo`, the source is stale with cause `auth`, and the reason says both things it may be: the repository
  is not there, or it is private and the token has no `repo` scope, with `SCOPE_FIX`. The builder picks the words;
  keep them short and keep `SCOPE_FIX` verbatim.
- A 404 with `repo` among the scopes stays `missing` with today's words. A 404 with no scopes header (a fine-grained
  token) is unchanged. The existing branch for a private body without `repo` stays (it costs nothing).
- Both fakes answer as GitHub does: a private repository asked for with a classic token without `repo` is 404 with
  the `X-OAuth-Scopes` header (empty or the token's other scopes), for the repository and for its issues.

## Success criteria

- Fake API, private repository, classic token with scopes `read:org` (and again with no scopes): the source is stale
  with cause `auth`, and the reason names the `repo` scope and `gh auth refresh -s repo`. Through the pack's own tests
  and through the daemon (`daemon_github_stage5.rs`'s scope test, now on the 404 answer).
- Fake API, 404 with scopes `repo`: cause `missing`, today's words. 404 with no scopes header: today's words.
- A write (`packs/github/src/apply.ts`) on a 404 with a classic token without `repo` or `public_repo`: check whether
  its refusal names the scope as the read does; make it do so if it does not, with a test, or say under Decisions why
  the read's stale mark always comes first.
- No token appears in an `ApiError`, a reason or a log (the existing scrub tests still pass).

## Tests

Write these first, and see each fail at runtime on today's code once the fakes answer 404.
- Pack: the cases above in the pack's provider tests (`packs/github/test/`).
- Host: `daemon_github_stage5.rs`'s scope test on the corrected `scope_missing`, and any other host test that used
  the old answer.

## Notes

- Area: `packs/github/src/api.ts`, `provider.ts`, maybe `apply.ts`; `packs/github/test/support/fake-github.ts` and
  its tests; `host/tests/common/fake_github.rs` and the tests that use `scope_missing`.
- The test rule for Stage 5 applies: no test touches the real home, real launchd, a real daemon, the keychain or the
  network. No test, build or builder runs the real `gh`, reads a real token or reaches GitHub. Every board in a test
  sets `apiUrl` to the fake API on loopback; a board without it reaches `api.github.com`.
- `ts-0177-hd` waits on this item, so the owner's live run checks the fixed words.
- Owner decisions: none needed (a wording and a fake corrected to GitHub's documented answer).


### Built

- `packs/github/src/api.ts`: `ApiError` has a sixth constructor argument and a field `scopes: string[] | null`. A new
  helper `scopesOf(response)` reads `X-OAuth-Scopes` (null when the header is missing, `[]` when it is empty), and
  `answerOf` uses it for the good answers and for every failure it throws (401, rate limit, 404, other). The token
  is never in it: it is a list of scope names from a header.
- `packs/github/src/provider.ts`: `scopeCheck` catches the failure of `GET /repos/{repo}`. A 404 whose `scopes` are
  not null and do not include `repo` returns the stale `auth` cause with `hiddenOrMissing(repo)`: "<repo> was not
  found: it is not there, or it is private and the token has no `repo` scope: run `gh auth refresh -s repo`".
  `SCOPE_FIX` is verbatim. Every other failure is rethrown, so a 404 with `repo` among the scopes, or with no scopes
  header, still reaches `staleOf`'s `missing` branch with today's words. The branch for a private body without
  `repo` is unchanged.
- `packs/github/test/support/fake-github.ts`: a private repository (`body.private === true`) asked for with a classic
  token (`fake.scopes` not null) whose scopes lack `repo` is `404 Not Found` with the `X-OAuth-Scopes` header, for
  the repository and for every path under it (issues, one issue, writes). A fine-grained token (`scopes` null) is
  not judged by scopes, as before.
- `host/tests/common/fake_github.rs`: `scope_missing` now answers the repository and its issues with 404 and
  `x-oauth-scopes: read:org`, and no longer with a private body. Without it the repository answers with the `repo`
  scope, as before.
- `host/tests/daemon_github_stage5.rs`: `a_token_without_the_repo_scope_marks_the_source_stale_and_names_the_fix`
  now also asserts the `repo` scope in the words and that no `/issues` request was made. No other host test used
  `scope_missing`.
- Writes (`apply.ts`): no change. `writeRefusal` already names the scope on a 404 or 403 from a classic token
  without `public_repo` or `repo` (`gh auth refresh -s public_repo`: a write needs only that on a public repository).
  The 404 case was untested, so it has a test now. A private repository the token cannot see never reaches a write:
  `initialize` marks the source stale with the scope words first, and `apply` refuses with that reason (test below).

Tests (pack, `packs/github/test/`):
- `api.test.ts`: `a 404 carries the scopes of its answer (header ...)`, four cases (`read:org`, `repo, read:org`, empty,
  none); `a private repository asked for by a classic token without repo is a 404 that carries its scopes`.
- `provider-stdio.test.ts`: `a classic token with read:org on a private repo is stale with cause auth and the fix`, and
  `... with no scopes at all ...` (replaces the old test of the private body); `the fake answers a private repo to a
  classic token without repo as 404 with the scopes header`; `a classic token without repo, on a repo that is not
  there, says it may be missing or private`; `a classic token with the repo scope that gets 404 is stale with cause
  missing, as before`; `a fine-grained token (no scopes header) that gets 404 is stale with cause missing, as
  before`.
- `apply-stdio.test.ts`: `a private repo a classic token without repo cannot see refuses with the scope, writing
  nothing`; `a 404 from a classic token without public_repo or repo names the scope to add`.

Red at runtime (checked against today's code, with the fakes already answering 404; once with the new ApiError field
absent and once with the `scopeCheck` branch switched off by a changed status test, since restored):
- Red: the four `a 404 carries the scopes` cases and `a private repository asked for ... carries its scopes`
  (`error.scopes` was undefined); `a classic token with read:org on a private repo ...` and `... with no scopes at all
  ...` (cause `missing`, words of a fine-grained token); `a classic token without repo, on a repo that is not there
  ...`; `a private repo a classic token without repo cannot see refuses with the scope, writing nothing`; and in the
  daemon `a_token_without_the_repo_scope_marks_the_source_stale_and_names_the_fix` (the reason was the `missing`
  words).
- Green before and after (they fix today's behavior in place): the `repo` scope 404 test, the no-header 404 test, the
  classic write 404 test, and `the fake answers a private repo ... as 404` (it tests the fake).

### Decisions for the owner

- **The words.** "<repo> was not found: it is not there, or it is private and the token has no `repo` scope: run `gh
  auth refresh -s repo`". It says both things the 404 can mean, as the item asked. Alternative: name only the scope.
  Recommend the words as built: with no scopes on a classic token the repository may really be missing.
- **Any 404 on the repository from a classic token without `repo` is `auth`, not `missing`.** A repository that was
  renamed or deleted, read with such a token, is also told as `auth` (with the "not there" half in the words). GitHub
  gives no way to tell them apart. The cost: the Queue item says to refresh the token when the repository is gone. The
  alternative (`missing` with both halves) hides the fix from the Stage 5 criterion. Recommend as built.
- **A scope lost after the check is not caught.** `scopeCheck` runs at `initialize` and when the source is already
  stale. If a token loses `repo` while the source is running, `get` and `apply` read a 404 as "no such issue" (the
  existing rule for 404, 410 and 301), not as the scope. Fixing it would need the repository's own 404, and a 404 on
  one issue is normal. The next `initialize` (a restart or a settings change) finds it. Left as is.
- **Plan text (Stage 5, at stage end).** In the GitHub text of 0.10 and the Stage 5 criterion, say that a classic token
  without `repo` meets a private repository as 404 with `X-OAuth-Scopes`, and the pack names the scope for that
  answer: "a classic token without `repo` on a private repository names the missing scope and the fix" then reads
  true against GitHub's own answer, and the fakes answer as GitHub does.

- Reviewer (2026-12-08): the builder stopped before its last gates; I ran them on the final tree: nextest 6462 pass,
  app 2366, Playwright 381, github pack 169. With the new 404 branch taken out, three provider tests and the daemon's
  scope test were red; restored.

### Not done, by design

- GitHub's real answer is not checked here: `ts-0177-hd`, step 16, records it in the owner's live run. If it differs
  (say, 403 or a body), the fakes and `scopeCheck` change in a follow-up item.
- The 404 of a single issue on a source that has passed its check stays "no such issue" (see Decisions).
