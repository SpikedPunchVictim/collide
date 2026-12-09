---
id: ts-0177-hd
kind: task
status: ready
title: "Owner check: GitHub on a throwaway repository"
owners: []
links:
  - { type: blocked-by, to: ts-0176-ds }
  - { type: blocked-by, to: ts-0290-dy }
---

## Goal

The Stage 5 checks that only the owner runs, against the real GitHub, on a throwaway repository: the 60 s edit, a real
close, a real delete and transfer, a real expired token and a real scope failure. It is also the one place the
hand-written fixtures of `ts-0172-xc` are compared with GitHub's real responses.

A build agent never runs it. It never touches the owner's real repositories, never reaches the network, never runs the
real `gh`, never reads a token, never starts a daemon against the owner's data, and never runs `claude`. It writes the
command lines and a short checklist under `### Owner checklist`, from the code and from the Built sections of
`ts-0168-tq` to `ts-0176-ds`. The owner runs them and records the result here as owner judgement, with what was
awkward.

The repository is a throwaway of the owner's own, ideally private, made for the check and deleted after, with a second
throwaway for the transfer. It is never this public repo's issues. The `gh` account is the owner's, or a second account
made for it. A scratch board (a temp clone) names the throwaway in `sources.github.repos`.

The owner's run is also where a difference between a fixture and a real response is recorded. Each becomes a fix item.

## Success criteria

- An issue edited on GitHub (its title, a label) appears on the board within 60 s at the default `pollSeconds`, measured
  with a stopwatch, three times. Owner-run.
- `setStatus` with category `done` through `collide task` closes the real issue, and the same with a version that
  another edit made stale returns a conflict before the write. Owner-run.
- An issue deleted by the repository's admin leaves the corpus within one reconcile interval (set `reconcileSeconds`
  small for the check, then once at the default). An issue transferred to the second throwaway also leaves
  it. Owner-run.
- A classic token without `repo` on a private throwaway names the missing scope and the fix at start. Owner-run.
- An expired or revoked token at start makes the source "could not check": the cached issues stay, one Queue item says
  to sign in again, and Retry after `gh auth login` clears it. Owner-run.
- A pull request on the throwaway is listed and read-only; an issue of a repo that is not the checkout's origin is
  listed and says it cannot be launched. A view over the real plan items and the issues lists both. Owner-run.
- The fixtures of `ts-0172-xc` match the real responses, or each difference is written down. Owner-run.
- The containment line, optional and owner-run (it costs a real run), from a real run on a board that names the
  throwaway: the run's environment holds no `GITHUB_TOKEN` or `GH_TOKEN` (the scrub of Stage 3e), and the run's agent
  cannot read the pack's token. Written with its known limit: the keychain can still let `gh` and
  git sign in from a sandboxed Bash once a git host is allowed for a phase (plan open question 33), so the check
  records what the person allowed.
- After ten minutes of watching, the rate-limit remaining is recorded, to show that a 304 poll costs nothing. Owner-run.

## Tests

None. The owner's run is the test.

## Notes

- The test rule for every item of Stage 5 applies to the builder who writes the checklist: no test touches the real
  home, real launchd, a real daemon, the keychain or the network. Tests that run the `collide` binary clear the
  environment (`env_clear()`) and set `HOME` and `COLLIDE_DAEMON_ROOT` to a temp root.
- Stage 5 items run one at a time, in link order. This is the last. Nothing here runs a real `claude`. No dependency is
  added.
- The checklist is written after `ts-0176-ds` is done, so it names the real commands and settings.
- Owner decisions: none recorded yet. The repository choice is an Owner's choice in the proposal of the split; the
  recommendation is a throwaway repository of the owner's own.

### Owner checklist

