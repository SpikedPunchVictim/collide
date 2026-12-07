---
id: ts-0176-ds
kind: task
status: ready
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
- Owner decisions: none recorded yet. The recommendations stand until the owner answers at the split.
