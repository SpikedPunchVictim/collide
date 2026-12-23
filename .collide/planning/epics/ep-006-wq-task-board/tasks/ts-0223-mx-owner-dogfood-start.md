---
id: ts-0223-mx
kind: task
status: active
title: "Owner: dogfood start"
owners: []
links:
  - { type: blocked-by, to: ts-0214-rz }
  - { type: blocked-by, to: ts-0235-bk }
---

## Goal

The owner starts using Collide, with their real `HOME`, to build Collide: small items, run and reviewed through the
app and its in-app agent. Friction found is filed as items. It also closes the keychain check `ts-0197-uj` carried.

What exists.
- After Stage 6b the app has the board, the thin loop (`collide run`, the Run button), the in-app agent and Settings
  with secrets in the login keychain (`ts-0193-gk`, `host/src/secret_store.rs`).
- `ts-0197-uj`, the owner's run, step 36: Part B overrode `HOME`, so the keychain was not found ("Keychain Not Found";
  macOS reads `$HOME/Library/Keychains`). Steps 36, 37, 39 and 41's delete were skipped (owner, option A, 2026-11-27)
  and carried here.

What this adds.
- **The keychain check, with the real `HOME`.** A throwaway secret set from Settings shows "Set", is seen in the login
  keychain by its attributes only (`security find-generic-password` with no `-w` or `-g`), is in no file under the
  daemon's root, still shows "Set" after a restart, and is deleted at the end.
- **Dogfooding.** The owner opens the Collide checkout as a board in their real Collide and runs small items through
  the loop. Each friction point is filed as an item, with what was done, what was seen and what was expected.
- An owner checklist, written by an agent before the owner starts and run by the agent first as far as it can without
  the real `HOME`, as `ts-0197-uj`'s was. It lists what the real `HOME` changes (the real daemon root, a launchd job,
  the keychain) and how each is undone.

## Success criteria

- The keychain steps pass, or each failure is filed.
- At least three items built through Collide end to end (run, review, commit), each recorded with its time and what
  was awkward.
- The friction list is filed as items, each with the plan stage it belongs to.

## Tests

- None of its own: the owner's run is the test.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 6b (after the walkthrough); revision 33.
- Owner decision (2026-11-27): dogfooding starts after Stage 6b, chosen over before 6b and over carrying only the
  keychain check.
- Spend: the Claude runs are on the owner's own account. The owner sets a cap when they start; the checklist asks for
  it, and no agent starts a real `claude` without it.
- It uses the owner's real Collide root. Before it, `ts-0222-gx` lets the owner remove the leftover check boards.
- Stage 6b item (revision 33, 2026-11-27). It runs after `ts-0214-rz`.

### Owner checklist

You run this by hand, in the app you build in step 2. A build agent ran nothing here: no `tauri build`, no app, no
daemon, no `collide`, no `claude`, no `security`, no `launchctl`. It is written from the code and from the earlier
checks `ts-0083-uf` (one real prompt through the app), `ts-0197-uj` (its incident and its carried keychain steps) and
`ts-0214-rz` (the bundled app, the keychain). Every command is yours to run.

Words. `<collide checkout>` is this repository on your machine (`$CHECKOUT` in the commands, set in step 1). "The
coordinating agent" is the agent you work with in this repository: it runs the gates and the public-repo checks on
what you accept, and it pushes, with your say, at the end. You never push. The cap for all real Claude runs here is
**$10.00**, on your own Claude account. Tick each box and write the result under Record.

**Each run stops at its own budget, and the app runs a typed prompt, not a board card.** Found in the code:
- Start. The only way to run in the app is the Loop page: you type a prompt, Collide makes a scratch task of it and
  starts a `collide/quick` run on that task (`startRun` in `app/src/loop/loop.ts`, `run.start` with the workflow
  `collide/quick`). A card on the Tasks page cannot be run (the plan brings launching from the board in Stage 9a). The
  agent receives the text you typed, as the first turn, and nothing of the task file. So to run a plan item you type
  words that name the item's file: it is in the run's worktree, because the worktree is made from the last commit.
- `collide run <task file>` can start an item's file from a terminal with `--budget`, but that run has no review, no
  accept and no worktree clean-up (`ts-0159-ra`: a file run makes no Review item). It is not used here.
