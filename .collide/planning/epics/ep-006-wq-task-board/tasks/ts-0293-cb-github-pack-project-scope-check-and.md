---
id: ts-0293-cb
kind: task
status: ready
title: "GitHub pack: project scope check and project lookup"
owners: []
links:
  - { type: blocked-by, to: ts-0292-qb }
---

## Goal

`initialize` checks that the token can read Projects, finds each named project and its Status field, and marks the
source stale with the fix when it cannot. A board that names only projects works at all.

What exists. `packs/github/src/provider.ts`: `scopeCheck(api, repo)` checks the `repo` scope for one repository
(`SCOPE_FIX` is "run `gh auth refresh -s repo`", `hiddenOrMissing` is the 404 words of `ts-0290-dy`); `check` reads
the token (`gh.ts` `readToken`), builds the client and checks each effective repo, and returns the first failure as a
`Stale { cause, reason }`; `recheck` returns at once when there are no repos; `staleOf` and `failureOf` word the
other failures; `effectiveRepos` falls back to `[board.origin]` when `board.repos` is empty. `initialize` reads only
`params.board.repos`, `params.board.origin` and `params.config`. `ts-0291-ej` now gives it `projects` and
`status_mapping`; `ts-0292-qb` gives it a GraphQL call and a fake.

What this adds (plan: Stage 6c, third bullet and the "A token without the `project` scope" criterion; 0.10).
- With `board.projects` not empty, `check` also checks the token for Projects, after the repos:
  - A classic token (it has a scopes list) without `project` in it: stale, cause `auth`, a reason that names the
    scope and carries `run \`gh auth refresh -s project\`` verbatim (a new `PROJECT_FIX` beside `SCOPE_FIX`).
    The plan names only this scope. Whether `read:project` is enough to read and `project` is needed to write is
    inferred, to check in the owner's live run: until then the check demands `project` for a board that names a
    project, as the plan says.
  - A fine-grained token (no scopes list): the plan says nothing. The lookup below decides: if GitHub refuses the
    project, the reason says the token needs access to the project, without naming a classic scope (inferred, to check
    in the owner's live run).
- The scopes are read from the header of the first GraphQL answer. If it has none, one REST `GET /user` supplies them
  (that this call carries `X-OAuth-Scopes` for a classic token is inferred, to check in the owner's live run); a token
  with still no header is treated as fine-grained.
- For each project `{ owner, number }`, one GraphQL lookup of the project (its id and title) and of the field named by
  `status_mapping.status_field` (default `Status`): that field's id and its options (id and name). The owner may be a
  user or an organisation; how GraphQL tells them apart is inferred, to check in the owner's live run. A project that
  is not found, or the token cannot see, is stale with cause `missing` and words that say both. A project with no
  field of that name, or one that is not a single-select, is stale with cause `other` and words that name the field.
- What it found is kept in the source (project id, field id, option ids and names, by project) for the later items,
  and is read again when `initialize` or a recheck runs.
- The effective repos: when `board.projects` is not empty and `board.repos` is empty, the origin is not added (the
  split's Decision 5). A board with neither still falls back to the origin, as today. `recheck` runs when there are
  repos or projects.
- A failure of any project marks the whole source stale, as a failure of one repo does (Stage 5: the list is
  all-or-nothing). The split's Decision 6.
- Words: short, plain, with the project written `<owner>/projects/<n>` (the same form as a draft's key).

## Success criteria

- Fake API, classic token with `repo` but no `project`, board with one project: the source is stale, cause `auth`, the
  reason names `project` and holds `gh auth refresh -s project`. With `project` it passes.
- A project the fake does not know: stale `missing`. A project with no Status field, or a text field of that name:
  stale `other`, naming the field. A custom `status_field` is found by its name.
- A user's project and an organisation's project both resolve on the fake (the fake has both).
- A board with projects only reads no repository and does not add the origin; a board with repos and projects checks
  both; a board with neither is unchanged.
- No token in any reason or log. A stale source's cause is one of the five `StaleCause` values.

## Tests

Write these first.
- `packs/github/test/provider-stdio.test.ts` (and `provider.test.ts` for words): the criteria above, through the
  stdio provider, against the fake. Add the project table and a lookup route to `fake-github.ts`, and a fixture.
- Red on today's code: a board with projects initializes as if it had none.

## Notes

- Area: `packs/github/src/provider.ts` (`check`, `recheck`, `effectiveRepos`, a new `projects.ts` for the lookup),
  `packs/github/test/support/fake-github.ts`, `packs/github/test/fixtures/`.
- The owner's classic-token facts that `ts-0177-hd` records (404 for a hidden private repository, the scopes header)
  are reused as they are written in `ts-0290-dy`; nothing here waits for that run.
- Open choices (split Decisions 5 and 6): the origin fallback for a Projects-only board; one project failing marks the
  whole source stale.
- The test rule of Stage 5 applies: no test touches the real home, a real daemon, the keychain or the network; none
  runs the real `gh` or reads a real token. Every board in a test sets `apiUrl` to the fake on loopback.
- Owner decisions: see the split's Decisions 5 and 6; build as recommended unless told otherwise.