Names used below: `<you>` is the GitHub account that owns the two throwaways (your own, or a second account made for
this). `<check-a>` is the first throwaway (the board's origin, and where the issues are). `<check-b>` is the second
(the transfer target and the "other repo"). `<repo>` is your checkout of Collide. `$S` is the scratch folder of step 2.
Both throwaways are private. Nothing here touches this public repository's issues.

Where the commands run, and why. Your installed app and its daemon keep their data in the user's Application Support
folder (`DaemonPaths::for_home` in `host/src/daemon.rs`). Nothing below touches them. The check builds the current
main, starts its own daemon over `$S` (`COLLIDE_DAEMON_ROOT`, `DaemonPaths::under`), and uses the `collide` command
line. It starts no app (the app part is optional, in step 20). `gh` finds its sign-in through the real `HOME`, so the
check keeps it: the daemon runs under a temporary `HOME` (its settings and trust live there), and a one-line login
shell sets the real `HOME` back for the providers (the daemon reads its base environment through `$SHELL -l -i -c`,
`host/src/base_env.rs`). I ran this on fakes: the provider's `gh` saw the real `HOME`, the settings landed in `$S`.

What lands where, all under `$S` unless it says otherwise:

- `$S/run`: the socket, the token file and the lock of the daemon. `$S/data`: the store (`store/store.db`), the log
  (`daemon.log`), the runs, the SDK cache, and the pack's data folder (`pack-data/<board id>/collide~github`, which
  holds the `last-reconcile` file).
- `$S/home/.config/collide`: your per-user settings for this check (`boards/<board id>/config.yaml`) and the trust
  file (`trust.yaml`). Not your real `~/.config/collide`.
- `$S/packs`: the built-in packs (read-only files). `$S/board`: the scratch clone. `$S/shell`, `$S/env.sh`: step 3.
- The keychain: nothing. With `COLLIDE_DAEMON_ROOT` the secret store is in memory (`secret_store_for_root`), and the
  github pack stores no token (`readToken` in `packs/github/src/gh.ts` asks `gh` each time).
- Outside `$S`: `<repo>/target/debug` (step 2), what `gh` and your login shell's startup files write under your real
  `HOME` (their usual files), and what you do on GitHub.

The token. The pack calls `gh` in one place, `readToken`: `gh auth token --user <account>` when the `account` setting
is set, `gh auth token` when it is empty. Every other call goes to the REST API with that token held in memory. So
`account` = `<you>` is enough; no `gh auth switch`. The daemon passes `GH_TOKEN` and `GITHUB_TOKEN` to the pack
unchanged (`for_child` in `host/src/base_env.rs` strips neither for a provider). A run agent's environment is scrubbed
of them (Stage 3e). That is what the token checks in steps 15 and 16 use, so your stored sign-in is never changed.

1. Check the tools.
   - `gh auth status` shows `<you>` signed in with `repo` among its scopes. `jq --version`, `node --version` (22.18 or
     later), `git --version`.
   - `env | /usr/bin/grep -E '^(GH_TOKEN|GITHUB_TOKEN|COLLIDE_)'` prints nothing.
   - Why: a `GH_TOKEN` in your shell would reach the provider and hide your sign-in (`readToken`).

2. Make the scratch folder and build the current main.
   - `S=$(mktemp -d /tmp/c177.XXXXXX); echo "$S"` (keep it short: the socket path `$S/run/d.sock` has a 103-byte
     limit, `MAX_SOCKET_PATH_BYTES` in `host/src/daemon.rs`).
   - `cd <repo> && git log -1 --oneline` is the main you mean to check.
   - `cargo build -p collide-host --bins` writes only `<repo>/target/debug`. `BIN=<repo>/target/debug`.
   - `node scripts/build-packs.ts --out "$S/packs"` stages the packs (`COLLIDE_BUILTIN_PACKS`,
     `host/src/pack_location.rs`).

3. Write the two helper files. Source `$S/env.sh` in every terminal you use (set `S` and `BIN` first there).
   - `printf '#!/bin/sh\nexec /usr/bin/env HOME=%s %s "$@"\n' "$HOME" "$SHELL" > "$S/shell"; chmod +x "$S/shell"`
   - `mkdir -p "$S/home"`, then write `$S/env.sh`:
```
cat > "$S/env.sh" <<'END'
cx() { env HOME="$S/home" COLLIDE_DAEMON_ROOT="$S" SHELL="$S/shell" COLLIDE_BUILTIN_PACKS="$S/packs" "$@"; }
cxt() { cx GH_TOKEN="$TOK" "$@"; }
col() { cx "$BIN/collide" "$@"; }
colt() { cxt "$BIN/collide" "$@"; }
down() { kill $(lsof -t "$S/run/d.sock") 2>/dev/null; sleep 2; }
gl() { col tasks --json 2>/dev/null | jq -r '.tasks[] | select(.key | startswith("github:")) |
  [.key, .kind, .state.status, .title, (.labels | join(",")), .version, (.fields.launch_reason // "-")] | @tsv'; }
stale() { col tasks --json 2>/dev/null | jq -c '.stale_sources'; }
END
. "$S/env.sh"
```
   - `down` stops the daemon and its providers. Nothing else of the check keeps running.

4. Make the throwaways and seed them. The pull request gets number 7: that is `<pr>` below.
   - `gh repo create <you>/<check-a> --private --add-readme` and the same for `<check-b>`.
   - `gh label create check-label --repo <you>/<check-a> --color ededed`
   - In `<check-a>`, six issues, numbered 1 to 6 in this order:
     `gh issue create --repo <you>/<check-a> --title "check one" --body one --label check-label --assignee @me`, then
     titles `close me`, `delete me`, `move me`, `delete at default`, `not planned` (same command, no label).
   - `gh issue close 6 --repo <you>/<check-a> --reason "not planned"`
   - In `<check-b>`: `gh issue create --repo <you>/<check-b> --title "other repo" --body x`
   - A pull request without cloning:
```
BASE=$(gh api repos/<you>/<check-a> --jq .default_branch)
SHA=$(gh api repos/<you>/<check-a>/git/ref/heads/$BASE --jq .object.sha)
gh api repos/<you>/<check-a>/git/refs -f ref=refs/heads/check-pr -f sha="$SHA"
gh api -X PUT repos/<you>/<check-a>/contents/pr.txt -f message=add -f branch=check-pr \
  -f content="$(printf hi | base64)"
gh pr create --repo <you>/<check-a> --head check-pr --base "$BASE" --title "check pr" --body pr
```

5. Make the scratch board: a clone whose origin is `<check-a>`. Never push from it.
   - `gh repo clone <you>/<check-a> "$S/board" && cd "$S/board"`
   - The daemon runs under a temporary `HOME` and has no git identity there, so copy yours into this clone only:
```
git config user.name "$(git config --global user.name)"
git config user.email "$(git config --global user.email)"
```
   - `col init`, then name both repositories and add a view over the plan items and the issues:
```
printf 'sources:\n  github:\n    repos: [<you>/<check-a>, <you>/<check-b>]\n' >> .collide/board.yaml
mkdir -p .collide/views
printf 'name: everything\nwhere: '"'"'source == "plan" || source == "github"'"'"'\n' > .collide/views/everything.yaml
git add .collide && git commit -q -m scratch
col trust --yes
```
   - The first `col` call starts the daemon and says so. With `account` still empty it uses the account `gh` has active;
     the next step fixes that.
   - Two plan items for the mixed view:
     `EP=$(col task create "Check epic" kind=epic --commit --json | jq -r .task.id)` then
     `col task create "Check plan item" epic=$EP --commit`
   - Why `trust` first: `config set` for a pack setting needs a board whose line is trusted, and a view file added
     after trust needs `col trust --yes` again.

6. Set the account and the first settings (run these inside `$S/board`).
   - `col config set collide/github.account <you>` then `col config get collide/github.account`.
   - A setting change restarts the provider once (`ts-0170-gh`, `sources.rs`); the daemon does not restart. The
     setting is the board's user layer, kept in `$S/home/.config/collide/boards/<board id>/config.yaml`.
   - `gl` lists the six issues of `<check-a>` (the closed `not planned` one included), `<pr>`, and the `<check-b>`
     issue. `stale` prints `[]`.
   - Why `--user`: `readToken` in `packs/github/src/gh.ts` is the only `gh` call (`/usr/bin/grep -n execFile
     packs/github/src/*.ts` shows one), and it adds `--user` whenever `account` is set.