- Budget (`ts-0235-bk`). The Loop page's "Stop at $" field, beside "Start", caps each run; it holds 2.50 until you
  change it. The amount reaches Claude as `--max-budget-usd`, and a run that reaches it stops itself and leaves its
  work to review or discard. A send-back is a new run, capped by the same field. The review card shows the run's cost
  ("Cost $0.84"). Two rules keep the $10.00: (1) before each start, the spend so far plus the "Stop at" amount is at
  most $10.00 (lower the amount to what is left); (2) pick small items. A run you cannot judge is stopped with step
  16's command.
- Model. The builder's alias is `fast`, mapped per user in `~/.config/collide/models.yaml`; the page cannot pick
  another. Step 3 shows your mapping.

**What your real `HOME` changes, and how to undo each.** No `HOME` or `COLLIDE_DAEMON_ROOT` is overridden anywhere
below, and you never set either. With `COLLIDE_DAEMON_ROOT` set the daemon keeps secrets in memory and starts no
launchd job (`secret_store_for_root`, `launchctl_from_env`), so a block run in a shell that has it set would not do
what this check is for, and a `collide` command run in a shell with a wrong `HOME` starts stray daemons: that was the
incident of `ts-0197-uj` (three daemons, one on your real root, and a board added to it). So step 1 defines a guard
that every `collide` command below goes through, and the app is started with the variable removed.
- **Your real daemon root, `~/Library/Application Support/Collide`** (`DaemonPaths::for_home` in `host/src/daemon.rs`).
  - `store/store.db`: the board entry for the Collide checkout, its scratch tasks (one for each prompt you send), the
    runs and the board's last pick. `daemon.log`: the daemon's log. `run/`: the socket and token.
  - `runs/<run id>/`: each run's record and shim files.
  - `workspaces/<run id>/`: each run's worktree. This is a full copy of the checkout's files (a git worktree of the
    Collide checkout), plus whatever the agent builds there: `pnpm install` makes `node_modules` and `cargo` makes a
    `target` folder of many gigabytes. A run pauses with a "disk" item when free space is under 5 GiB. Accept and
    discard remove the worktree; nothing else does. Prefer items that need no Rust build.
  - Undo: accept or discard each run (step 19 or 18). The board entry and the daemon stay by design (step 25).
- **The launchd job.** The app joins the daemon you already have, if one answers; otherwise it starts one as a
  one-shot launchd job with a label starting `dev.collide.daemon` (`launch.rs`). The daemon outlives the app. It runs
  the `collide-daemon` that sat beside the app when it started, so a daemon from before your build runs old code:
  step 4 restarts it. Undo: stop it as step 4 does; it boots its job out when it stops. It is not started at login.
- **The login keychain.** Service `collide`. The endpoint token (account `ui_tools.endpoint_token`, made by
  `ts-0214-rz`) is yours and stays. This check adds one throwaway item, account `pack.chk.token` (step 7), and
  deletes it in step 11. No dogfood run writes a secret.
- **Settings files** under `~/.config/collide`. `config.yaml`: this check adds nothing; step 3 keeps a copy and step 23
  diffs it. `models.yaml`: step 3 makes it only when it is missing. `trust.yaml`: gains one line for the throwaway
  repository of step 6 (trusting its pack); no command removes a line, and a stale line is harmless. `boards/<board
  id>/`: your saved views of a board, and nothing unless you save one.
- **Claude's own per-path state.** Claude Code keeps files for each folder it runs in, under `~/.claude/projects/` (a
  folder named from the path) and an entry for the path in `~/.claude.json`. A run in a new worktree path makes new
  ones, so each run leaves some. This was not read here and the exact names were not checked: step 24 lists what is
  there. They hold the run's transcript, so keep them until the friction list is filed. Undo: step 24.
- **Git in the checkout.** A run adds a linked worktree (`.git/worktrees/<run id>`) and a branch `collide/<run id>`.
  Accept merges that branch into the checkout's current branch: **local commits only, nothing is pushed**. Your own
  worktrees and branches from earlier checks (for example `owner-check-0083`) are not touched.
- **Which app.** `tauri.conf.json` has `bundle.active: false`, so there is no `.app` and no installer: the app is
  `<collide checkout>/target/debug/collide-app`, built by `tauri build --debug --no-bundle` (`ts-0214-rz` step 1 did
  exactly this), with `collide-daemon` and `collide` beside it. A release build has never been made here. Keep the
  same build for all three runs: do not rebuild between them, and ask the coordinating agent not to run `cargo clean`
  while a run is live, since its gates build in the same `target/`. A rebuild replaces the files under a running
  daemon and a later start would then use the new ones.
