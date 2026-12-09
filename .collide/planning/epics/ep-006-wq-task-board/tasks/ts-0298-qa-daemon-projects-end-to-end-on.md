---
id: ts-0298-qa
kind: task
status: done
title: "Daemon: Projects end to end on a GraphQL fake"
owners: []
links:
  - { type: blocked-by, to: ts-0313-vw }
---

## Goal

The whole path is tested through the daemon on a Rust fake of the GraphQL API: Collide's real daemon, CLI and
built-in pack over a fake Projects. This is where a Projects Status change is proved end to end without GitHub.

What exists. `host/tests/common/fake_github.rs` is a `TcpListener` fake of the REST API (`FakeApi`, `State`,
`issue(...)`, `serve`, `write`, `answer`, `scope_missing`). `host/tests/daemon_github_stage5.rs` (13 scenarios),
`daemon_github_issues.rs`, `daemon_github_write.rs`, `daemon_github_watch.rs` and `daemon_github_run_agent.rs` use it
with a fake `gh` script; `host/tests/gh_guard.rs` scans test sources so that none can start the real `gh`. The test
rule: `env_clear()`, a temp `HOME` and `COLLIDE_DAEMON_ROOT` (`TempRoot` in `host/tests/common/mod.rs`),
`GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` set to empty files, and `apiUrl` of every board set to the fake.
`ts-0291-ej` to `ts-0297-jv` are built.

What this adds (plan: Stage 6c Tests line, and 0.10).
- The Rust fake answers `POST /graphql` for the same operations as the TypeScript fake of `ts-0292-qb`, from the
  same hand-written fixture shapes (copy the fixture, do not share files across languages). It keeps items and a
  Status field, takes a mutation, and can change an item behind the daemon's back.
