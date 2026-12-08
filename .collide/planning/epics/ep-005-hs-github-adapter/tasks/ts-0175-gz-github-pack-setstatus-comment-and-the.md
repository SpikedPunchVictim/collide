---
id: ts-0175-gz
kind: task
status: done
title: "GitHub pack: setStatus, comment and the conflict before a write"
owners: []
links:
  - { type: blocked-by, to: ts-0174-wf }
---

## Goal

`setStatus` closes or reopens an issue and `comment` adds a comment. A write with a stale version is found before the
write and answered with `conflict`. A pull request is read-only.

What exists. `ts-0172-xc` declares the ops `setStatus` and `comment` and the statuses `open`, `closed` and
`not_planned` with their categories. `ts-0173-ku` gives the task mapping and the client. `ts-0174-wf` keeps the known
version of each issue. `core/src/provider.rs` has `ApplyParams` (`op`, `id`, `args`, `version`, `actor`) and the three
`ApplyResult`s, `ok` (the task, its version, `items`), `conflict` (the current task) and `refused`. `ts-0170-gh` makes a
global source's write skip the checkout wait and record cause `remote`. `host/src/task_args.rs` reads op arguments from
the declared schema (the CLI's `key=value` form), and the daemon's `judged_write` and `apply_and_record` call the
provider and record the event.

What this adds.
- `setStatus`, by category or status name. `done` closes with `state_reason` `completed`; `dropped` closes with
  `not_planned`; `ready` reopens. The status names `closed`, `not_planned` and `open` do the same. `closed` may carry
  a `state_reason` argument (`completed` or `not_planned`). It is not called `reason`: the `plan` pack's `setStatus`
  already has a free-text `reason` (1 to 200 characters), and one name must not mean two things on the CLI. `backlog`,
  `active` and `review` are `refused` with the words
  "GitHub Issues have no <category> status". Setting the status an issue already has writes nothing and answers `ok`.
- The conflict check: before any write, `GET /repos/<repo>/issues/<n>` and compare `updated_at` with `params.version`.
  A difference answers `conflict` with the current task and writes nothing. A 404 or 410 answers `refused` ("the issue
  no longer exists"). The write is `PATCH` with `state` and `state_reason`; the answer is `ok` with the task read from
  the PATCH response, its new `updated_at` as the version, and `items` of that one task. The pack records the new
  version, so the next poll sees no change and sends nothing.
- `comment` (`body`, required): `POST /repos/<repo>/issues/<n>/comments`. It does not compare versions: a comment
  cannot overwrite anything. The answer is `ok` with the issue re-read.
- Pull requests: both ops are `refused` ("A pull request is read-only here"). So is any id whose repo is not in
  the effective repo set of `ts-0172-xc`.
- Write errors: 401 sends `source.stale` cause `auth` and refuses with the sign-in words; 403 or 404 on the write names
  the missing permission (a classic token without `public_repo` or `repo`: `gh auth refresh -s public_repo`; a
  fine-grained token: "Issues: read and write on <repo>"); 422 and other answers are `refused` with GitHub's message,
  truncated and as plain text. The token is in no message.

## Success criteria

- `setStatus` with category `done` sends a PATCH with `state: closed` and `state_reason: completed`, and the result's
  version is the response's `updated_at`. `dropped` gives `not_planned`. `ready` reopens.
- `backlog`, `active` and `review` are refused with the reason, and the fake saw no PATCH.
- A write with a stale version answers `conflict` with the current task, and the fake saw no PATCH or POST. A write
  with the current version is applied.
- A pull request and an id of an unlisted repo are refused, and the fake saw no write.
- `comment` posts the body and answers `ok`. A deleted issue is refused.
- The poll after a write emits nothing for that issue.
- A 403 and a 401 on a write give the messages above with no token in them.

## Tests

Write these first.

- `packs/github/test/` write tests over stdio against the fake API, which counts every request by method: the category
  table, a stale and a current version, closed with each reason, an unchanged status, pull request and unlisted repo,
  comment, a deleted issue, 401, 403, 422, and the poll after a write.
- A daemon test in `host/tests/`: the real pack, `collide task <key> setStatus` over the CLI's op form
  (`host/src/task_args.rs`) closes the fake issue, and a second write with the old version prints the conflict and
  exits 4, the conflict code of `host/src/task_cli.rs` (refused is 5; 3 is an id not found or ambiguous); the event's
  cause is `remote` and its actor is the CLI's.

## Notes

- Area: `packs/github/src/` (an apply module), `packs/github/test/`, `host/tests/`.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test that
  runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp
  root, as `host/tests/common/mod.rs` `TempRoot` does. A temp repository sets `GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` to empty files. No test, build or builder runs the real `gh`, reads a real token or reaches
  GitHub: `gh` is a script in the test's own temp folder, first on the `PATH` the test builds, and the API is the fake
  server of `packs/github/test/support/` on a loopback port.
- The key of a GitHub task has a `#` (`github:acme/edge#7`), so a shell needs it quoted. A short form such as `7` may
  match more than one source and then exits 3 (ambiguous); the test uses the full key.
- `--commit` and `--checkout` mean nothing for a global source, which has no checkout. The CLI refuses them for a
  global source with a plain message and exit 2, rather than ignore them.
- A run's agent that reopens an issue needs no reason: the rule that a run's agent must give a reason to move out of
  done is a convention of the `plan` pack (`move-fields.ts`), not of core. Carried to Stage 9.
- GitHub has no conditional write. The check is a read before the write, so a change between the read and the PATCH is
  not seen, and two edits in one second share a version. Plan section 0.10 states it. A test must not claim to catch it.
- Plan wording to settle (the proposal of the split): Stage 5 says categories map "through `board.yaml`'s status
  mapping". In the code, `GithubStatusMapping` in `core/src/board.rs` is for Projects, which is Stage 6c. Issues have
  three states, so this item maps them in the pack. Recommend that; the alternative is a `board.yaml` mapping for
  Issues, which has nothing to map but names.
- `comment` skips the version check (recommend); the alternative checks it and makes every comment a conflict when
  anyone else has commented since.
- Stage 5 items run one at a time, in link order. Nothing here runs a real `claude`. No dependency is added.
- Decisions (owner; both were the recommendations above):
  - Issue statuses are mapped in the pack (`open`, `closed`, `not_planned`), not in `board.yaml`. Proposed replacement
    for the Stage 5 words "through `board.yaml`'s status mapping": "The pack maps an issue's three states to categories
    itself (open is ready, closed is done, closed as not planned is dropped); `board.yaml`'s status mapping is for
    Projects (Stage 6c)."
  - `comment` skips the version check.
  - A run's agent may not write an issue, by any op: the daemon refuses it with `NOT_PERMITTED` before the pack is
    asked, and the app and the CLI write directly. The proposed sentence for the plan: "A run's agent may not write a
    task of the `github` source, by any op (`NOT_PERMITTED`); an issue belongs to the owner and to other people, and
    it lives outside any checkout the run could be held to. The app and the CLI write it directly." The rule is
    `run_agent_on_issue` over `PERSON_ONLY_SOURCES` in `host/src/daemon.rs`. The owner chose this (2026-12-07) over
    a Queue approval for an agent's write and over letting agents write; Stage 9 revisits it when issues feed runs.

### Built

Pack (`packs/github/`):
- `src/apply.ts` (new), `applyOp`: `setStatus` and `comment`. It reads the issue first (a 301, 404 or 410 is
  "the issue no longer exists"; a pull request is "A pull request is read-only here"; a repo outside the effective set
  and a bad id are refused), compares `updated_at` with `params.version` (a difference is `conflict` with the current
  task; a missing version skips the check), answers `ok` with no write for the status the issue has, then PATCHes
  (`state`, `state_reason`; a reopen sends `reopened`) or POSTs the comment. `ok` carries the task from the PATCH
  answer, its `updated_at` as the version, and one item. The status table (`BY_NAME`, `NO_STATUS`) maps `done` and
  `closed` to completed, `dropped` and `not_planned` to not planned, `ready` and `open` to open.
- `src/api.ts`: `ApiClient.patch` and `post` (JSON body, no redirect followed); `ApiError.said` holds GitHub's
  message, scrubbed of the token.
- `src/watch.ts`, `Watcher.note`: records the task a write made and bumps the generation, so the next poll tells
  nothing for it and an in-flight pass is dropped.
- `src/provider.ts`: `apply` and `writing()` (as `reading()` does for reads): a 401, a rate limit or a network
  failure sets the stale cause, `tell`s `source.stale` and only then answers `refused` with those words; the
  `setStatus` schema has `state_reason` (`completed` or `not_planned`).

Daemon, CLI and wire:
- `host/src/daemon.rs`, `run_agent_on_issue` and `PERSON_ONLY_SOURCES`, called first in `judge_write`: one function for
  the run-agent rule. `is_global_task` sets the new `global` flag of `task.get`.
- `core/src/owner/task.rs`, `TaskGetResult.global` (left out of the JSON when false; `pnpm gen` was run:
  `schemas/TaskGetResult.*.json` and `packages/pack-sdk/src/generated/TaskGetResult.*.ts`); `core/src/corpus.rs` and
  `host/src/task_daemon.rs` set it to false in their empty results.
- `host/src/task_daemon.rs`, `write_op` (now takes the whole `TaskGetResult`): `--checkout` or `--commit` on a global
  source is a usage error (exit 2) with a plain message, before anything is asked of the daemon.

Fakes, counting every request by method:
- `packs/github/test/support/fake-github.ts`: `count(method)`, request bodies, PATCH and POST `/comments`, `comments`,
  `failWrite`, strictly increasing `updated_at` per write.
- `host/tests/common/fake_github.rs`: `State::count(method)`, `State::writes()`, `requests` as method, path and body,
  `comments`, `fail_write`, PATCH and POST, and `edit_after_next_read` (the issue is edited on GitHub just after the
  next single-issue GET, as someone does between the CLI's read and its write; it is how a CLI write gets a conflict,
  since `task.get` reads the source and so the CLI never holds an old version on purpose).
- `host/tests/common/fake_gh.rs` needed no change: it serves `gh auth token` only and sees no API request.

Tests (each seen red at runtime; the cause is what failed):
- `packs/github/test/apply-stdio.test.ts` (31): category and status table, reopen, closed with each reason,
  backlog/active/review refused with no request, `state_reason` rules, stale and current version, unchanged status,
  closed to dropped is a change, pull request, unlisted repo, unknown op and bad id, comment (no version check, one
  POST), empty body, gone issue (404, 410), 401 (notice before the refusal), 403 classic, 403 and 404 fine-grained,
  422 truncated plain text, the token never leaked, no `task.changed` after a failure. Red against the stub: all 31
  failed with "cannot write yet". Each of these mutations of `apply.ts` failed its named tests and was restored: no
  version compare (stale test), no pull-request check (2), no same-status shortcut (1), no 401 rethrow (1), no repo-set
  check (2).
- `packs/github/test/watch.test.ts`, "the poll after a write of this source tells nothing for it, and still tells a
  later outside edit": red with `note` as a no-op, `task.changed` for `github:acme/edge#1` was told.
- `host/tests/daemon_github_write.rs`:
  - `set_status_through_the_cli_closes_the_issue_and_the_event_is_a_remote_change_by_the_cli`: red with the closed
    status mapped to `not_planned`, the fake issue had `state_reason` not_planned.
  - `a_second_write_on_a_version_github_has_moved_past_is_a_conflict_that_exits_4_and_writes_nothing`: red with the
    version compare removed, the CLI exited 0 and wrote.
  - `checkout_and_commit_are_refused_for_an_issue_with_exit_2_and_nothing_is_written`: red with the refusal disabled,
    `--commit` exited 0 and wrote.
- `host/tests/daemon_github_run_agent.rs`:
  `a_run_agents_every_op_on_an_issue_is_refused_and_the_fake_api_sees_no_request` (red with the rule off: all three
  calls answered `ok`) and `the_same_request_from_the_cli_is_applied`. It uses the `person_only.rs` seam: a child of
  the test binary, `env_clear`, a temp `HOME` and `COLLIDE_DAEMON_ROOT`, the run marker, and a `Reaped` guard.

### Decisions for the owner

- The read before a write is not a race guard (GitHub has no conditional write): an edit between the read and the
  PATCH is not seen, and two edits in one second share a version. No test claims otherwise.
- A `setStatus` or `comment` call with no `version` skips the check, so only a caller that has a version is guarded.
  The app and the CLI always send one.
- Reopening sends `state_reason: reopened`, as GitHub's web page does; the alternative is to send `state` only.
- A comment's `ok` item has the same state before and after: the daemon still records an event and the corpus version
  moves, which is right (the issue's `updated_at` moved), but the event shows no status change.
- A 403 and a 404 on a write are both read as a missing permission, since GitHub answers 404 for an issue a token may
  not write. A genuinely deleted issue is found by the read before it, and answered as gone.
- A 401, a rate limit or a network failure on a write becomes the source's stale cause, then a refusal; the rest are
  refusals only. The source then shows the sign-in notice like a failed read does.
- `global` is a new field of `task.get` (additive, a wire change) so that the CLI can refuse `--checkout` and
  `--commit` before it asks for the write. The alternative was to match the key's source name in the CLI.
- The run-agent rule is a list of source names (`PERSON_ONLY_SOURCES`), and it refuses every op, including a read-only
  looking `comment`: a run's agent may not comment on an issue either.

- Reviewer (2026-12-08): the rule now runs before the check for a write that names no task, so an op that names none
  (a create, if the pack ever declares one) is refused to a run's agent too; a test covers it. The run-agent tests no
  longer count every request the fake API saw, which raced the watch's start-time reconcile under load (one failure in
  a parallel run); they check that nothing asked about issue #1 and that nothing was written.

### Not done, by design

- The conflict check is not atomic with the write (see above); no retry or re-read after a PATCH is made.
- No `board.yaml` status mapping for Issues; that is Projects, Stage 6c.
- No change to `IMPLEMENTATION_PLAN.md`: the two sentences above are proposals for the owner.
- No app change: the app shows an issue's write result as it does any provider's, and nothing in it needed changing.
- No test of a run's agent through a real `claude`, a real `gh` or GitHub.
