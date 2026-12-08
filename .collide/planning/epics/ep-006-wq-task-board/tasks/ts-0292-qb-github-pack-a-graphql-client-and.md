---
id: ts-0292-qb
kind: task
status: done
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

### Built

`packs/github/src/api.ts`
- `ApiClient.graphql(query, variables = {})`: one POST of `{ query, variables }` to `<apiUrl>/graphql` through the
  same `request` path as `post` (redirect refused, token only to the `apiUrl` origin, rate-limit guard, the 401, 403,
  429, 404, 5xx and network cases of `answerOf`). It returns `GraphqlAnswer`: `data` (an object), `errors` (empty for
  a clean answer) and `scopes` (`X-OAuth-Scopes`, null when absent).
- A body whose `data` is not an object throws: with `errors`, an `ApiError` of the class `classOfErrors` picks
  (`rate_limit` for type `RATE_LIMITED`, `auth` for `INSUFFICIENT_SCOPES` or words with "scope", `missing` for
  `NOT_FOUND` or "could not resolve", else `other`; in that order). `status` is 200, `said` is every message joined
  with `; ` and cut to 300 characters, `scopes` is the answer's, and a `rate_limit` carries the reset time of the
  headers. Without `errors` it is `other`. Every text is scrubbed.
- A body with `data` and `errors` is returned whole, errors included (each `{ type, message, path }`), so a caller can
  read a partial answer (`ts-0293-cb`: an owner that is not an organisation).
- `data.rateLimit` (`cost limit remaining resetAt`), when the query asked for it, is merged into `rateLimit()`; the new
  optional `RateLimit.cost` is set only then. The ISO `resetAt` becomes epoch seconds, as the headers' is. The guard
  that refuses a call after zero remaining reads the merged value.
- Inferred, to check in the owner's live run (`ts-0302-kg`, `ts-0301-qy`): errors in a 200 body, the error `type`
  names and words, `X-OAuth-Scopes` and the rate-limit headers on GraphQL answers, `rateLimit` field names, whether
  GraphQL counts in points. Each is marked in a comment.

`packs/github/test/support/fake-github.ts`
- `POST /graphql` is answered from `fake.operations` (name -> `(variables) => { data?, errors? }`). The name is the
  first `query <Name>` or `mutation <Name>` in the text with comment lines removed; GraphQL is not parsed.
- A request for a name with no entry (or no name) is answered 500 and `close()` throws "no table for the GraphQL
  operation", so the test fails in its `afterEach`. A 401 for another token and `failWith` still come first, as for
  REST. A non-POST or a body without a `query` string is a 400.
- `RequestLog.operation` and `RequestLog.variables` for GraphQL requests; `fake.graphqlCalls(operation?)`;
  `fake.holdGraphql` (a held answer, apart from `hold`); `redirectTo` also makes `POST /graphql` answer 307; the
  `scopes` header and the rate-limit headers go on GraphQL answers as on REST ones (resource `graphql`).
- The project table of `ts-0293-cb` is not here: this is the generic table, and that item adds the operations.

`packs/github/test/fixtures/project-small.json`: a small ProjectV2 (a Title field, a Status single-select with three
options, one issue item and one draft item), written by hand.

Tests, all new, none changing an existing test.
- `test/api.test.ts` (graphql): posts the query and variables and returns data and scopes; reads the scopes (3 headers);
  refuses a redirect and the token goes only to the `apiUrl` origin; keeps the token out of an error, an echoed text
  and the request it sent; `errors` with no data gives the class for each of 6 shapes; a rate-limited body carries the
  reset time; GitHub's words are cut short; null data with several errors; data with errors is returned whole; neither
  data nor errors is `other`; 401 is `auth`; 429 and 403 with nothing left are `rate_limit`; 403 and 500 are `other`;
  refused connection and a timeout are `network`; cost and points are kept with the rate limit; no `rateLimit` leaves
  the headers and no cost; after a body of zero remaining no request is sent until the reset.
- `test/fake-github-graphql.test.ts` (the fake): answers a named operation with its variables; picks the name from
  the text, not a comment; logs operation and variables; answers an error body in a 200; an operation with no table
  is a 500 and `close()` throws; no operation name is the same; scopes header, none when null; 401; `failWith`;
  `holdGraphql` holds GraphQL and not REST; the fixture is served and `_follows` does not leak.
- Red at runtime: I ran both files with a client whose `graphql` was a bare POST that returned the raw answer and a
  fake that had the new fields but no `/graphql` route (it answered 404). 28 of 55 tests failed on that (404 where 200
  or 500 was expected, a raw answer where `data` was expected, no class from an `errors` body, no cost). The 27 that
  passed were the ones about existing paths on the new URL (401, `failWith`, network, timeout, the scopes header of a
  404) and the existing REST tests. All 205 pass with the code.

### Decisions for the owner

1. `graphql` returns `errors` beside `data` for a partial answer, and throws only when `data` is not an object. The
   item says "errors and no data"; returning partial answers is what `ts-0293-cb` needs to tell a user from an
   organisation. Alternative: throw on any `errors`. Recommend: as built.
2. `RATE_LIMITED` in an `errors` body is class `rate_limit`. The item names `other`, `auth` and `missing` only; a rate
   limit that arrives in a 200 would otherwise look like `other`. Inferred, to check live. Recommend: keep.
3. Any message with the word "scope" is `auth`, as the item allows ("or words"). It may catch an unrelated message;
   the type `INSUFFICIENT_SCOPES` is the sure case. Alternative: type only. Recommend: keep, and narrow after the
   live run shows the real words.
4. A fine-grained token's refusal (`FORBIDDEN`, "Resource not accessible by personal access token") is `other`: the
   item gives no class for it and `ts-0293-cb` words it from `said`. Alternative: `auth`. Recommend: decide in
   `ts-0293-cb` with the live shape.
5. The fake fails an unknown operation by throwing from `close()` (the `afterEach` of a test) as well as answering 500.
   A throw inside the server cannot reach the test. A test that never closes the fake would not see it. Recommend:
   keep; every suite already closes in `afterEach`.

Plan text proposed (0.10, GitHub adapter row): "`graphql(query, variables)` returns `data` and the token's scopes; a
GraphQL body with `errors` and no `data` is an error of class `auth`, `missing`, `rate_limit` or `other`; `data` with
`errors` is returned for the caller to judge." Mark the 200-body shape inferred until the owner's live run.

- Reviewer (2026-12-08): took Decisions 1 to 5 as recommended; Decision 3's "scope" match is narrowed after
  `ts-0302-kg` shows GitHub's real words. Re-ran the github pack's tests (205 pass). With every errors-only answer
  classed `other`, seven were red; restored.

### Not done, by design

- No Projects behaviour: the project lookup, the `project` scope check and the REST `GET /user` fallback for scopes
  are `ts-0293-cb`; the declared statuses `ts-0294-uv`; reading items `ts-0295-yc`; the poll `ts-0296-av`;
  `setStatus` `ts-0297-jv`.
- The fake's project table and its operations (`ts-0293-cb` to `ts-0297-jv` add them to `fake.operations`).
- The Rust fake is `ts-0298-qa`.
- A 200 whose body is not JSON still throws the parse error `answerOf` throws for REST; unchanged here.
