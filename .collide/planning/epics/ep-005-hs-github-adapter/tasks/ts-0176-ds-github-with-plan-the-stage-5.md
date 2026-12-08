---
id: ts-0176-ds
kind: task
status: done
title: "GitHub with plan: the Stage 5 criteria through the daemon on fakes"
owners: []
links:
  - { type: blocked-by, to: ts-0175-gz }
---

## Goal

The Stage 5 success criteria that a fake can show, shown end to end: the real daemon, the real `collide/github` pack and
the `plan` pack on one temp board, with a fake `gh` and a fake API. It also records what the builders learned in the
pack's own Built sections as one honest account of Stage 5.

What exists. Every part: `ts-0168-tq` to `ts-0175-gz` build the contract fields, the per-user setting, the global
write path, the "could not check" Queue item and the whole pack, each with its own tests at the level of its own
code. `host/tests/daemon_corpus.rs`, `daemon_sources.rs` and `daemon_plan_views.rs` run a daemon over a temp board with
fake providers or the `plan` pack. The views and CEL of Stage 4c (`core/src/view_expr.rs`, `view_eval.rs`) list tasks
of any source. No test yet has both packs on one board or the daemon's start with a GitHub cache.

What this adds. Tests only, and fixes for what they find (each fix is small or becomes a follow-up item).
- A temp board whose `board.yaml` names `sources.github.repos`, whose checkout has an `origin` remote (added with
  `git remote add`, never fetched), with plan items in `.collide/planning/`, a view file whose `where:` matches both
  sources (the `source` variable; a built-in view's `over:` names a built-in view, not a source), the fake `gh` first on
  the `PATH` that the `clean_shell` variant of `ts-0172-xc` gives the daemon's base environment, and the fake API on
  loopback with `apiUrl` set in the temp user's settings.
- The scenarios below, run through the daemon's socket and the `collide` binary (`collide tasks`, `collide task <key>`,
  the CLI's op form).

## Success criteria

- A view over plan and GitHub tasks lists both (Stage 5, fifth criterion), with the GitHub rows' trust levels from
  their association.
- An issue edited on the fake API shows in `task.list` within a few seconds at `pollSeconds: 1` (the first criterion's
  mechanism; the 60 s measurement is `ts-0177-hd`'s).
- `setStatus` with category `done` through the CLI closes the fake issue, and the same with an old version is a
  conflict (the third criterion).
- An issue deleted on the fake API leaves the corpus within one `reconcileSeconds` (the fourth criterion), and another
  deleted while the daemon was stopped is gone after the next start (revision 22's start-time reconcile).
- With the fake `gh` failing (an expired token) at start, the cached issues stay, none is removed, `task.list` shows the
  stale source with cause `auth`, and `queue.list` has one item. Fixing the fake and answering `Retry` clears it.
- A pull request is listed and read-only, an issue of a repo that is not the origin is listed and not launchable with
  its reason, and a scope failure names the fix.
- A board with no GitHub block and no GitHub `origin` runs no `gh` and produces no `gh` first-run check. A clone whose
  `origin` is on GitHub, with no `.collide/` and the fake `gh` logged in, opens with its origin's issues; logged out,
  it opens with a quiet hint: the first-run `gh` check fails with its fix, the source is stale with cause `auth` and
  `quiet`, and the Queue lists nothing for it (revision 25; owner, 2026-12-07).
- A fake issue whose body holds raw HTML, a `javascript:` link, a `file:` link and an image that fetches a remote URL
  is shown in the drawer as text: nothing runs, nothing is fetched, and the CSP blocks the image (6a's check, in its
  GitHub form; revision 25). The daemon half is a test here (the body arrives unchanged and is never marked safe). The
  drawer half is an `app/browser/` spec with a fake task of that body, in the shape of 6a's hostile-body spec (plan
  0.9, "Markdown in the webview"); if no spec takes a task from the fake daemon, this item adds one.
- The test of the settings: `collide config set collide/github.account <name>` reaches the fake `gh` as `--user <name>`
  and the provider restarts once (`ts-0170-gh`).
- Containment, at the daemon: with a fake run's environment built the way a run's child is (`for_scrubbed_child` in
  `host/src/base_env.rs`), `GITHUB_TOKEN` and `GH_TOKEN` set in the daemon's own environment appear nowhere in it, and
  the fake token the fake `gh` prints appears in no event, log or `task.list` output.

## Tests

Write these first.

- `host/tests/daemon_github.rs` with the scenarios above, using the support code of `packs/github/test/support/` (the
  fake `gh` and the fake API) and the `TempRoot` and the `clean_shell` variant of `host/tests/common/mod.rs`.
- A view file in the temp board and `collide tasks --view` over both sources, in `--json` and in the text form.
- Seen red: each scenario is run once with its code removed (the poll, the reconcile, the conflict check, the stale
  rule) and shown to fail, then restored.

## Notes

- Area: `host/tests/daemon_github.rs`, `host/tests/common/`, `packs/github/test/support/`, small fixes where a test
  shows a fault.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test that
  runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp
  root, as `host/tests/common/mod.rs` `TempRoot` does. A temp repository sets `GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` to empty files. No test, build or builder runs the real `gh`, reads a real token or reaches
  GitHub: `gh` is a script in the test's own temp folder, first on the `PATH` the test builds, and the API is the fake
  server on a loopback port. A new guard test fails if a test of the pack resolves `gh` outside its temp folder. It
  lives in `host/tests/` (or `checks/tests/`), not in `real_tree.rs`, whose guards are about stubs, names,
  dependencies and dev-drive. The existing token-scrub tests are `host/tests/base_env.rs` and
  `host/tests/adapters/claude/scrub.rs`.
- The `stub-tags.json` list and `FILLED_TAGS` in `checks/tests/real_tree.rs` have no Stage 5 tag today, so no stub lands
  here. If a builder adds one for a deferred piece, it is added to the list in the same commit.
- Stage 5 items run one at a time, in link order. Nothing here runs a real `claude`. No dependency is added.
- Owner decisions (2026-12-07): an origin-only board with `gh` signed out gets a quiet hint: no Queue item, the source
  stale with cause `auth` and `quiet`. A run's agent is refused every write to the `github` source (Stage 9 revisits
  it).

### Built

New and changed files:
- `host/tests/daemon_github_stage5.rs`: 13 scenario tests (below), each on the real daemon, the real `collide/github`
  pack and the `plan` pack, with a fake `gh` first on the login shell's `PATH` and the fake API on loopback. Binary
  tests clear the environment and set `HOME` and `COLLIDE_DAEMON_ROOT` to a temp root.
- `host/tests/gh_guard.rs`: three guard tests (below).
- `host/tests/common/fake_github.rs`: a `scope_missing` switch, so the fake API answers a private repo with a token
  that has only `read:org`.
- `app/test/support/worlds.ts` (a `github-hostile` world with one `github` task whose body is the hostile set) and
  `app/browser/fake-hostile-github.spec.ts` (the drawer half).
- No source file was changed: no test found a fault in the code.

The tests of this item, by name (all in `daemon_github_stage5.rs` unless noted):
1. `a_view_over_plan_and_github_lists_both_with_trust_from_the_association_in_json_and_text`
2. `a_pull_request_is_listed_read_only_and_an_issue_of_another_repo_is_listed_and_not_launchable_with_its_reason`
3. `a_write_on_a_pull_request_through_the_binary_is_refused_and_nothing_is_sent`
4. `set_status_done_through_the_binary_closes_the_issue_and_an_old_version_is_a_conflict`
5. `an_issue_deleted_while_the_daemon_was_stopped_is_gone_after_the_next_start`
6. `gh_failing_at_start_keeps_every_cached_issue_raises_one_item_and_a_retry_after_the_fix_clears_it`
7. `a_token_without_the_repo_scope_marks_the_source_stale_and_names_the_fix`
8. `a_clone_with_a_github_origin_and_no_collide_folder_opens_with_the_origins_issues_when_gh_is_signed_in`
9. `a_clone_with_a_github_origin_and_no_collide_folder_opens_with_a_quiet_hint_when_gh_is_signed_out`
10. `a_hostile_issue_body_reaches_the_cli_and_the_daemon_unchanged_and_is_never_marked_safe`
11. `config_set_account_reaches_gh_as_user_and_the_provider_restarts_once`
12. `a_runs_environment_holds_no_github_token_and_the_gh_token_is_in_no_event_log_or_listing`
13. `the_binary_of_a_runs_agent_is_refused_a_write_to_the_github_source_and_the_fake_api_sees_none`
- Guards in `gh_guard.rs`: `no_test_starts_gh_by_name`,
  `every_host_test_that_serves_a_github_board_installs_its_own_gh`,
  `every_pack_test_gives_the_gh_it_runs_an_environment_of_its_own`.
- Spec: `fake-hostile-github.spec.ts`, "the body of a GitHub issue shows as text in the drawer, and nothing leaves the
  page or runs".

Seen red at runtime (the code under test was changed, the test run and shown to fail, the code restored; each source
file was compared with its copy after, and `git status` shows none of them changed): tests 3, 4, 5, 6, 7, 9, 11, 12
and 13; the three guard tests; the browser spec.
Source files changed for the mutations: `packs/github/src/apply.ts`, `watch.ts`, `provider.ts`, `gh.ts`, `issues.ts`,
`host/src/corpus_service.rs`, `host/src/daemon.rs`, `core/src/env_scrub.rs`, `app/src/markdown/Markdown.tsx`.
- Test 5 was first written so that it passed with the pack's start-time reconcile removed. It was red only after the
  daemon's cache replace was removed (see Decisions); the test was rewritten to show what removes the issue.
- Test 12 was red only when the scrub's suffix and both prefix rules were removed together: the suffix rule alone
  leaves `GH_TOKEN` and `GITHUB_TOKEN` caught by the prefix rule, as designed.
- The browser spec was red with `Markdown.tsx` set to insert the text as HTML: the page broke before the first
  heading, so it failed on the first assertion, not on the one for a running script. The hostile-text spec of 6a
  failed the same way. It shows the spec reads the page, not that each later assertion alone can fail.
- Not seen red: tests 1, 2, 8, and the daemon half of test 10 (the body arrives unchanged: the code that would alter it
  does not exist, so there was nothing to remove). They show the present behaviour only.

Stage 5 success criteria:

- **An issue edit appears within 60 s (measured)** Shown: Fakes only: the mechanism, at `pollSeconds: 1`. By: earlier:
  `daemon_github_watch.rs` `an_edit_on_github_reaches_task_list_within_a_poll`; the 60 s measurement is
  `ts-0177-hd`'s.
- **`setStatus` with category `done` closes an issue** Shown: Here, and earlier. By: here: test 4; earlier:
  `daemon_github_write.rs` `set_status_through_the_cli_closes_the_issue_and_the_event_is_a_remote_change_by_the_cli`;
  a real close is `ts-0177-hd`'s.
- **A stale version is a `conflict`, detected before the write** Shown: Here, and earlier. By: here: test 4 (exit 4,
  nothing written); earlier: `daemon_github_write.rs`
  `a_second_write_on_a_version_github_has_moved_past_is_a_conflict_that_exits_4_and_writes_nothing`.
- **A deleted issue leaves the corpus within one reconcile** Shown: Earlier, and here for a stop. By: earlier:
  `daemon_github_watch.rs` `a_deleted_issue_and_a_transferred_one_leave_the_corpus_within_a_reconcile`; here: test 5
  (deleted while stopped); a real delete or transfer is `ts-0177-hd`'s.
- **A view over plan and GitHub tasks lists both** Shown: Here. By: test 1 (JSON and text, trust from the
  association).
- **A clone with a GitHub `origin`, no `.collide/`, `gh` logged in opens with its origin's issues** Shown: Here (fake
  `gh`). By: test 8.
