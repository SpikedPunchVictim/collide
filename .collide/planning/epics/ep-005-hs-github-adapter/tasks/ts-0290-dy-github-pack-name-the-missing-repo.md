---
id: ts-0290-dy
kind: task
status: ready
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