7. The 60 s edit, three times (default `pollSeconds` is 30; `col config get collide/github.pollSeconds` shows 30).
   - Run 1, a title: `SECONDS=0; gh issue edit 1 --repo <you>/<check-a> --title "edit one"`, then
     `until gl | /usr/bin/grep -q "edit one"; do sleep 1; done; echo "$SECONDS s"`.
   - Run 2, a label: `gh label create check-two --repo <you>/<check-a> --color ededed`, then the same with
     `--add-label check-two` and `until gl | /usr/bin/grep -q "check-two"; do sleep 1; done`.
   - Run 3, a title again: `edit two`.
   - Look for: each under 60 s. Write the three times down.
   - Why: the poll lists with `since` and a stored ETag (`readRepo`/`poll` in `packs/github/src/watch.ts`).

8. `setStatus` done, and a stale version.
   - `col task github:<you>/<check-a>#2 setStatus done` exits 0.
     `gh issue view 2 --repo <you>/<check-a> --json state,stateReason` says `CLOSED`, `COMPLETED`.
   - Make the cache stay old: `col config set collide/github.pollSeconds 300` (the provider restarts and lists once).
   - The version the daemon has: `col task github:<you>/<check-a>#1 --json | jq -r .task.version`. It equals
     `gh api repos/<you>/<check-a>/issues/1 --jq .updated_at` (the issue's `updated_at` is the version: `taskOf` in
     `issues.ts`).
   - Edit on GitHub, then at once run the op: `gh issue edit 1 --repo <you>/<check-a> --body "changed on GitHub"`;
     `col task github:<you>/<check-a>#1 setStatus done; echo "exit $?"`.
   - Look for: exit 4 (conflict) and no write: `gh issue view 1 --repo <you>/<check-a> --json state` says `OPEN`.
   - Why: the CLI sends the daemon's cached version (`host/src/task_daemon.rs`) and the pack reads the issue first and
     compares (`applyOp` in `packs/github/src/apply.ts`).
   - Back to default: `col config set collide/github.pollSeconds 30`.

9. The pull request, the other repo's issue, and the mixed view.
   - `gl` shows `<pr>` with kind `pull-request` and launch reason `A pull request is read-only here`.
   - The `<check-b>` row says `No board here for <you>/<check-b>: launch from a board in that repository`.
   - A `<check-a>` issue row says `-` (it can be launched).
   - `col task github:<you>/<check-a>#<pr> setStatus done; echo "exit $?"` is refused (exit 5), the pull request is
     unchanged.
   - `col tasks --view everything` lists the two plan items and the GitHub rows together.
   - Why: `launchReason` in `issues.ts`; the refusal is in `applyOp`.

10. Delete and transfer, with a small reconcile.
    - `col config set collide/github.reconcileSeconds 60`.
    - Delete (admin): `SECONDS=0; gh issue delete 3 --repo <you>/<check-a> --yes`, then
      `until ! gl | /usr/bin/grep -q -F "<check-a>#3"; do sleep 1; done; echo "$SECONDS s"`.
    - Transfer: `gh issue transfer 4 <you>/<check-b> --repo <you>/<check-a>`, then the same wait for `<check-a>#4`.
      Note when the moved issue shows under `<check-b>`.
    - Look for: both old keys gone within about one reconcile (60 s) plus one poll. A poll does not see a delete; the
      reconcile does (`causeOf` in `watch.ts`: 410 means deleted, 301 means transferred).
    - Wait up to three minutes before calling it a fail.

