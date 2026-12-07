---
id: ts-0168-tq
kind: task
status: done
title: "Provider contract: the board's source block, provenance and a stale cause"
owners: []
links:
  - { type: blocked-by, to: ts-0287-xf }
---

## Goal

A provider is told which GitHub repositories its board names and which repository its checkout came from. It can say who
wrote a task and how far that author is trusted. It can say why it is stale. The daemon and the corpus carry all three.
No GitHub code yet: the later items of Stage 5 build on this.

What exists. `core/src/provider.rs` has `InitializeParams { config, root }`, `SourceStale { reason, checkout }`,
`TaskChanged.actor` and `automated`, `ChangeCause::Remote` and `RemovedCause::Deleted` and `Transferred`. `Task` has
`fields`, `labels`, `kind` and no author, and it denies unknown fields. `core/src/board.rs` has `GithubSource`
(`repos`), `BoardSources` and `check_board`, which validate `sources.github.repos`, and nothing reads them for a
provider.
`host/src/sources.rs` `plan` and `Source::start` give a provider only the pack's settings as `config`.
`core/src/domain.rs` has `Provenance { author, trust }` and `TrustLevel` (`Trusted`, `Untrusted`), and `CachedTask`
holds a provenance. `core/src/view_expr.rs` has `TaskVars` with the variables `key`, `source`, `title`, `status`,
`category`, `kind`, `labels`, `collections`, `deps`, `link_types`, `unblocks`, `author` and `fields`; `bind(task, kind,
provenance)` binds the author, and `core/src/view_eval.rs` passes `None`, so a view never sees an author from a source.
There is no trust variable. `core/src/corpus.rs` `mark_stale(source, reason)` keeps a source's last tasks and
`reconcile_by_source` skips a stale source, so nothing is removed on its account. `task.list` (`core/src/owner/task.rs`
`StaleSource`) lists stale sources with the reason. `task.list` returns the provider's `Task`, so a new field on `Task`
reaches the wire.

What this adds.
- `InitializeParams.board` (additive, optional): `{ repos: [<owner>/<repo>], origin: <owner>/<repo> | null }`. `repos`
  is `sources.github.repos` of the line's `board.yaml`, empty when there is none. `origin` is the GitHub repository
  that the checkout's `origin` remote names, read with git through `DaemonOptions::git_env` and parsed from https,
  `ssh://` and `git@host:` forms; `null` for no remote or a host that is not github.com. The parse is a plain function
  in `host/src/` that `ts-0172-xc` reuses for the first-run `gh` check. Every provider receives `board` and the `plan`
  pack ignores it.
- `Task.provenance` (additive, optional): `{ author?: string, association?: string }`, the source's own words (for
  GitHub, the login and `author_association`). The corpus's ingest caps both lengths. A new `trust_of(association)` in
  `core` gives `Trusted` for `OWNER`, `MEMBER` and `COLLABORATOR`, and `Untrusted` for every other value and for none.
  The cached task keeps the provenance, and `view_eval.rs` binds it instead of `None`.
- A view variable `trust` in `core/src/view_expr.rs`: the string `trusted` or `untrusted`. It needs a field in
  `TaskVars`, a line in `context()` and an entry in the reserved-names list (beside `author`). A task with no
  provenance is `untrusted`. A view expression can read `author` and `trust` (0.9). The UI-tool `query` row of 0.11
  (`rowOf` in `app/src/ui/call.ts`) gets `trusted` (a boolean) from the same value, because 0.11 says it waits for this
  item.
- `SourceStale.quiet` (additive, optional, false when absent): the source is stale and keeps its tasks as any stale
  source does, and `ts-0171-ds` raises no Queue item for it. The GitHub pack sets it only when its repos come from the
  board's `origin` alone and `gh` is signed out (`ts-0172-xc`; owner, 2026-12-07: the hint there is quiet).
  `StaleSource` in `task.list` carries it.
- `SourceStale.cause` (additive, optional): `auth`, `network`, `rate_limit`, `missing` or `other`. `Corpus::mark_stale`
  keeps it, and `StaleSource` in `task.list` carries it. A stale mark that a failed call makes (`failed_to_start`,
  `mark_source_stale` in `host/src/corpus_service.rs`) does not replace the reason and cause of a notification the
  source already gave. The source is fresh again when a read of it succeeds.
- The two `fields` names `launchable` (bool) and `launch_reason` (string) are the way a provider says a task cannot be
  launched. Core reads neither yet (Stage 9a launches). They are named here so that Stage 5 and Stage 9a agree.
- The schemas and the TypeScript types of `@collide/pack-sdk` are regenerated.

## Success criteria

- A provider's `initialize` params carry `board.repos` from the line's `board.yaml` and `board.origin` from the `origin`
  remote. A board with no `sources.github` block gets no repos. A checkout with no remote, or a remote on another host,
  gets a null origin.
- A task with `provenance.association` `OWNER`, `MEMBER` or `COLLABORATOR` has `trust` `trusted` in a view, and one with
  any other value, or with no provenance, has `untrusted`. A view expression can read `author` and `trust`.
