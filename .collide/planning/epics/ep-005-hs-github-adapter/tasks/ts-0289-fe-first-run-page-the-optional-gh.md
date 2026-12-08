---
id: ts-0289-fe
kind: task
status: done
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

### Built

- Daemon: the `gh_logged_in` check (`host/src/first_run.rs` `GhProbe`, `GhAuthStatus`, `GhNotChecked`, `gh_check`;
  `host/src/daemon.rs` `first_run_checks`; `host/src/github_origin.rs` `github_to_read`). It is answered by `board.open`
  and `board.checks` only for a folder with an `origin` on github.com or repos in `board.yaml`, runs `gh auth status`
  and nothing else in the captured environment, is never required, and names `gh auth login` with a Copy command. A
  daemon under an overridden root runs no `gh` (`gh_probe_from_env`).
- First-run page: `firstrun/model.ts` (mark `optional`), `FirstRunPage.tsx` (neutral dash and "· optional"; the old
  GitHub stand-in row is gone). The row exists only when the daemon sent the check.
- Empty board: `EmptyBoard.tsx` `githubSignedOut` line, set from the quiet github source with cause `auth`
  (`field/model.ts` `githubSignedOutQuietly`, `FieldData.staleSources`). "GitHub arrives in Stage 5." is gone. The line
  names the repository as mock note 101 draws it ("The issues of acme/shop show here once gh is signed in."), from
  the new `BoardSummary.github_origin`; with none (an older daemon) it says "this folder's GitHub origin".
- Wire: `BoardSummary.github_origin` (optional, `owner/name` of the `origin` when on github.com; `pnpm gen` run).
- Queue: `loop/SourceCheckCard.tsx` (chip, pack and since, bold title, reason with `<code>`, Copy for a quoted command,
  kept-tasks line, Retry and Dismiss with their notes), `loop/source-facts.ts` (pack and count from a board `task.list`
  read, only when a card exists), `Loop.retry`, the notices for each answer (`loop/words.ts`). A quiet source gets no
  Queue item and no extra chip.
- Tests for `github_origin`, red seen at runtime: in `host/tests/first_run_gh.rs`,
  `board_open_names_the_github_repository_of_the_origin` (red with the field not set), its non-GitHub and no-origin
  siblings, and `board_list_reads_no_origin_of_a_board_no_source_has_asked_for`; in `host/tests/daemon_github.rs`,
  `board_list_names_the_repository_of_the_origin_once_the_github_source_has_been_asked_for` (red with the note
  removed) and `board_list_names_no_repository_when_the_origin_is_not_on_github`; `app/test/first-run.test.tsx` (named
  line, fallback); `app/browser/fake-first-run.spec.ts` (named line through `App.tsx`, red with the prop removed; the
  fallback in the world `quiet-github-unnamed`).
- Tests, with red seen at runtime: `host/tests/first_run_gh.rs` (13; 8 red before the composition, the 5 negative ones
  pass vacuously by design); `app/test/first-run.test.tsx` (gh rows, empty-board line, no Stage 5; red as failing
  assertions before the code); `app/test/loop-page.test.ts` (6 source-card controller tests; red: `loop.retry is not a
  function`); `app/test/loop-view.test.tsx` (10 card tests; red: module not found before the component);
  `app/browser/fake-source-check.spec.ts` (4) and `fake-first-run.spec.ts` (3 new, 2 changed), seen red by
  switching the card off and the optional mark off for one run (6 of 8 failed), then restored; `first-run.spec.ts` (1
  new, against the real daemon, written after the code: no red run).

### Decisions for the owner

- Which calls fill `BoardSummary.github_origin` (the follow-up of the review): `board.open` reads the checkout's
  `origin` once (`github_origin::origin_of`, the same read `board_info` makes) and uses it for both the summary and
  the `gh` check, so the open adds no `git` call. `board.list` runs no `git` per board: it gives the repository the
  board's sources last read for the providers (`Sources::github_origin`, noted where `board_info` is made for a
  source), so it is absent until a source of the board has been asked for, and the app's line then falls back to
  "this folder's GitHub origin". The line only shows once the github source has said it is stale, which is after that.
  The app reads the open board from the `board.list` result it keeps, so `board.list` must fill it. `board.locate`'s
  result and the other summaries are unchanged (absent). Alternative: one `git` read per board in `board.list`;
  not taken.
- The card's pack and task count come from a board `task.list` read when a source-check item is in the Queue. If the
  read fails the card drops the pack and the count and still says "Nothing is removed." Recommended as built.
- Under a test's daemon root the real-daemon browser spec can only see "gh not installed" (optional), not signed in
  or out; those two are covered by the host tests with the fake `gh`.

### Not done, by design

- No real `gh`, token or network was used; signed-in and signed-out states come from the fake `gh` and the fake world.
- `gh auth status` exits 1 both when signed out and when it cannot reach GitHub, so offline the first-run row reads
  "not signed in". The row is optional, and the github source's own check names the network cause. No change to the
  probe.
- No Queue item or chip for a quiet source.
