---
id: ts-0291-ej
kind: task
status: done
title: "Contract: Projects and mapping reach the GitHub pack"
owners: []
links:
  - { type: blocked-by, to: ts-0290-dy }
---

## Goal

The board's Projects settings reach the GitHub pack, and a declared status can say it was not mapped. This is the one
contract change Stage 6c needs; every later item uses it. It carries no behaviour of its own.

What exists. `core/src/board.rs` freezes the keys: `sources.github.projects[]` (`GithubProject { owner, number }`,
number 1 or more) and `status_mapping.github` (`GithubStatusMapping { status_field, categories }`), with
`check_board` errors `BadProject`, `EmptyStatusField`, `EmptyStatus` and `StatusInTwoCategories`. Nothing delivers
them to a provider: `BoardInfo` in `core/src/provider.rs` holds only `repos` and `origin`, and `board_info` in
`host/src/github_origin.rs` fills only those. `StatusDecl` in `core/src/item.rs` is `{ name, category }`.

What this adds (plan: Stage 6c last bullet, "Any protocol change this forces goes back into 0.10"; 0.10, Provider
contract; "A status no one mapped").
- `BoardInfo` gets `projects: Vec<GithubProject>` (default empty) and `status_mapping: Option<GithubStatusMapping>`
  (default none), both read from the board's `sources.github.projects` and `status_mapping.github`. The JSON keys
  follow the existing ones (`repos`, `origin`): `projects`, `status_mapping`. `deny_unknown_fields` stays.
- `board_info` fills them. `digested` in `host/src/sources.rs` already hashes `(settings without secrets, info)`, so a
  changed project list or mapping restarts the provider; add a test that says so.
- `StatusDecl` gets an optional `unmapped: bool` (default false, left out of the JSON when false). A provider sets it
  on a status that exists in its source but that the board's mapping does not list. Core does not act on it here:
  `ts-0299-uk` reads it. Its category is `backlog` (0.10, "A status no one mapped").
- The SDK types are regenerated (`packages/pack-sdk`, `pnpm gen`; the generated `BoardInfo` and `StatusDecl` files).
- 0.10 text: the provider's `initialize` params carry `projects` and `status_mapping`; a declared status may be marked
  unmapped. Write the sentences in the plan, in the place the contract is described; do not edit anything else.

## Success criteria

- A board whose `board.yaml` names two projects and a mapping gives a provider an `initialize` whose `board` holds
  both, with `status_field` and the categories as written. A board with neither gives `projects: []` and no mapping,
  and the provider's reading of it is unchanged (the Stage 5 tests stay green).
- Changing a project number or one status in the mapping changes the slot digest, and the pack restarts once.
- A `StatusDecl` with `unmapped: true` round-trips through core's `InitializeResult`; one without it serialises as
  today; an unknown key is still refused.
- The generated SDK types hold the new fields and `pnpm gen` leaves no diff after the change.
- The `check_board` errors are unchanged: a bad project number or an empty status is still refused at load.

## Tests

Write these first and see each fail.
- Rust, core: `BoardInfo` and `StatusDecl` serde and schema tests (new fields, defaults, `deny_unknown_fields`).
- Rust, host: `board_info` over a board with projects and a mapping, with only repos, and with a `github` source that
  has projects but no repos; the digest test in `host/src/sources.rs`'s tests (or its test folder).
- Pack SDK: the generated-types check the repo already runs after `pnpm gen`.

## Notes

- Area: `core/src/provider.rs`, `core/src/item.rs`, `host/src/github_origin.rs`, `host/src/sources.rs`,
  `packages/pack-sdk/` (generated; do not edit by hand), `IMPLEMENTATION_PLAN.md` (0.10 only).
- `status_field` and `categories` are board-wide, not per project (as `GithubStatusMapping` is). Projects with
  different Status options share one mapping; an option one project lacks is simply not used there. See the split's
  Decisions.