- The UI-tool `query` row carries `trusted` for a task with provenance and false for one without.
- A `source.stale` with a cause shows in `task.list` with that cause, and a stale source keeps its tasks and loses none.
- A provider that sends none of the new fields behaves as before: every existing `plan` test passes unchanged.
- The schemas and the TypeScript types match the Rust types.

## Tests

Write these first.

- `core/tests/provider_protocol.rs`: a case for each new field, round-tripped, and an old payload without them (the
  `task.changed with actor` shape).
- A table test of `trust_of` for all eight `author_association` values: `OWNER`, `MEMBER`, `COLLABORATOR`,
  `CONTRIBUTOR`, `FIRST_TIME_CONTRIBUTOR`, `FIRST_TIMER`, `MANNEQUIN`, `NONE`, and a missing one.
- Corpus tests: provenance survives ingest and is capped; a stale cause is kept and cleared when the source is fresh;
  the first stale reason and cause stand over a later failed-call mark.
- A view-evaluation test in `core/tests/` over an expression on the author and on `trust`, and a check that `trust`
  is in the reserved names.
- Host tests with a fake provider (`host/tests/fixtures/`, the shape of `fake_person_only_provider.mjs`) that returns
  its `initialize` params in a task's body: a temp repository with `git remote add origin` (no network) for each URL
  form, and a table of the parse.
- `packages/pack-sdk/test/provider-types.test.ts` extended.
- The `query` row test beside the existing ones for `rowOf` (`app/test/`).

## Notes

- Area: `core/src/provider.rs`, `core/src/domain.rs`, `core/src/corpus.rs`, `core/src/view_expr.rs`,
  `core/src/view_eval.rs`, `core/src/owner/task.rs`, `host/src/sources.rs`, `host/src/corpus_service.rs`,
  `app/src/ui/call.ts`, the generated schemas and TypeScript, `host/tests/`.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test that
  runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp
  root, as `host/tests/common/mod.rs` `TempRoot` does. A temp repository sets `GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` to empty files. No test, build or builder runs the real `gh`, reads a real token or reaches
  GitHub.
- Stage 5 items run one at a time, in link order, because they share `core`, `host`, `packs/` and the generated files.
  Nothing here runs a real `claude`. No dependency is added.