11. Delete once at the default reconcile (this one takes up to an hour; do steps 12 and 13 meanwhile).
    - `col config set collide/github.reconcileSeconds 3600`
    - `SECONDS=0; gh issue delete 5 --repo <you>/<check-a> --yes`. Write the clock time down.
    - Check at the end of the hour: `gl | /usr/bin/grep -c -F "<check-a>#5"` is 0. Write the time it took.

12. Ten minutes of watching: the rate limit. Do not call `gh api` between the two readings (it would count).
    - Now: `gh api rate_limit --jq '.resources.core | [.limit, .remaining, .reset] | @tsv'`. Write it down.
    - Wait ten minutes with the daemon running at the default poll and no other edits.
    - Again the same command. Write `remaining` down.
    - Look for: `remaining` has not dropped by about a request for every poll (20 polls in ten minutes, two repos). A
      drop of a few requests is the delete in step 11 and the 304s that the ETag makes free (`etags` in `watch.ts`).

13. The fixtures against the real answers. Make the folder: `F=$(mktemp -d); echo "$F"`. Run these as `<you>`:
```
gh api repos/<you>/<check-a> > "$F/repo-private.json"
gh api repos/<any-public-repo> > "$F/repo.json"
gh api repos/<you>/<check-a>/issues/1 > "$F/issue.json"
gh api 'repos/<you>/<check-a>/issues?state=all&per_page=100' \
  --jq '[.[] | select(.pull_request)] | .[0]' > "$F/pull-in-issues.json"
gh api repos/<you>/<check-a>/issues/6/events \
  --jq '[.[] | select(.event == "closed")] | .[0]' > "$F/issue-event.json"
gh api -i 'repos/<you>/<check-a>/issues?per_page=1' > "$F/list-headers.txt"
gh api graphql -f query='{__type(name:"CommentAuthorAssociation"){enumValues{name}}}' > "$F/associations.json"
gh api repos/<you>/<check-a>/issues/99999 > "$F/error-not-found.json" 2>/dev/null
gh api repos/<you>/<check-a>/issues/3 > "$F/error-gone.json" 2>/dev/null
GH_TOKEN=not-a-token gh api user > "$F/error-bad-credentials.json" 2>/dev/null
```
    - What each stands for: `repo-private.json` and `repo.json` are the repository answers the scope check reads
      (`scopeCheck`); `issue.json` is one issue (`issues.ts`, and `issue()` in `host/tests/common/fake_github.rs`);
      `pull-in-issues.json` is a pull request inside the issues list; `issue-event.json` is a `closed` event with
      `state_reason`; `associations.json` is the list of author associations for the trust field; the `error-*.json` are
      the error bodies the client classifies (`answerOf` in `api.ts`).
    - `error-forbidden.json` (403 with "Resource not accessible by personal access token") needs a fine-grained token
      without the Issues permission: skip it unless you have one. `error-rate-limit.json` cannot be made on purpose.
      Write "not compared" for both.
    - `list-headers.txt` shows the headers the client reads: `etag`, `link`, `x-ratelimit-*`, `x-oauth-scopes`
      (`fake-github.ts` sends the same). Get an ETag from it and ask again:
      `gh api -i -H 'If-None-Match: <etag>' 'repos/<you>/<check-a>/issues?per_page=1' | head -1` says `304`.
    - The raw redirect for a transferred issue, which `gh api` would follow (the token goes through `curl -K -`, not
      the command line): `printf 'header = "Authorization: Bearer %s"\n' "$(gh auth token --user <you>)" |
      curl -sS -K - -i https://api.github.com/repos/<you>/<check-a>/issues/4 | head -20`. Expect `301` and a
      `Location` that names `<check-b>`. The pack asks without following it (`refuseRedirects`).
    - Compare field names and types, not values (`FIX` is the fixture folder `<repo>/packs/github/test/fixtures`):