- **The same, `gh` logged out, opens with a quiet hint: check fails with its fix, source stale `auth` and `quiet`, no
  Queue item** Shown: Here, and earlier. By: here: test 9 (stale cause and `quiet`, no Queue item); earlier:
  `first_run_gh.rs` `signed_out_the_check_fails_with_the_fix_and_a_copy_command`, `daemon_github.rs`
  `a_github_origin_with_gh_signed_out_is_stale_with_cause_auth_quiet_and_has_no_queue_item`. The first-run page's row
  and the empty-board line are `ts-0289-fe`'s, not shown here.
- **A board with no repos and no GitHub `origin` runs no `gh`** Shown: Earlier. By: `daemon_github.rs`
  `a_board_with_no_github_block_and_no_origin_never_runs_gh`; `first_run_gh.rs`
  `a_folder_with_no_origin_and_no_repos_has_no_check_and_runs_no_gh`.
- **A hostile issue body reaches the drawer as text under the same CSP** Shown: Here (text, no run, no fetch); CSP for
  an image from the fake page. By: daemon half: test 10; drawer: the spec; the CSP refusing an image the test adds:
  earlier, `fake-hostile.spec.ts` "an image the test adds is refused by the policy, and so is inline script". The
  renderer never emits the remote image (it shows "[image not loaded: ...]"), so this spec does not itself show the
  CSP blocking it. The bundled app's policy is `ts-0197-uj`'s.