- **The agent's own settings.** The builder role reads your Claude settings, hooks and environment (`--config user`,
  `host/src/run_cli.rs` help text), and its `PATH` is your login shell's, captured by the daemon. `claude` uses your
  login. So your hooks and permission rules apply inside a run.

**Set up** (terminal 1, real `HOME`, a new Terminal window; keep it open)

1. [ ] In terminal 1, `cd` into your Collide checkout, then run this. It sets `$CHECKOUT` as a real path (a board is
   compared by real path) and makes two helpers: `ckhome` stops with `STOP` when `COLLIDE_DAEMON_ROOT` is set or
   `HOME` is not your real home folder, and `coll` runs the built `collide` only after `ckhome` passes. Later
   commands start with `ckhome &&` or use `coll`. Expect the last line `ckhome ok`; any `STOP` line means: open a new
   window and begin again.

```sh
CHECKOUT="$(cd "$(git rev-parse --show-toplevel)" && pwd -P)"; cd "$CHECKOUT"
function ckhome {
  [ -z "${COLLIDE_DAEMON_ROOT:-}" ] || { echo "STOP: COLLIDE_DAEMON_ROOT is set"; return 1; }
  [ "$HOME" = "$(eval echo "~$(id -un)")" ] || { echo "STOP: HOME is not your real home"; return 1; }
}
function coll { ckhome && "$CHECKOUT/target/debug/collide" "$@"; }
ckhome && echo "ckhome ok"
```

2. [ ] Build, as `ts-0214-rz` step 1 did (about 65 s for the app when warm; more after many commits). Expect the three
   files listed, and `Built application at: ... target/debug/collide-app`.

```sh
pnpm install
pnpm build:packs
pnpm --filter @collide/app build
cargo build -p collide-host
pnpm --filter @collide/app exec tauri build --debug --no-bundle
ls target/debug/collide-app target/debug/collide target/debug/collide-daemon
```

3. [ ] Keep "before" copies and read the state the runs start from. Expect: `git status` shows only files you know
   (two untracked images at the time of writing); the branch is the one you want runs merged into (accept refuses
   any other); `commit signing: not set` (if it says `true`, tell the coordinating agent now: an accept or Collide's
   own commit on top of a run could wait for a signing prompt); the model mapping prints in the last block.

```sh
SCRATCH="$(mktemp -d /tmp/collide-dogfood.XXXXXX)"; echo "$SCRATCH"
cp "$HOME/.config/collide/config.yaml" "$SCRATCH/config.before.yaml" 2>/dev/null || echo "no config.yaml yet"
cp "$HOME/.config/collide/models.yaml" "$SCRATCH/models.before.yaml" 2>/dev/null || echo "no models.yaml yet"
launchctl list | grep dev.collide.daemon | sort > "$SCRATCH/launchd-before.txt"; cat "$SCRATCH/launchd-before.txt"
git -C "$CHECKOUT" worktree list > "$SCRATCH/worktrees-before.txt"
git -C "$CHECKOUT" branch --list > "$SCRATCH/branches-before.txt"
find "$HOME/Library" -maxdepth 3 -iname '*collide*' 2>/dev/null | sort > "$SCRATCH/lib-before.txt"
git -C "$CHECKOUT" config --get commit.gpgsign || echo "commit signing: not set"
git -C "$CHECKOUT" branch --show-current
git -C "$CHECKOUT" status --short
df -h "$HOME" | tail -1
security find-generic-password -s collide -a pack.chk.token > /dev/null 2>&1 \
  && echo "THROWAWAY ALREADY THERE: stop" || echo "throwaway key: not there"
```

   The model: if `models.yaml` is missing, this makes it, with `fast` mapped to `sonnet`. If the file is there, leave
   it and read the last line. `fast` must be under `tools:`, `claude:`; with no `fast` line a start is refused and
   the Loop page says the alias has no mapping (add the line by hand). If it names `opus`, change it to `sonnet`
   for this check: three runs on the dearest model do not fit $10 with a margin. If it names `haiku`, it is the
   cheapest and may be too weak for Rust; the coordinating agent can advise per item.