```
SHAPE='. as $d | [paths(scalars) as $p | ($p | map(select(type=="string")) | join(".")) + ":" +
  ($d | getpath($p) | type)] | unique | .[]'
for f in issue repo repo-private pull-in-issues issue-event error-not-found error-gone error-bad-credentials; do
  echo "== $f (< only in the fixture, > only in GitHub's answer)"
  diff <(jq -r 'del(._follows) | '"$SHAPE" "$FIX/$f.json") <(jq -r "$SHAPE" "$F/$f.json")
done
```
    - `associations.json`: `jq -r '.data.__type.enumValues[].name' "$F/associations.json"` against the two lists in
      `packs/github/test/fixtures/associations.json`.
    - A `<` line (the fixture has a field GitHub did not send, or another type) is a difference to write down. A `>`
      line is only extra; note it if the pack reads it. Each written difference becomes a fix item.

14. Wait for step 11 to finish. The defaults are back: `col config get collide/github.reconcileSeconds` says
    3600, `pollSeconds` 30.

15. An expired or revoked token, first. Its revoke also shows that the typed token is the one the pack uses: only
    that token can be revoked. If no stale line comes in this step, stop, since step 16 could not be trusted.
    Your stored sign-in is not touched: the token goes into the daemon's environment only, and with `account` empty
    the pack runs `gh auth token`, which prints `GH_TOKEN` when it is set.
    - `col config set collide/github.account ""`, then `down` (the next `colt` call starts the daemon with the token).
    - Make a classic token `check-repo`, one day, scope `repo` only.
    - `printf 'token: '; read -rs TOK; echo` (type the token; nothing is shown and nothing is written to a file).
    - Look: `[ "$(GH_TOKEN="$TOK" gh auth token)" = "$TOK" ] && echo gh-uses-the-typed-token` prints the sentence.
      If it does not, stop: the check would use your stored token.
    - `colt tasks`. No stale line; `gl` lists the rows; `stale` prints `[]`.
    - Revoke it: on GitHub delete `check-repo` (or let it expire). Do not restart the daemon.
    - Wait for the next poll: `until [ "$(stale)" != "[]" ]; do sleep 2; done; stale`. It shows cause `auth`.
    - Look for: the reason says `GitHub rejected the token (HTTP 401: Bad credentials): run `gh auth login``; `gl` still
      lists the cached issues (they stay); `col tasks` still lists the plan items.
    - The one Queue item and Retry are app-only (step 20). The CLI shows the same reason on stderr.
    - Sign in again: this route cannot do it with Retry, because the daemon's `GH_TOKEN` is fixed. Make another
      `check-repo` token, `down`, `printf 'token: '; read -rs TOK; echo`, `colt tasks`: the stale line is gone and the
      rows are back. Record that as "restart, not Retry" (see Decisions).
    - `down; unset TOK`. Delete the token on GitHub.

16. The classic token without `repo` (same environment route as step 15).
    - On GitHub, Settings, Developer settings, Personal access tokens (classic): make `check-noscope`, one day, no
      scopes ticked. Do not copy it anywhere but the prompt below.
    - `account` is still empty and the daemon is down (end of step 15).
    - `printf 'token: '; read -rs TOK; echo`, and the same `gh-uses-the-typed-token` look as in step 15.
    - `GH_TOKEN="$TOK" gh api -i repos/<you>/<check-a> 2>&1 | /usr/bin/grep -i -E '^(HTTP|x-oauth-scopes)'` shows the
      answer GitHub gives this token for the private repository (expect 404, scopes empty).
    - `colt tasks` starts the daemon with the token. The stderr line "source github may be out of date" names the
      reason. Write the whole sentence down.
    - Look for: the sentence names the missing `repo` scope and the fix `gh auth refresh -s repo` (`scopeCheck` in
      `provider.ts`, after `ts-0290-dy`: GitHub answers 404, and the scopes header shows a classic token without
      `repo`). If it says only "was not found ... Issues: read and write", record "fail: scope not named".
    - `down; unset TOK`. Delete `check-noscope` on GitHub.

17. Back to your own sign-in for the rest. `col config set collide/github.account <you>`. Your stored `gh` token was
    never changed; `gh auth status` still says `<you>` signed in.

