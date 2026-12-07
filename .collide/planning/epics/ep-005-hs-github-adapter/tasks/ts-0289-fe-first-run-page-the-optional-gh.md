---
id: ts-0289-fe
kind: task
status: ready
title: "First-run page: the optional gh check"
owners: []
links:
  - { type: blocked-by, to: ts-0172-xc }
---

## Goal

The first-run page's optional `gh` check (0.11; revision 25), produced by the daemon for a folder that has GitHub to
read and shown by the app, and the empty board's line for a board that reads its `origin`. It is the quiet hint of
`ts-0172-xc`: with `gh` signed out on a board whose repos come from its `origin` alone, this check and that line are
all the person sees (owner, 2026-12-07); no Queue item is raised. It also draws the Queue card of `ts-0171-ds`'s
`source_check` kind, which that item left on the generic path. Both are drawn in the mock (`docs/mockups/board.html`,
notes 100 and 101, approved by the owner 2026-12-07): follow the mock, and say under Decisions where the app differs.

What exists. `CheckId::GhLoggedIn` is declared in `core/src/owner/board.rs` and never produced. The first-run checks
are composed in `host/src/daemon.rs` (`board_open`, `board_checks`, `claude_first_run_checks`,
`first_run_checks(git, claude)`), with the `claude` probes in `host/src/first_run.rs` (`claude_checks`,
`ClaudeProbes`, `CHECK_TIMEOUT`) and `git_repo` in `host/src/boards.rs`. The `board.origin` parse is a plain function
in `host/src/` (`ts-0168-tq`). In the app, `app/src/firstrun/FirstRunPage.tsx` has a placeholder `GITHUB` `CheckRow`
("Checked when GitHub sources arrive, in Stage 5."), `app/src/firstrun/model.ts` `TITLES` and `UNKNOWN_TITLES` have
no `gh_logged_in` entry and `checkRows` drops ids it does not know, and `app/src/firstrun/EmptyBoard.tsx` says "GitHub
arrives in Stage 5." The fake `gh` and the `clean_shell` variant that puts it first on the daemon's `PATH` are
`ts-0172-xc`'s.

What this adds.
- Daemon: a check with id `gh_logged_in` (`CheckId::GhLoggedIn`). It is composed where the `claude` checks are: in
  `host/src/daemon.rs` (`board_open`, `board_checks`, `first_run_checks`) beside `claude_first_run_checks`, with its
  probe in `host/src/first_run.rs` (the shape of `claude_checks`, `ClaudeProbes` and `CHECK_TIMEOUT`). It is produced
  only when the folder has a GitHub origin (the parse of `ts-0168-tq`) or its `board.yaml` names repos. For any other
  folder no check is produced and no `gh` runs. It runs `gh auth status` (or `gh auth token`; the builder picks the one
  that prints no token, and a test shows the token is in no output). Like the `claude` checks it runs with the captured
  base environment, not the scrub (the `ts-0247-vb` comment says why). `board.checks` still opens no board and writes
  nothing.
- A failing check carries the fix words "run `gh auth login`" and a copy button for the command, as the `claude` check
  does.
- App: `app/src/firstrun/model.ts` gets `gh_logged_in` in `TITLES` (and `UNKNOWN_TITLES` if that list is per id), so
  `checkRows` stops dropping it. `app/src/firstrun/FirstRunPage.tsx` replaces the placeholder `GITHUB` `CheckRow`
  ("Checked when GitHub sources arrive, in Stage 5.") with the real row, shown only when the check is present.
  `app/src/firstrun/EmptyBoard.tsx` stops saying "GitHub arrives in Stage 5." and says, for a board that has no repos
  and a GitHub origin, that the origin's issues show once `gh` is signed in.
- The row is optional (note 101): signed out, it shows the neutral mark of an optional check, not the red mark of a
  failed required one, with "· optional" after its title. It never blocks Open the board.
- The Queue card (note 100), in `app/src/loop/Queue.tsx` beside the cards it already has: the chip is the kind's
  `QUEUE_KIND_WORDS` entry ("Source unreachable"), then the source's pack and since when, the title by cause
  (`ts-0171-ds` gives it), the reason as plain text, a line "N tasks from it stay on the board as of the last check.
  Nothing is removed." (N counted from the board's tasks of that source), and Retry and Dismiss, each with its
  one-line note as the mock draws them, answering through `queue.answer`. A command the reason quotes in backticks
  shows as code with a Copy button; the app names no command of its own, so the card holds nothing GitHub-only.
- GitHub task cards get no extra chip (note 101): the drawer and the "Comes from" filter name the source.

## Success criteria

- The first-run page's `gh` check passes with the fake `gh` signed in and fails with the fix ("run `gh auth login`",
  with a copy button) when it is not.
- A folder with no GitHub origin and no repos gets no `gh` check and runs no `gh` (the fake `gh`'s log is empty).
- The token the fake `gh` prints appears in no check output, event or log.
- The first-run page shows the GitHub row only when the check is present, and no longer says "in Stage 5".
- An empty board with no repos and a GitHub origin says the origin's issues show once `gh` is signed in; no Queue item
  is listed for its quiet stale source.
- The signed-out `gh` row shows the neutral optional mark, not the failed one.
- A `source_check` Queue item shows the card of note 100: the chip "Source unreachable", the title, the reason, the
  count line, and Retry and Dismiss that answer it (a fake daemon world shows the answer sent and the card gone after a
  good Retry); a reason quoting `gh auth login` in backticks shows it with a Copy button.

## Tests

Write these first.

- `host/tests/` first-run cases for the `gh` check (pass, fail, no check for a folder with neither origin nor repos, no
  token in the output) in the shape of the `claude` check cases, with the fake `gh` through the `clean_shell` variant.
- `app/test/first-run.test.tsx` and `app/test/support/first-run-world.ts` for the row; `app/browser/first-run.spec.ts`
  and `app/browser/fake-first-run.spec.ts` extended for it; a component test for the empty board's line.
- App tests for the Queue card in the shape of the existing Queue card tests (the host card of `ts-0254-dc` is the
  nearest), and a browser spec that answers one with Retry and one with Dismiss through the fake daemon world.

## Notes

- Area: `host/src/daemon.rs`, `host/src/first_run.rs`, `app/src/firstrun/`, `host/tests/`, `app/test/`,
  `app/browser/`.
- Split out of `ts-0172-xc` when the Stage 5 items were checked against the code (2026-12-07), so each fits one
  builder. It needs the pack and the fake `gh` of `ts-0172-xc` and the `origin` parse of `ts-0168-tq`.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test that
  runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp
  root, as `host/tests/common/mod.rs` `TempRoot` does. No test, build or builder runs the real `gh`, reads a real token
  or reaches GitHub.
- Stage 5 items run one at a time, in link order. Nothing here runs a real `claude`.