```sh
M="$HOME/.config/collide/models.yaml"
if [ -e "$M" ]; then
  cat "$M"
else
  mkdir -p "$HOME/.config/collide" && printf 'tools:\n  claude:\n    fast: { name: sonnet }\n' > "$M" && echo "made $M"
fi
```

4. [ ] Restart your daemon so it runs this build. First quit the app if it is open (Command-Q), or it starts a new
   daemon the moment you stop this one. The `ls` must show no run folder you want to keep (a live run goes on after a
   restart, but do not rely on it). Expect the last two commands to print nothing.

```sh
D="$HOME/Library/Application Support/Collide"
ls "$D/workspaces"
pid="$(grep 'starting, pid' "$D/daemon.log" | tail -1 | sed 's/.*pid //')"; echo "daemon pid: $pid"
ckhome && ps -p "$pid" -o command= | grep -q collide-daemon && kill -TERM "$pid"
sleep 3
launchctl list | grep dev.collide.daemon
ps -p "$pid" -o pid=,command=
```

   A pid that is not running is fine (no daemon was up): the first line of `ps` is then empty too.

5. [ ] Terminal 2, a second new Terminal window, real `HOME`; `cd` into the checkout first. Start the app, with
   `claude`, `node` and `pnpm` on `PATH` as in your normal shell. Keep the window in view: the app prints a line
   starting `collide:` when something fails, and nothing when all is well. The window may open behind others: click
   the Dock icon. Make it wider than 900 px. The first start starts a fresh daemon (a launchd job).

```sh
CHECKOUT="$(cd "$(git rev-parse --show-toplevel)" && pwd -P)"
if [ -n "${COLLIDE_DAEMON_ROOT:-}" ]; then
  echo "STOP: COLLIDE_DAEMON_ROOT is set"
else
  "$CHECKOUT/target/debug/collide-app"
fi
```

**The keychain check, with the real `HOME`** (carried from `ts-0197-uj` steps 36, 37, 39 and 41; `ts-0214-rz` showed
a throwaway key lands in the login keychain, in no file, and is removed; what is left is that the key still reads
"Set" after the app quits and opens again)

The Settings page shows "Set" only for a secret that a pack declares, so the check uses a throwaway repository with a
one-line pack that asks for a secret (`ts-0197-uj` step 31), opened as a second board. The item is named
`pack.<pack>.<key>` (`pack_item` in `host/src/secret_store.rs`): here `pack.chk.token`, under the service `collide`.

6. [ ] Terminal 1. Make the throwaway repository. The git settings are ignored so your own hooks and signing stay out
   of it. The last command must print `0`.

```sh
KR="$SCRATCH/secret-repo"
env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null git init -q -b main "$KR"
function kgit { env GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null git -C "$KR" "$@"; }
mkdir -p "$KR/.collide/packs/chk"
printf 'apiVersion: collide/v0\nname: chk\nversion: 1.0.0\nconfig:\n  token: { type: string, secret: true }\n' \
  > "$KR/.collide/packs/chk/pack.yaml"
printf 'packs:\n  - source: repo:.collide/packs/chk\n' > "$KR/.collide/board.yaml"
echo check > "$KR/README.md"
kgit add .
kgit -c user.name=check -c user.email=check@example.invalid commit -q -m first
kgit status --short | wc -l
```

7. [ ] Open it as a board and set the secret. Put the folder path on the clipboard:

```sh
printf %s "$KR" | pbcopy
```

   In the window, open the board menu (top left), paste into "Folder path" and press "Open folder", then "Open the
   board". A window "Trust the packs this repo brings?" names `chk`: press "Trust and open". Open Settings (top), the
   tab "Secrets". The row `token` reads "Not set" with a "Set…" button. Press it: the window "Set token" opens. Type
   this in "Value" and press "Save to keychain":

```text
collide-check-not-a-secret
```

   The window closes and the row reads "Set", with "Replace…". The value shows nowhere on the page.

8. [ ] Terminal 1. See the item by its attributes only: the command has no `-w` and no `-g`, so it prints no value and
   asks for no password. Expect a `keychain:` line that names your login keychain (`login.keychain-db`), then
   `"svce"<blob>="collide"` and `"acct"<blob>="pack.chk.token"`. "Could not be found" means the secret went
   elsewhere: record it and stop.