18. Optional, paid: skip unless you set a cap. The containment line. Not dry-run by the writer of this list.
    - It shows two things, from one real `claude` run on a board that names the throwaway: the run's environment has no
      `GITHUB_TOKEN` or `GH_TOKEN`, and the run's agent cannot read the pack's token (it is never on disk; `readToken`).
    - Known limit (plan open question 33, `ts-0243-zv`): once a git host is allowed for a phase, the keychain can still
      let `gh` and git sign in from a sandboxed Bash. Write down what you allowed.
    - Set up like `ts-0259-tq`: `claude` signs in through the keychain, which a temporary `HOME` hides, so put a
      `claude` wrapper first on the daemon's `PATH` that sets your real `HOME` and `CLAUDE_CONFIG_DIR=$S/claude`, and
      sign in there once (you type it). Leave `GH_TOKEN` and `GITHUB_TOKEN` unset: the check wants none in the run.
    - Start one phase on a plan item of the scratch board: `col run <task-file> --budget <cap>`. You choose `<cap>`.
    - Ask the agent to run `printenv | /usr/bin/grep -c -E '^(GH_TOKEN|GITHUB_TOKEN)='` (expect 0) and
      `find "$S/data/pack-data" -maxdepth 3` (expect refused or nothing), and `gh auth token` (record what happened and
      what you had allowed).

19. Optional, with step 18: run agents refuse every GitHub write (owner decision; Stage 9 revisits). In the same run
    ask the agent to try `gh issue close 1 --repo <you>/<check-a>`. Expected: refused, and issue 1 stays open.

20. Optional: the Queue item and Retry in the dev app. Not dry-run by the writer of this list (it builds and opens
    the app). It attaches to the daemon over `$S`, so start it after step 16's first part (the revoked token), with the
    daemon still up:
    - From `<repo>/app`:
```
env HOME="$S/home" COLLIDE_DAEMON_ROOT="$S" SHELL="$S/shell" COLLIDE_BUILTIN_PACKS="$S/packs" \
  CARGO_HOME="$HOME/.cargo" RUSTUP_HOME="$HOME/.rustup" pnpm tauri dev
```
    - Open `$S/board` in it. Look for one Queue item with the chip `Source unreachable` and the sign-in words, and
      Retry (`QUEUE_KIND_WORDS.source_check` in `app/src/loop/Queue.tsx`). Retry with the same revoked token keeps it.
    - Close the app window and Ctrl-C the terminal.

21. Cleanup, last. Each by its exact path.
    - `down` (it stops the daemon over `$S` and its providers). `ps -axo pid,command | /usr/bin/grep "$S"` is empty.
    - `unset TOK`. Your `gh` sign-in needs no restore (steps 15 and 16 never changed it). `gh auth status` to be sure.
    - Delete the throwaways. `gh repo delete` needs the `delete_repo` scope, which `gh` does not have by default:
      `gh auth refresh -s delete_repo` (a browser step you do yourself), then
      `gh repo delete <you>/<check-a> --yes`, `gh repo delete <you>/<check-b> --yes`, then take the scope off again:
      `gh auth refresh -r delete_repo`. `gh auth status` should list no `delete_repo`.
    - GitHub Settings: delete any of `check-noscope`, `check-repo` that are left.
    - Delete the scratch folder, with the packs unlocked first (they are read-only):
      `chmod -R u+w "$S" && rm -rf -- "$S"` (the path `$S` printed in step 2; it holds the clone, the settings, the
      trust file, the pack data and the log).
    - Delete the saved answers: `rm -rf -- "$F"` (the path printed in step 13).
    - Check nothing leaked into your own data: `find ~/.config/collide ~/Library/"Application Support"/Collide
      -newer "$S/shell" 2>/dev/null` before you delete `$S` prints nothing from this check.

### Owner results

For each step: pass or fail, the time or value measured, and what was awkward. If a step was skipped, say why.