- A Projects-only board (`projects` set, `repos` empty) is read by `ts-0293-cb`; the first-run check
  `github_to_read` reads `repos` only, and is left as it is here (see the split's gaps).
- The test rule of Stage 5 applies: no test touches the real home, a real daemon, the keychain or the network, runs the
  real `gh`, or reads a real token.
- Owner decisions: the `unmapped` flag and the two `BoardInfo` keys are the split's Decision 3; build as written
  unless the owner chose otherwise.

### Built

- `core/src/provider.rs`, `BoardInfo`: `projects: Vec<GithubProject>` and `status_mapping: Option<GithubStatusMapping>`,
  both `#[serde(default)]`, with `deny_unknown_fields` kept. The wire keys are `projects` and `status_mapping`. Both
  are left out of the JSON when empty or none (see Decisions). The doc comment says the mapping is board-wide.
- `core/src/item.rs`, `StatusDecl`: `unmapped: bool`, `#[serde(default)]`, left out when false. Core only carries it:
  nothing reads it here (`ts-0299-uk` does).
- `host/src/github_origin.rs`, `board_info`: fills `projects` from `sources.github.projects` and `status_mapping`
  from `status_mapping.github`. A board with no `github` source gives no projects.
- `host/src/sources.rs` is unchanged: `digested` already hashes `(settings, info)`, so the two new fields are in the
  digest by being in `BoardInfo`.
- Struct literals of `StatusDecl` in core, host and their tests gained `unmapped: false`.
- `pnpm gen` was run: `schemas/*.json` and `packages/pack-sdk/src/generated/*.ts` (`BoardInfo`, `InitializeParams`,
  `InitializeResult`, `KindDecl`, `TaskListResult`; the first two now carry `GithubProject` and
  `GithubStatusMapping`). A second `pnpm gen` leaves no further diff.
- `check_board` and its errors are untouched.

Tests, new:
- `core/tests/provider_protocol.rs`: `the_board_carries_the_projects_and_the_status_mapping_as_written`,
  `a_board_with_neither_reads_no_projects_and_no_mapping_and_writes_neither_key`,
  `the_board_refuses_an_unknown_key_in_a_project_and_in_the_mapping`,
  `the_board_schema_names_the_projects_and_the_mapping_and_requires_neither`,
  `a_status_marked_unmapped_round_trips_and_one_that_is_not_writes_no_key`,
  `a_status_declared_with_unmapped_false_is_read_and_written_without_the_key`,
  `a_status_declaration_still_refuses_an_unknown_key`, `the_status_schema_names_unmapped_and_does_not_require_it`.
- `host/tests/github_origin.rs`: `a_board_with_projects_and_a_mapping_gives_both_as_written`,
  `a_board_with_only_repos_gives_no_projects_and_no_mapping`,
  `a_github_source_with_projects_and_no_repos_gives_the_projects_and_no_repos`,
  `a_mapping_with_no_project_is_still_given`.
- `host/tests/daemon_sources.rs` (the slot digest, with the fake global provider):
  `initialize_carries_the_boards_projects_and_status_mapping`,
  `a_board_with_no_projects_and_no_mapping_sends_neither_key`, `changing_a_project_number_restarts_the_provider_once`,
  `changing_one_status_of_the_mapping_restarts_the_provider_once`,
  `changing_the_status_field_of_the_mapping_restarts_the_provider_once`.

Red at runtime: with `board_info` stubbed to give no projects and no mapping, 7 of the 9 host tests above that name
projects or a mapping failed (the 3 `github_origin` ones that expect values, and 4 `daemon_sources` ones); the
only-repos and neither-key ones pass by design. With `unmapped` added but still written when false, 6 existing
`provider_protocol` tests failed, and so did the two new `unmapped` round-trip tests. The `BoardInfo` serde and the
schema tests in core passed as soon as the fields existed: before that they did not compile, so I saw them red as
compile errors only.

Gates: `cargo nextest run --workspace` 6479 passed, 1 skipped; clippy, fmt, build, `pnpm build:packs`,
`pnpm typecheck`, `pnpm check` clean.

### Decisions for the owner

- **`projects` is left out of the JSON when empty**, where `repos` and `origin` are always written. The item says "a
  board with neither gives `projects: []`"; read in Rust and in the SDK default that holds, but the wire has no key.
  Reason: two Stage 5 tests compare the board block exactly (`daemon_sources.rs`
  `initialize_gives_no_repos_and_no_origin_for_a_board_with_neither`, and the `provider_protocol.rs` round trip) and
  the item says they stay green unchanged. The alternative is to always write `projects: []` and edit those two
  expected values. I recommend leaving it as built: a provider written before this change sees the same block it saw.
  The SDK type is `projects?: GithubProject[]`, so a pack reads `board.projects ?? []`.
- **`status_mapping` is left out when none**, not `null`, for the same reason. The SDK type is
  `status_mapping?: GithubStatusMapping | null`.
- **0.10 text to write at the stage's end** (not edited here, as the brief said): in the Provider contract, where
  `initialize` params are described: `board` also carries `projects` (`sources.github.projects`, left out when the
  board has none) and `status_mapping` (`status_mapping.github`, left out when none); both are board-wide. Where
  `StatusDecl` is described: a provider may set `unmapped: true` on a status its source has and the mapping does not
  list; the status's category is `backlog`; the key is left out when false.

- Reviewer (2026-12-08): kept Decision 1 (no key on the wire when empty). Re-ran provider_protocol, github_origin and
  daemon_sources (148 pass). With `board_info` sending no projects, four of the new host tests were red; restored.

### Not done, by design

- Nothing reads `unmapped` in core: `ts-0299-uk`.
- Nothing in `packs/github` reads `projects` or `status_mapping` yet: `ts-0292-qb` onward (a Projects-only board is
  `ts-0293-cb`).
- `github_to_read` still reads `repos` only (the split's gaps).
- 0.10 text in `IMPLEMENTATION_PLAN.md`: the coordinator, at the stage's end.