- A new `host/tests/daemon_github_projects.rs`, one scenario each:
  1. a board with a project and a mapping lists a draft, an issue in a project and an issue outside it, with the
     right statuses and categories (`collide task list`-level checks through the daemon's own calls);
  2. `setStatus` category `done` through the daemon changes the fake's item and the corpus shows the mapped status;
  3. a stale write returns `conflict` and the fake saw no write;
  4. an unmapped option is listed in `backlog` under its own name, and a category op never writes it;
  5. a classic token without `project`: the source is stale, cause `auth`, the reason holds the command;
  6. a draft is untrusted in a view (`trust`), an issue by a collaborator is trusted;
  7. a run's agent is refused a Projects write before the pack is asked (the fake saw no request);
  8. a change on the fake shows in the corpus within a poll, and an item removed from the fake leaves it;
  9. a Projects-only board (no `repos`, an origin on GitHub) reads the project and not the origin's issues
     (Decision 5, as built).
- `host/tests/gh_guard.rs` is checked to see that its scans cover the new test file; extend them only if they do
  not.
- Red check: take the behaviour out of the pack (or the fake's answer) in a scratch copy and see the scenario fail,
  as `ts-0176-ds` did; say which in the Built section.

## Success criteria

- The nine scenarios pass under `cargo nextest` with no network and no real `gh`; each is red when its behaviour is
  taken out.
- `gh_guard.rs` passes with the new file in the tree.
- Nothing outside `host/tests/` changes, unless a scenario shows a real defect: then it is written into the item,
  fixed in the smallest way, and told to the reviewer.

## Tests

The item is tests. Write each scenario, see it fail for the right reason, then pass.

## Notes

- Area: `host/tests/common/fake_github.rs`, `host/tests/daemon_github_projects.rs`, `host/tests/gh_guard.rs`.
- Fakes, not recordings (the split's Decision 1).
- The test rule of Stage 5 applies, and the fake token is never a real one.
- Owner decisions: none needed.

### Built

- `host/tests/common/fake_github.rs`: the fake answers GraphQL. It serves `ProjectLookup`, `ProjectItems`,
  `ProjectItem`, `IssueItems` and the `SetStatus` mutation, and any other operation is a 500. New on `State`:
  `token_scopes` (None means "repo, project"), `project_writes`, `mutations_asked()`, `change_item`, `remove_item`
  and `item_status`. New: `draft_item` and the `ProjectWrite` record. `project_issue_item` is unchanged.
- `host/tests/daemon_github_projects.rs`: the nine scenarios, each through the real daemon and the built-in
  `collide/github` pack, with `env_clear()`, a temp HOME and daemon root, and every board's `apiUrl` on the fake.
- `host/tests/gh_guard.rs`: no change. The file holds `FakeApi::start` and `fake_gh::install(`, so the existing
  scans already cover the new test file.
- Red check, in place: each scenario was seen red at runtime by breaking the behaviour it tests, then
  restoring the file byte for byte (each restore was asserted equal to the original). The breaks were:
  - R1, `statuses.ts`: a mapped status declared as `backlog`. Reddened 1, 2 and 8.
  - R2, `project-write.ts`: the "already at that status" test inverted. Reddened 2.
  - R3, `project-write.ts`: the item half of the version never compared. Reddened 3.
  - R4a, `statuses.ts`: an unmapped option declared as `ready`. Reddened 4.
  - R4b, `project-write.ts`: a status not among the options no longer refused. Reddened 4.
  - R5, `provider.ts`: the `project` scope check made never fire. Reddened 5.
  - R6, `project-items.ts`: a draft given a `MEMBER` association. Reddened 6.
  - R7, `host/src/daemon.rs`: the run's-agent refusal made to return early. Reddened 7.
  - R8, `watch.ts`: the Projects poll interval made huge. Reddened 8.
  - R9, `provider.ts`: `effectiveRepos` no longer empty for a Projects-only board. Reddened 9.
  The method was in place in the working tree; `git status` after the run showed only my two test files.
  There was no runtime-red run before the fake was extended; before that the file did not compile.

Stage 6c criteria:

| # | Criterion | Shown by |
|---|-----------|----------|
| 1 | A Status change in Collide shows on github.com | Test 2 (mutation reaches the fake); live view: `ts-0302-kg` |
| 2 | `setStatus` category `done` sets the mapped status | Test 2, `set_status_done_changes_the_item_on_the_fake...` |
| 3 | A stale version is a `conflict` before any write | Test 3, `a_write_on_a_stale_version_is_a_conflict...` |
| 4 | A token without `project` fails, naming the command | Test 5 (cause `auth`, `gh auth refresh -s project`) |
| 5 | A draft shows as untrusted | Test 6; poll cost and interval: left to `ts-0302-kg` |
| 6 | An unmapped option shows by name, is `backlog`, unwritten | Test 4; board check `ts-0299-uk`; UI `ts-0300-rw` |

### Decisions for the owner

1. The fake's GraphQL shapes are copied by hand from the pack's TypeScript fixtures. They agree with the pack
   but not with GitHub. Recommendation: say so in Stage 6c ("the fake proves Collide's side; the live check in
   `ts-0302-kg` proves GitHub's shapes"), and keep the live check.
2. Scenario 7 asserts no mutation, no recorded project write and an unchanged item. It does not assert "the fake
   saw no request at all", because the CLI's own task read reaches the fake once. Recommendation: accept this. The
   guard is the write, and a raw request count is banned by the test rule.
3. Category ops write the first status listed for the category in `board.yaml`, taken from the declared
   statuses, not from the task's own category. Recommendation: keep it, and put it into the Stage 6c text.
4. The red check was done in place with a checked restore, not in a copy of the repo. Recommendation: accept; a
   copy would build the pack bundle again for each mutation.

- Reviewer (2026-12-08): took the Decisions as recommended; Decision 3 goes into the Stage 6c plan text. Re-ran
  the GitHub daemon test files, the new one with them, and `gh_guard` (42 pass). With the run's-agent refusal in
  `daemon.rs` switched off, scenario 7 was red; restored. No product source changed in this item.

### Not done, by design

- The live check on github.com (a real token, a real board): `ts-0302-kg`.
- The board's check naming an unmapped option, and the Projects UI: `ts-0299-uk`, `ts-0300-rw`, `ts-0301-qy`.
- "No request at all" in scenario 7 (see Decision 2).
- No change to `IMPLEMENTATION_PLAN.md`; the text proposed above is for the owner.