- Decisions with a recommendation, for the builder: the first stale mark stands until the source is fresh (the
  alternative, the last mark wins, hides a typed cause behind a failed call's plain text). The trust list is fixed
  (`OWNER`, `MEMBER`, `COLLABORATOR`), not a setting; it decides who may launch from an issue, so it is an Owner's
  choice in the proposal of the split.
- The board's repo is implied by `origin` only when `board.yaml` names no repos (Stage 5, revision 25: no-setup open).
  Core does not decide that: it sends `board.repos` and `board.origin` as they are, and the GitHub pack picks the
  effective set (`ts-0172-xc`). A board with a GitHub origin and no repos therefore starts reading its origin's issues
  when `gh` is logged in. Opening a board with neither repos nor a GitHub origin makes no network call.
- Owner decisions: none recorded yet. The recommendations stand until the owner answers at the split.

### Built

Wire types (`core/src/provider.rs`, registered in `core/src/schema.rs`):
- `InitializeParams.board: Option<BoardInfo>`; `BoardInfo { repos, origin }` (both default; `origin` null when none).
- `Task.provenance: Option<TaskProvenance { author, association }>`.
- `SourceStale.cause: Option<StaleCause>` (`auth`, `network`, `rate_limit`, `missing`, `other`) and `SourceStale.quiet`
  (false when absent, not written when false).
- `launchable` and `launch_reason` are named in the `fields` doc comment only; core reads neither.

Core:
- `core/src/domain.rs`: `trust_of(association)` (OWNER, MEMBER, COLLABORATOR trusted; anything else or none untrusted),
  `TrustLevel::as_str`, `From<&TaskProvenance> for Provenance`.
- `core/src/view_expr.rs`: `trust` in `TASK_NAMES`, `TaskVars.trust`, the binding in `context()`, and the length caps
  on both provenance strings in `check_task_caps` (ingest). `core/src/view_eval.rs` `matching` binds the task's
  provenance instead of `None`.
- `core/src/corpus.rs`: `StaleMark`; `Corpus::mark_stale` (a failed call) keeps a mark the source already has;
  `Corpus::mark_stale_notified` (a provider's `source.stale`) replaces it; `Corpus::list` carries cause and `quiet`
  into `StaleSource` (`core/src/owner/task.rs`). A successful read still clears the mark (`mark_fresh`, unchanged); the
  source keeps its tasks.
- The cached task keeps its provenance with the rest of the wire `Task`.

Host:
- `host/src/github_origin.rs`: `github_repo_of(url)` (plain function, for ts-0172-xc and ts-0289-fe) and
  `board_info(board, root, git_env)`. `host/src/boards.rs` `remote_origin_url` reads `remote.origin.url` with the
  daemon's `git_env`.
- `host/src/sources.rs`: `SourcesConfig.git_env`; `Sources::start` sends `board_info(...)` to every pack provider.
  `Source::declared` keeps `board: None` (only the scratch source reaches it). `host/src/daemon.rs` passes `git_env`.
- `host/src/corpus_service.rs`: a `source.stale` notification goes through `mark_stale_notified`; the failed-call paths
  (`failed_to_start`, the list and read failures) still use `mark_stale`.

App:
- `app/src/ui/validate.ts` `QUERY_FIELDS` gains `trusted` (before `body`); `app/src/ui/call.ts` `rowOf` fills it with
  `trustedOf` (the same three associations as core). `app/src-tauri/ui-tools-manifest.json` regenerated.
- `pnpm gen` regenerated `schemas/` and `packages/pack-sdk/src/generated/`.

Tests (red = seen failing at runtime before the code was there, and what failed):
- Core, all seen red first (the names or fields did not exist, so they failed to compile or read wrong) and green after:
  `core/tests/task_trust.rs` (`only_owner_member_and_collaborator_are_trusted`,
  `an_association_that_is_not_one_of_the_three_in_exactly_that_case_is_untrusted`,
  `a_reported_provenance_becomes_the_authors_name_and_a_level`); `core/tests/view_expr.rs`
  (`trust_is_a_reserved_name_beside_author`,
  `trust_is_trusted_for_a_trusted_provenance_and_untrusted_for_any_other_or_none`);
  `core/tests/view_eval.rs` (`a_view_filters_on_the_authors_trust_from_the_association_the_source_reported`);
  `core/tests/corpus.rs` (`a_stale_cause_shows_in_the_list_and_the_source_keeps_its_tasks`,
  `a_stale_notice_with_no_cause_lists_none_and_not_quiet`,
  `the_reason_and_cause_a_source_gave_stand_over_a_later_failed_call`,
  `the_first_failed_call_stands_over_the_next_and_a_notice_replaces_either`, the provenance cap test);
  `core/tests/provider_protocol.rs` (the `board`, `provenance` and schema tests, including that a provider that sends
  none of the fields parses as before). `committed_schemas_match_the_registry` was red until `pnpm gen`.
- `host/tests/github_origin.rs`: `the_three_url_forms_name_their_repo`, `another_host_names_no_repo`,
  `a_path_that_is_not_owner_and_repo_names_no_repo`, and the five `board_info` tests over a temp repo with the clean
  git environment. Red (against a stub that returned `None` and no repos): the url-forms test and the two tests
  that expect a repo or origin. The negative tests pass on a stub by nature.
- `host/tests/daemon_sources.rs`: `initialize_carries_the_boards_github_repos_and_the_github_repo_of_its_origin`,
  `initialize_gives_no_repos_and_no_origin_for_a_board_with_neither` (both red: `init.board` was null),
  `initialize_gives_no_origin_for_a_remote_on_another_host` (passes on null by nature). They run a real fixture
  provider that echoes its `initialize` params.
- `host/tests/daemon_corpus.rs` `a_stale_notice_keeps_its_reason_and_cause_over_the_failed_listing_that_follows_it`;
  red when the notification path dropped the cause (`left: None, right: Some(RateLimit)`).
- `app/test/ui-tools-agent.test.ts` (`trusted` in rows, per association) and `ui-tools-query-scale.test.ts`; red:
  `trusted` absent and the field list unchanged.
- `packages/pack-sdk/test/provider-types.test.ts`: `board`, `provenance`, `cause`, `quiet`. Type-level, run in
  `pnpm typecheck`; not seen red, since `pnpm gen` ran before they were written.

### Decisions for the owner

1. A `source.stale` notification replaces the mark a source has, and a failed call never replaces one. The item's
   note said the first mark stands; that would keep a failed call's plain text over a later typed cause. Recommend the
   split above. Proposed plan text (0.10, Protocol): "A provider's `source.stale` replaces what the corpus holds of the
   source's staleness; a failed call adds a mark only when there is none. A read that succeeds clears it."
2. `Source::declared` sends no `board` (the scratch source only). Recommend leaving it: scratch reads nothing of it.
3. `origin` reads `remote.origin.url` as written, without `url.insteadOf` rewriting, and counts only github.com
   (https, http, ssh, git schemes and `git@github.com:o/r`). A GitHub Enterprise host gives null. Recommend this for
   Stage 5; an Enterprise host is a later item with its own setting.
4. `trusted` in a `query` row is a boolean from the same three associations as core. The app mirrors the list in
   `app/src/ui/call.ts`; if the list ever becomes a setting, the daemon should send the level on the wire instead.

### Not done, by design

- No GitHub code: the pack that reads `board.repos` and `board.origin`, picks the effective repos and sets
  `provenance`, `launchable` and `launch_reason` is ts-0172-xc.
- Nothing in core reads `launchable` or `launch_reason`; launching is Stage 9a's (ts-0173-ku sets them).
- The app does not show `cause` or `quiet` yet (no banner change); the Stage 5 UI items do.