The item's other criteria:

- **A pull request is listed and read-only; an issue of another repo is listed, not launchable, with its reason**
  Shown: Here, and earlier. By: tests 2 and 3; earlier: `daemon_github_issues.rs`
  `the_listing_carries_each_issues_provenance_and_the_launch_fields`.
- **An expired token at start: cached issues stay, source stale with cause `auth`, one Queue item; fix and `Retry`
  clears it** Shown: Here, and earlier. By: test 6; earlier: `daemon_github_watch.rs`
  `a_token_that_expires_marks_the_source_stale_and_removes_nothing_and_a_list_after_it_is_back_resumes`; a real expiry
  is `ts-0177-hd`'s.
- **A scope failure names the fix** Shown: Here (fake API), and in the pack. By: test 7; earlier:
  `packs/github/test/provider-stdio.test.ts` "a classic token without the repo scope on a private repo is stale with
  cause auth and the fix"; a real token is `ts-0177-hd`'s.
- **`collide config set collide/github.account <name>` reaches `gh` as `--user <name>`, the provider restarts once**
  Shown: Here. By: test 11.
- **A run's environment holds no `GITHUB_TOKEN` or `GH_TOKEN`; the fake token is in no event, log or listing** Shown:
  Here. By: test 12.
- **A run's agent is refused a write to the `github` source** Shown: Here, and earlier. By: test 13; earlier:
  `daemon_github_run_agent.rs` `a_run_agents_every_op_on_an_issue_is_refused_and_the_fake_api_sees_no_request`.