```sh
security find-generic-password -s collide -a pack.chk.token | grep -E '^keychain|"(svce|acct)"'
```

9. [ ] The value is in no file. It searches the daemon's root, your settings folder, the scratch folder and the
   WebView's files. Expect `none`. If it prints a path, record the path (never the content) and stop.

```sh
grep -rlF 'collide-check-not-a-secret' "$HOME/Library/Application Support/Collide" "$HOME/.config/collide" \
  "$SCRATCH" "$HOME/Library/WebKit/collide-app" "$HOME/Library/Caches/collide-app" 2>/dev/null || echo none
```

10. [ ] Quit the app (Command-Q) and start it again with the same command as step 5 in terminal 2. The window opens on
    the board last picked: the throwaway one. Open Settings, "Secrets": the row `token` still has the badge "Set" and
    the button "Replace…" (the daemon reads the item's attributes only, so no keychain dialog should show; if one does,
    write its words under Record and choose "Allow", not "Always Allow").

11. [ ] Terminal 1 (terminal 2 holds the app). Delete the item and see it is gone. The second command must say the item
    could not be found, and the exit number must not be 0. The keychain may ask for your login password: it is the
    system's own dialog. Then in the window close and open Settings, "Secrets" (it should read "Not set": inferred from
    the code, not yet seen), and in the board menu choose "Remove from Collide…" for the throwaway board and confirm
    (its folder is not touched).

```sh
security delete-generic-password -s collide -a pack.chk.token
security find-generic-password -s collide -a pack.chk.token; echo "exit=$?"
```

**Open the Collide checkout as a board**

12. [ ] Put the checkout's path on the clipboard (terminal 1). In the board menu (top left), if the checkout's folder
    is already listed, pick it. Otherwise paste into "Folder path", press "Open folder", then "Open the board"
    (opening reads git and writes nothing in the folder). The Tasks page fills with the planning items. The checkout
    holds no `.collide/board.yaml`, so the built-in packs run and no trust window should appear; if one does, press
    Cancel and tell the coordinating agent.

```sh
printf %s "$CHECKOUT" | pbcopy
```

**The dogfood loop. Do steps 13 to 21 once for each run, three runs, one at a time.**

13. [ ] The coordinating agent names the item (an id such as `ts-0240`) and has committed it, and anything the item
    names, to the branch the checkout is on. This matters: the run's worktree is made from the last commit, so an
    item that is only a file in your working folder is not there for the agent. Check the checkout and the spend so
    far. Rule 1: the spend so far plus the "Stop at" amount is at most $10.00. Run 1: spend $0.00.

```sh
git -C "$CHECKOUT" status --short
git -C "$CHECKOUT" branch --show-current
git -C "$CHECKOUT" log --oneline -3
df -h "$HOME" | tail -1
```

14. [ ] Make the prompt and put it on the clipboard. The command asks for the id and finds the item's file; if no file
    is found, it prints an error and puts nothing on the clipboard. Expect the prompt printed back. (The
    coordinating agent may give you its own wording: then use that, and skip this step.)

```sh
printf 'Item id (like ts-0240): '; read ID
FILE="$(ls "$CHECKOUT"/.collide/planning/epics/*/tasks/"$ID"-*.md)" \
  && { printf 'Build the item in %s. Read it first, then every file it names.\n' "${FILE#"$CHECKOUT"/}"
       printf 'Do what its Goal and Success criteria say. Write each test before its code, and run only the tests\n'
       printf 'it names. Commit in small commits that each pass. Do not push. Do not run cargo unless the item\n'
       printf 'needs a Rust change. The repository is public: write no real name, path or email in any file.\n'
       printf 'End with a short report: what changed, the tests you ran, and anything left undone.\n'; } | pbcopy \
  && pbpaste
```

15. [ ] Start the run. In the window open the tab Queue and press "Open the Loop page" (the Tracks tab has the same
    button). Under "Repository" the Collide checkout must be the one chosen. Click in "What should the agent do?", paste
    (Command-V). Check "Stop at $": 2.50, or less if less than that is left of the $10.00. Press "Start". Write down the
    time. The box empties; "The run" shows your words, the badge "Working", "Step: build" and "Stops at $2.50". Stay on
    this page for the whole run: a permission request shows here and nowhere else (the Queue tab is a placeholder until
    Stage 9a). Then in terminal 1 find the run and its worktree. Expect a worktree line under `Application
    Support/Collide/workspaces/<run id>`, the branch `collide/<run id>`, and a free space figure that fell by little. If
    the Loop page shows a red refusal instead, read it: "no mapping" is step 3, "not on a branch" means a detached
    `HEAD`.

