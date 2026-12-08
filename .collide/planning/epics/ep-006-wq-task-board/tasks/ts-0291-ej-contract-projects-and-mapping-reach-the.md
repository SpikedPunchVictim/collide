---
id: ts-0291-ej
kind: task
status: ready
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
