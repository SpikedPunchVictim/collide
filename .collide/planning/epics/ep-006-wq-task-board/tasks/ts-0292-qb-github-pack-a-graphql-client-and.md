---
id: ts-0292-qb
kind: task
status: ready
title: "GitHub pack: a GraphQL client and its fake"
owners: []
links:
  - { type: blocked-by, to: ts-0291-ej }
---

## Goal

The GitHub pack can make a GraphQL request, and its fake API can answer one. No Projects behaviour yet: this is the
client and the fake that `ts-0293-cb` to `ts-0297-jv` stand on.

What exists. `packs/github/src/api.ts` is a REST-only client: `get`, `patch`, `post`, `getAll`, `ApiError` (`cls`,
`status`, `resetAt`, `said`, `scopes`), `checkApiUrl` (HTTPS `api.github.com` or loopback with a port), `scrub`, no
redirects on writes, a rate-limit guard that refuses a call when the last answer said zero remaining. The fake is
`packs/github/test/support/fake-github.ts` (REST routes, `scopes`, `pageSize`, `remaining`, `failWith`, `failWrite`,
`hold`, `redirectTo`, a `requests` log) with `fake-gh.ts` for the `gh` script; fixtures are JSON in
`packs/github/test/fixtures/`.

What this adds (plan: Stage 6c, first bullet; 0.10, GitHub adapter row).
- `ApiClient.graphql(query, variables)`: one `POST` of `{ query, variables }` to `<apiUrl>/graphql`, sent as `post`
  is (no redirect followed, the token only to the `apiUrl` origin, every text scrubbed). It returns the parsed `data`
  and the `scopes` of the answer (`X-OAuth-Scopes`, null when absent, as `Answer.scopes`). That GraphQL answers carry
  the header as REST ones do is inferred, to check in the owner's live run; `ts-0293-cb` has a fallback.
- GraphQL reports many failures inside a 200 body (`errors`): inferred from GitHub's documentation, to check in the
  owner's live run. The client turns a body with `errors` and no `data` into an `ApiError` of class `other`, `auth`
  when the error's `type` or words say the token lacks a scope (the exact shape is inferred; keep the test on the
  fake's shape and say so), `missing` for a "could not resolve" answer. Keep `said` scrubbed and short.
- The same rate-limit handling as REST, and the HTTP 401, 403, 429 and network cases as `answerOf` does. A GraphQL
  query's own cost and remaining points (`rateLimit` in the query) are read when present and kept with the client's
  `RateLimit`; whether GitHub counts GraphQL in points is inferred: check it in `ts-0301-qy`.
- The fake API answers `POST /graphql`. A test gives it a table of projects (see `ts-0293-cb`), and it answers by
  matching the operation name in the query text, not by parsing GraphQL. It supports: `errors` in a 200 body, an
  HTTP failure, a held request, a request log with the variables, and the `scopes` of the token as for REST.
- A first fixture file under `packs/github/test/fixtures/` for a small project; the later items add to it.

## Success criteria

- `graphql` returns `data` for a good answer, sends `Authorization` only to the `apiUrl` origin, refuses a redirect,
  and never puts the token in an error, a log or a stored request.
- A 200 body with `errors` throws an `ApiError` of the right class and carries GitHub's words, scrubbed.
- A 401, a 403 with zero remaining, a 429 and a network failure give the same classes as the REST calls.
- The fake logs the operation name and variables of each request, and a test can make it answer an error body.
- No existing REST test changes.

## Tests

Write these first.
- `packs/github/test/api.test.ts`: the cases above, against the fake on loopback (`apiUrl` is always the fake).
- `packs/github/test/` for the fake itself: it answers a named operation from a table, and a request for an
  operation it has no table for fails the test loudly (an unknown query is a bug in the test, not a 404).

## Notes

- Area: `packs/github/src/api.ts`, `packs/github/test/support/fake-github.ts`, `packs/github/test/fixtures/`.
- Fakes, not recordings: the fixtures are written by hand from the plan and from GitHub's documented shapes. The
  split's Decision 1 says why. Every field name that is not in the plan is "inferred, to check in the owner's live
  run" and `ts-0301-qy` compares it with GitHub's real answer; each difference becomes a fix item.
- The Rust fake of `ts-0298-qa` is separate and is built there.
- The test rule of Stage 5 applies: no test touches the real home, real launchd, a real daemon, the keychain or the
  network; none runs the real `gh` or reads a real token. The fake token is `FAKE_TOKEN`.
- Owner decisions: none needed.
