---
id: ts-0298-qa
kind: task
status: ready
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