```sh
D="$HOME/Library/Application Support/Collide"
RUN="$(ls -t "$D/workspaces" | head -1)"; echo "$RUN"
git -C "$CHECKOUT" worktree list | grep "$RUN"
git -C "$CHECKOUT" branch --list "collide/$RUN"
df -h "$HOME" | tail -1
date '+%H:%M:%S'
```

16. [ ] Watch it, and answer permission requests. A card in "Needs you" titled like "Wants to run a command" names
    the tool, a reason and "What it would use" (or "input not available until approved"). It offers "Allow once" and
    "Deny"; there is no "always". Allow what is plainly the item's own work: its tests, `pnpm install`, git inside
    the worktree. Deny anything that reaches outside the worktree, pushes, deletes broadly or posts to the network,
    and note it; a denied request lets the agent carry on. Do not change files in the worktree or in the checkout
    while it works. The card says "Stops at $2.50" (or your amount). A run that reaches it stops itself: the card
    says "Stopped at its budget of $2.50. Its work is left for you to review or discard." A run you cannot judge is
    stopped with the command below. A stopped run still gets a review card, with "Send back" and "Discard" only. If a
    card says the disk is low, free space or stop the run.

```sh
coll stop "$RUN"
```

17. [ ] Review. When the run ends, the badge reads "Finished: done" and "Needs you" holds "The agent finished and its
    changes are ready to review". Under "What changed" pick each file and read its patch. Look for: only what the
    item asked, the tests it asked for, no real name, path or email in any file (the repository is public; the
    repository's commit hooks cannot see your private folder in a worktree, so they check nothing here), and no
    file outside the item's area. A commit "Commit what the agent left uncommitted", authored `Collide`, on top means
    the agent did not commit all of its work: note it. The card shows the run's cost ("Cost $0.84", or "Cost at least
    $0.84" when a turn reported none): add it to the spend. Then read the commits in terminal 1. `RUN` is the first
    run of this item; after a "Send back" the new run's id is in the card's Details, "Run". Only if the card shows no
    cost, the last command reads it from the record: the `total:` line ends `cost $<amount>`.

```sh
git -C "$CHECKOUT" log --oneline "HEAD..collide/$RUN"
git -C "$CHECKOUT" diff --stat "HEAD...collide/$RUN"
coll run --resume "$RUN" | grep -E '^(run |total:)'
```

18. [ ] Only if the work is not right. "Send back": type what should change in "What should change?" and press "Send
    back" (beside it: "The send-back stops at $2.50", from the "Stop at $" field; the notice "Sent back. The agent is
    working on it again." can pass unseen). It is a new run, in the same worktree and on the same branch; go on from
    step 16 with the new run's id. "Discard": press "Discard", then "Yes, delete this work". That deletes the worktree
    and the branch, drops the scratch task for good (it cannot be started again; type the prompt again for a new one)
    and leaves your checkout alone. Write down why under Record.

19. [ ] Accept. Press "Accept". The page says "Accepted. The work is merged into your checkout." and "Nothing is waiting
    on you." What it does (`host/src/file_run/accept.rs`):
    - It runs `git merge --no-edit collide/<run id>` in your checkout, so your git hooks run. When the checkout's
      branch has not moved since the run started, git fast-forwards: no merge commit, and the agent's commits (and
      Collide's own leftover commit, if any) are now on your branch. If the branch has moved, git makes a merge commit
      with git's own message. A `merge.ff` setting of yours can force a merge commit.
    - It then removes the worktree and deletes the branch, and moves the scratch task to done.
    - It refuses, and the card stays, when: the checkout is not on the branch the run started from (the red text
      names the branch: switch back, then press Accept again); a merge, rebase or cherry-pick is in progress in the
      checkout; the merge would conflict (the text names the files: "Send back" asking the agent to resolve it, or
      "Discard"); the run's worktree holds a change that is not committed; or git would overwrite a change of yours
      that is not committed (commit or move that file; a dirty checkout is fine when the files differ). A hook
      that refuses undoes the merge. Nothing is merged on a refusal.
    - Do not use `git reset`, `git stash` or `git switch` in the checkout to get past a refusal: tell the
      coordinating agent, which also edits and commits in this checkout.

20. [ ] Check the checkout. Expect: the agent's commits on top of the branch; `0` worktrees under the workspaces
    folder; no `collide/*` branch left from this run; and `git status` as it was in step 13.

```sh
git -C "$CHECKOUT" log --oneline --graph -6
git -C "$CHECKOUT" worktree list | grep -c "Application Support/Collide/workspaces"
git -C "$CHECKOUT" branch --list 'collide/*'
git -C "$CHECKOUT" status --short
```

21. [ ] Tell the coordinating agent, in this order, before or while you start the next run: the item id, the run id
    (and the id of each re-prompt run), the start and end times, the cost line, the short hash that this prints, and
    what was awkward. It runs the repo's gates and the public-repo checks on the merged commits; you need not wait
    for them to start the next run. It may commit a fix to the checkout meanwhile; the next accept then makes a merge
    commit. Fill that run's line under Record. You do not push.

```sh
git -C "$CHECKOUT" rev-parse --short HEAD
```

**After the three runs**

22. [ ] Write the friction list under Record (the template is there): each thing that was hard to find, slow, wrong
    or missing, with what you did, what you saw and what you expected. The coordinating agent files each as an item
    with the plan stage it belongs to. Known and already carried, still write them down if they bit you: no cost
    while a run works (only its cap); no run from a board card (Stage 9a); the Queue tab is a placeholder and permission
    requests show on the Loop page only; the Loop page follows the newest run; the "Sent back" notice can pass unseen.

23. [ ] Clean up, part 1: what the runs and the build left in files. Expect: the launchd `diff` shows at most the
    new label of the daemon from step 4 (one line each way); the `find` diff shows nothing new but the daemon's own
    folder if there was none before (read each path; never remove one that is also in `lib-before.txt`); the settings
    diff shows no more than the `ui_tools` block (leave it) and a rewrite of your own lines with strings
    double-quoted; no `chk` and no `budget_usd`. The `find` can take 10 to 100 s. Files the agent's follow-ups
    created are in the plan pack's private root: the last command lists files there changed in the last 3 days.

```sh
launchctl list | grep dev.collide.daemon | sort | diff - "$SCRATCH/launchd-before.txt"
find "$HOME/Library" -maxdepth 3 -iname '*collide*' 2>/dev/null | sort | diff - "$SCRATCH/lib-before.txt"
diff "$SCRATCH/config.before.yaml" "$HOME/.config/collide/config.yaml"
diff "$SCRATCH/models.before.yaml" "$HOME/.config/collide/models.yaml"
git -C "$CHECKOUT" worktree list | diff - "$SCRATCH/worktrees-before.txt"
git -C "$CHECKOUT" branch --list | diff - "$SCRATCH/branches-before.txt"
find "$HOME/Library/Application Support/Collide/pack-data" -path '*planning*' -type f -mtime -3 2>/dev/null
```

    The two `git` diffs must show only the lines for what you accepted: the branch list is longer or the same, and
    no worktree under `Application Support/Collide/workspaces` is left. A `collide/<run id>` branch or a worktree
    that is left belongs to a run you neither accepted nor discarded: open the Loop page, find it under "Also
    waiting" ("Open"), and accept or discard it. If the models diff shows a change you did not make, the mapping
    was edited meanwhile: tell the coordinating agent. If the first diff says `models.before.yaml: No such file`,
    the file is the one step 3 made: keep it, or delete it by hand if you do not want it. The follow-ups, if any:
    note each file's name under Record; do not edit it.

24. [ ] Clean up, part 2: Claude's per-path state, after the friction list is filed. List what is there:

```sh
ls -d "$HOME/.claude/projects/"*Collide-workspaces-run-* 2>/dev/null
```

    These hold the transcripts of the runs. They are small and harmless: leaving them is fine. To remove one, type
    its exact path by hand after `rm -r`; never use a pattern. The path entries in `~/.claude.json` are left alone.
    Nothing else of Claude's is touched by Collide.

25. [ ] What stays, by design, and how to remove each if you want it gone:
    - The board entry for the Collide checkout: you keep dogfooding with it. To remove: board menu, "Remove from
      Collide…" and confirm, or `coll board remove "$CHECKOUT"` (refused with a live run). It only hides the board:
      its scratch tasks, runs and views are kept, and opening the folder again brings it back.
    - The daemon and its launchd job: stop it with the commands in step 4 (quit the app first). It starts again the
      next time the app or the CLI needs it.
    - `~/Library/Application Support/Collide`: the store, the run records and the log. Do not delete it while the
      daemon runs. Deleting it removes every board entry, scratch task and run record: only when you are done with
      Collide for good.
    - The endpoint token, `models.yaml`, and the line in `trust.yaml` for the throwaway repository.

26. [ ] Remove the scratch folder by its exact path (it holds the throwaway repository and your "before" copies). The
    first command prints the path; read it before the second.

```sh
echo "$SCRATCH"
```

```sh
rm -r "$SCRATCH"
```

**Record** (copy it into any text file outside the checkout, so an accept never meets a changed file, fill it in, and
give it to the coordinating agent, who writes it into this item under Results)

```text
Dogfood on <date>. Cap $10.00. Build: <git short hash of the checkout when built>. Daemon restarted in step 4: <yes|no>.
claude version: <claude --version>. Builder model (`fast` in models.yaml): <name>.
Keychain (6-11): "Set" shown <yes|no>; item seen <yes|no> in the login keychain <yes|no>; value in a file <none|path>;
  "Set" after quit and reopen <yes|no>; deleted and gone <yes|no>; keychain dialog <none|its words>.
Board (12): the checkout was listed already <yes|no>; trust window <none|what it said>.
Run 1: item <id>. Start <time>, end <time>. Spend $<amount> (run ids <ids>). Permission requests <n>: allowed <a>,
  denied <d>. Result <accepted | discarded | sent back n times, then accepted>. Merge <fast-forward | merge commit>,
  short hash <hash>. Agent's commits <n>, Collide's leftover commit <yes|no>. Awkward: <what>.
Run 2: item <id>. Start <time>, end <time>. Spend $<amount> (run ids <ids>). Permission requests <n>: allowed <a>,
  denied <d>. Result <...>. Merge <...>, short hash <hash>. Agent's commits <n>, leftover commit <yes|no>.
  Awkward: <what>.
Run 3: <same line>.
Total spend $<sum> of $10.00. A run stopped at its budget: <none|which>. A run stopped by hand: <none|which>.
Clean up (23-26): worktrees left <0|list>; branches left <none|list>; files left <none|list>;
  Claude folders <left|removed>.
Errors: <any text the app or terminal 2 printed, as shown>.
Awkward overall: <what was hard to find, to read or to do>.
```

Friction list, one block for each point:

```text
Friction <n>: <a few words>
  Did: <what you did, in order>
  Saw: <what the app or the terminal showed, in its words>
  Expected: <what you thought would happen>
```

**Tests this check leans on** (none touches your home, launchd, the keychain or the network; keychain writes in them go
through `MemorySecretStore`):
- The thin loop: `host/tests/adapters/claude/quick_run.rs`, `accept.rs`, `reprompt.rs`, `discard.rs`;
  `host/tests/quick_sequence.rs`; `app/test/loop-page.test.ts`, `loop-view.test.tsx`; `app/browser/loop.spec.ts`
  (`ts-0078-ye` to `ts-0082-fp`).
- A run started elsewhere shows on the Loop page: `app/test/loop-page.test.ts` (`ts-0159-ra`).
- The secret rows: `app/browser/settings.spec.ts`; `host/tests/config_set.rs` (`ts-0193-gk`, `ts-0105-jv`).
- Board removal and the last pick: `app/test/board-remove.test.ts`, `app/test/board-last-opened.test.ts`
  (`ts-0222-gx`, `ts-0218-sc`).

**Not settled by the code, for you to record**
- Whether the card's cost and the record's `total:` line agree on a real run (both read `run.record`; only fakes
  were checked). Write both for run 1.
- The names Claude gives its per-path folders, and whether a run in a worktree under `Application Support` asks
  Claude's own trust question: the daemon's runs are not interactive, and `ts-0083-uf` ran one without it.
- Whether a quit with a live run leaves it going (the plan says so; try only if you want to).
- How long a run takes and what it costs: nothing here measured a real run on this repository.