1. Tools:
2. Build and scratch folder:
3. Helper files:
4. Throwaways and seeds:
5. Scratch board:
6. Account and settings (`stale` after the first list):
7. 60 s edit: run 1 (title) ___ s; run 2 (label) ___ s; run 3 (title) ___ s:
8. Done through the CLI (exit, issue state); stale version (exit, issue state):
9. Pull request, other-repo issue, mixed view (the reasons seen):
10. Delete at a 60 s reconcile ___ s; transfer: old key left after ___ s, new key appeared after ___ s:
11. Delete at the default reconcile (time to leave the corpus):
12. Rate limit: `remaining` at the start ___, after ten minutes ___, reset ___:
13. Fixtures (per file: same or the differences; "not compared" for the two skipped; the 301 and the `Location`):
14. Defaults restored:
15. Revoked token, first (cause, reason sentence, cached rows kept; the restart that cleared it):
16. Classic token without `repo` (the 404 and its scopes header; the whole sentence; did it name the scope and fix):
17. Own sign-in unchanged:
18. Containment line (optional; cap chosen; what the run saw; what you allowed):
19. Agent refusal of a GitHub write (optional):
20. Queue item and Retry (optional; chip, words, Retry result):
21. Cleanup (what was left, if anything):

Overall: what was awkward, and what you would change in the checklist.

### Decisions for the owner

1. Which daemon and app. Recommended (the above): the current main's `collide` and daemon over a scratch root, no app,
   with a login shell that restores the real `HOME`. It is the only way found that keeps `gh`'s sign-in (a temporary
   `HOME` hides it, so `pnpm look start --app`, which sets `HOME` to its root, cannot be used for GitHub). Options:
   (a) this; (b) run the dev app (step 20) as the main way: shows the Queue and Retry, is not dry-run, and needs a
   build of the app; (c) your installed app and daemon: not recommended, it may be an older build and it would write
   the throwaway's issues into your real board data and settings. The Queue item and Retry are only in the app, so
   with (a) alone the "one Queue item" and "Retry" parts of the expired-token criterion are not checked.
2. Whose account owns the throwaways. Recommended: your own, private (what the item says). A second account makes
   `account` meaningful to test, but costs a second sign-in and a second pair of repositories.
3. Retry after signing in again. With the `GH_TOKEN` route (steps 15 and 16, which leave your stored token alone) Retry
   cannot succeed, because the daemon's token is fixed in its environment: only a restart clears it. Options:
   (a) accept "restart, not Retry" and mark that clause not checked (recommended); (b) a second GitHub account that
   owns the throwaways: `gh auth login` as it, `account` = it, revoke its token, `gh auth login` again, Retry in the
   app; restore with `gh auth switch --user <you>` and `gh auth logout --user <second>`; (c) log a typed token over
   your own sign-in (`gh auth login --with-token`), which replaces your stored token and is restored by logging in
   again. Not recommended.
4. The scope criterion would not pass as written: GitHub answers 404 for a private repository to a classic token
   without `repo`, so the "no `repo` scope" sentence was never reached, and both fakes gave an answer GitHub does not
   give. Coordinator (2026-12-08): filed `ts-0290-dy` (the 404 names the scope when the scopes header is a classic
   token's without `repo`; the fakes answer 404); this item waits on it, and step 16 checks the fixed words live.
5. The default-reconcile delete takes up to an hour (step 11). Recommended: keep it, started before the rate-limit
   watch so the hour passes during steps 12 and 13. Skipping it leaves that half of the criterion unchecked.
6. The containment line (steps 18 and 19) costs a real run. It is optional; the cap is yours to set, none is chosen
   here. Its harness is the heaviest part (a `claude` wrapper and a separate sign-in), and `ts-0259-tq` already
   measured the scrub and the pack-data refusal on fakes. Recommended: skip it unless you want it on a real GitHub
   board.
7. Cleanup of what only Collide wrote: everything is under `$S` except `<repo>/target/debug` (a normal build output,
   left in place). Nothing lands under your real `~/.config/collide`; the `find` in step 21 shows it. There is no
   clean way to avoid the build output, and none is needed.