- **No test runs the real `gh`** Shown: Here, by scan. By: the three guard tests; they cannot see a `PATH` made at run
  time.

Not shown by any test: that a real `gh` and a real token work (the fake `gh` and fake API follow GitHub's documented
answers, not a recording); the 60 s measurement; a real close, delete, transfer, expiry and scope failure
(`ts-0177-hd`).

### Decisions for the owner

- **A new test file, not `daemon_github.rs`.** The item named `daemon_github.rs`, which already holds the Stage 5
  checks of `ts-0171-ds` to `ts-0172-xc` (about 420 lines). `daemon_github_stage5.rs` keeps each file small and
  keeps the setup these scenarios share (the plan and the GitHub source on one board) in one place. Recommend: as
  built.
- **What the guard checks, and what it cannot.** `gh_guard.rs` reads the test sources: no host or pack test starts
  `gh` by name; each host test file that serves a GitHub board installs its own fake `gh` first on the login shell's
  `PATH`; each pack test that runs the provider, the token reader or the pack's `main` names its own environment. It
  cannot see a `PATH` built at run time, a test that installs a fake and then adds a directory holding the real
  `gh` ahead of it, or a file of another language. A runtime guard (a fake `gh` that records its own path, and a
  check that no test ran another) would need a probe in each rig. Recommend: as built, with review for the rest.
- **Plan 0.10 names the pack `github`; it is `collide/github`** (already proposed in `ts-0172-xc`). The Stage 5 head
  line says "`github` adapter" and the stage's Tests line says "recorded GitHub fixtures"; the tests here and in the
  pack use a fake `gh` and a fake API that answer as GitHub documents, not recordings. Recommend: name the pack
  `collide/github` in both places and say "fakes" for the tests.
- **"Also at start when the last reconcile is older than its period" is not what removes an issue deleted while the
  daemon was stopped.** The pack's `list` reads everything at each start, and the daemon replaces the cached list
  with the fresh one (`reconcile_by_source` in `core/src/corpus.rs`), recording `task.removed`. Test 5 is red only
  when that replace is removed; the pack's own start-time reconcile (`last-reconcile`) is a second path that covers a
  listing that cannot be complete. The plan sentence is right as a rule and says nothing wrong, but a reader would
  look for the removal in the pack. Recommend: add "(the daemon's own start listing does the same)" to the Stage 5
  bullet, or leave it.
- **The browser spec cannot show the CSP stopping the remote image.** The renderer refuses images before the policy
  is reached, so the spec shows "nothing is fetched" (no request leaves the page) and the "[image not loaded]"
  text. The policy itself is shown by the earlier `fake-hostile.spec.ts` and, in the bundled app, by `ts-0197-uj`.
  Recommend: the Stage 5 criterion's "under the same CSP" is met by those two together.

- Reviewer (2026-12-08): re-ran the 13 scenarios and 3 guards (16 pass), `real_tree` (9 pass) and the browser spec
  (pass); test 13 is red with `PERSON_ONLY_SOURCES` emptied, then restored.

### Not done, by design

- The 60 s measurement and every check that needs real GitHub (a real `gh`, a real token, a real close, delete,
  transfer, expiry or scope failure): `ts-0177-hd`.
- The first-run page's `gh` row, the empty-board line and the source-check card: built and tested in `ts-0289-fe`
  (`host/tests/first_run_gh.rs`, `app/browser/fake-source-check.spec.ts`), not again here.
- A runtime guard that the real `gh` is never reached (see Decisions).
- No edit to `IMPLEMENTATION_PLAN.md`: the sentences above are proposals.
