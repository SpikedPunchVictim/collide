---
id: ts-0214-rz
kind: task
status: done
title: "Owner check: the bundled app's keychain, window close and judgement"
owners: []
links:
  - { type: blocked-by, to: ts-0232-fj }
---

## Goal

The owner's short check of Stage 6b in the bundled app, recorded as owner judgement. It covers what only the bundled
app shows, the endpoint token and a throwaway key in the login keychain and the real window's close during an ask,
and the owner's judgement of the walkthrough `ts-0228-dw` recorded.

Owner's decision (2026-11-29): the walkthrough is split. The coordinating agent walks the asks, Undo, snapshots, the
Agents page, Rotate and an external client through in the dev app (`ts-0228-dw`); this check keeps the rest.

A build agent never runs it. It never runs `tauri build`, never starts the app or a daemon against the owner's data,
and never runs `claude` or `opencode`. It writes the command lines and a short checklist under `### Owner
checklist`, from the code and from the Built sections of `ts-0199-xz` to `ts-0213-as` and the record of
`ts-0228-dw`. The owner runs them and records the result here as owner judgement, with what was awkward.

## Success criteria

- The endpoint token is in the login keychain under Collide's service, and in no file. Owner-run.
- On the Agents page, a throwaway key put in the keychain is in no file; it is removed after. Owner-run.
- Close the window during an ask and read the error. Owner-run.
- The differences `ts-0228-dw` and `ts-0205-qh` recorded are each closed or carried. Owner-run.
- The check records the time, the errors and what was awkward (R5), and the spend, within the cap.
- A line records the date Stage 6b is judged done by the owner.

## Tests

None by a build agent: this check is the owner's. The checklist names the automated tests it relies on, from
`ts-0199-xz` to `ts-0212-km`.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 6b, Success Criteria (Owner walkthrough; the owner's walkthrough also lists what to
  record). R5. Part L.
- What the checklist covers. The build agent fills in the exact commands once `ts-0228-dw` is done.
  - **Set up.** The owner builds the bundled app (`tauri build`) from `<collide checkout>`. S6's fixture board copied
    to `<scratch board>`. Say which steps use the real `HOME` and the login keychain, and how to remove what they
    leave (the throwaway key, the endpoint token if wanted).
  - **Keychain.** The endpoint token under Collide's service; a throwaway key; that neither is in a file.
  - **Close.** Close the window during an ask; the error.
  - **Record.** The time, the errors, what was awkward, the spend, and the date.
- **Owner's choice, recommendation taken (2026-11-24): the bundled app.** The keychain and the window's close are
  real only there.
- **Spend and time.** One ask with haiku for the close, within the $0.50 cap of 2026-11-24; about 15 minutes
  (2026-11-29).
- Area: this item's own text. No code.
- The test rule, for anything automated this check leans on: no test touches the real home, real launchd, a real
  daemon, the keychain or the network. Each test that runs the `collide` binary clears the environment
  (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp root, as `host/tests/common/mod.rs` `TempRoot`
  does. Keychain writes in tests go through `MemorySecretStore`, never the login keychain. The owner's own run here
  uses the bundled app, the real `HOME` and the login keychain by choice, where the checklist says so.
- Stage 6b item (revision 26 scope, split 2026-11-24; split again 2026-11-29). Items of Stage 6b run one at a time,
  in id order.
- Nothing a build agent runs here starts a model. The owner's check does, within the cap.

### Owner checklist

You run this by hand, in the bundled app. A build agent ran nothing here: no `tauri build`, no app, no daemon, no
`collide`, no `claude`, no `security`. It is written from the code and from the Built sections of `ts-0199-xz` to
`ts-0213-as`, the record of `ts-0228-dw`, the results of `ts-0205-qh` and the fix items `ts-0229-ma` to `ts-0232-fj`.
Placeholders, in prose only (the commands use `$CHECKOUT`, set in step 1): `<collide checkout>` is this repository,
`<home>` is your real home folder (`$HOME` in the commands), `<scratch board>` is the copy of S6's fixture board made in
step 3. The cap is $0.50 and about 15 minutes. Two asks with haiku cost about $0.01 each. Tick each box and write the
result under Record.

**What uses your real `HOME`, and what it leaves.** This check differs from `ts-0197-uj` Part A and from the dev
looks: no `HOME` or `COLLIDE_DAEMON_ROOT` is overridden, because the login keychain and the real window's close are
real only this way. With `COLLIDE_DAEMON_ROOT` set, the app keeps secrets in memory and never reaches the keychain
(`secret_store_for_root` in `host/src/secret_store.rs`).
- The app starts, or joins, your real daemon: a launchd job `dev.collide.daemon*` (`DEFAULT_LABEL_PREFIX` in
  `host/src/launch.rs`) and the folder `<home>/Library/Application Support/Collide` (`DaemonPaths::for_home` in
  `host/src/daemon.rs`: the socket and token in `run/`, ask records in `asks/`, the log `daemon.log`). The daemon
  outlives the app. This check does not stop it.
- Your user settings file `<home>/.config/collide/config.yaml`. The daemon writes `ui_tools: port` into it at the
  first start, and `config.set` refuses a file that holds a comment (`has_comment` in `host/src/config_get.rs`), so
  the endpoint would not start. Step 2 checks that. Steps 8 and 11 add to the file; step 15 takes them out.
- The login keychain, service `collide` (`SERVICE` in `host/src/secret_store.rs`), a generic password for each item:
  the endpoint token, account `ui_tools.endpoint_token` (`ENDPOINT_TOKEN_ITEM` in `host/src/ui_tools.rs`), and the
  throwaway key, account `collide-check-throwaway-key` (made up for this check).
- The scratch board is registered in your Collide, and its saved view lands under
  `<home>/.config/collide/boards/<board id>/views/`. The WebView keeps its own files in `<home>/Library/WebKit`
  and `<home>/Library/Caches`, and a preferences file in `<home>/Library/Preferences`, all named for the binary
  (`collide-app`); they exist from earlier runs and are not removed here.
- `claude` reads your real `HOME` for its login, so the asks need no special setting here.

**Set up** (terminal 1, real `HOME`)

1. [ ] Build. `tauri.conf.json` has `bundle.active: false`, so `tauri build` makes no `.app`: it leaves the binary
   `<collide checkout>/target/debug/collide-app` (`--debug --no-bundle`, about 65 s warm; the page is `app/dist`, the
   production policy applies, and `ts-0197-uj` Step 1 ran it this way). The daemon must sit beside it, so the
   `cargo build` line is needed. A release build (drop `--debug`, add `--release` to the `cargo build`) lands in
   `target/release/` and has never been made here; it takes about 40 minutes and needs no other change below.

```sh
# From inside your Collide checkout. Later steps use $CHECKOUT, so keep this terminal open.
CHECKOUT="$(git rev-parse --show-toplevel)"; cd "$CHECKOUT"
pnpm install
pnpm build:packs
pnpm --filter @collide/app build
cargo build -p collide-host
pnpm --filter @collide/app exec tauri build --debug --no-bundle
ls target/debug/collide-app target/debug/collide target/debug/collide-daemon
```

   Expect: the three files listed, and `Built application at: ... target/debug/collide-app` from `tauri build`.

2. [ ] Make the scratch folder and the "before" records, and check your settings file and the keychain are as the
   steps need. `pwd -P` matters: a board is compared by real path. The folder is under `/tmp` so that an ask's shim
   socket path stays short (`MAX_SOCKET_PATH_BYTES`, 103).

```sh
echo "${COLLIDE_DAEMON_ROOT:-unset}"
SCRATCH="$(cd "$(mktemp -d /tmp/collide-check.XXXXXX)" && pwd -P)"; echo "$SCRATCH"
: > "$SCRATCH/empty"
cp "$HOME/.config/collide/config.yaml" "$SCRATCH/config.before.yaml" 2>/dev/null \
  || { echo "no user settings file yet"; : > "$SCRATCH/config.before.yaml"; }
grep -c '#' "$HOME/.config/collide/config.yaml" 2>/dev/null
launchctl list | grep dev.collide.daemon | sort > "$SCRATCH/launchd-before.txt"; cat "$SCRATCH/launchd-before.txt"
find "$HOME/Library" -maxdepth 3 -iname '*collide*' 2>/dev/null | sort > "$SCRATCH/lib-before.txt"
security find-generic-password -s collide -a ui_tools.endpoint_token > /dev/null 2>&1 \
  && echo "endpoint token: already in the keychain" || echo "endpoint token: not yet"
security find-generic-password -s collide -a collide-check-throwaway-key > /dev/null 2>&1 \
  && echo "THROWAWAY ALREADY THERE: stop" || echo "throwaway key: not there"
printf %s "$HOME/Library/Application Support/Collide/runs/ask-xxxxxxxx-99/ask/shim/s" | wc -c
```

   Expect: `unset` first (if not, run `unset COLLIDE_DAEMON_ROOT` in this terminal and in terminal 2). The `grep -c`
   prints `0`, or nothing when there is no file; a number above 0 means a comment: move the comment out of the file
   before going on, as the steps below write to it. `launchd-before.txt` lists any daemon already loaded: if a line
   shows, the app will join that daemon, which may be from an older build; write its line under Record. The
   endpoint-token line tells you whether step 16 may delete the token (only when it says "not yet" here). The last
   number must be 103 or less; if over, the daemon will not start an ask and the check cannot go on.

3. [ ] Copy S6's fixture board to `<scratch board>` and make it a git repository (a board must sit in a checkout,
   `checkout_of` in `host/src/boards.rs`). The `GIT_CONFIG_*` variables make git ignore your own git config. The last
   command must print `0`.

```sh
cp -R "$CHECKOUT/fixtures/larder-board" "$SCRATCH/board"
function ckgit {
  env GIT_CONFIG_GLOBAL="$SCRATCH/empty" GIT_CONFIG_SYSTEM="$SCRATCH/empty" git -C "$SCRATCH/board" "$@"
}
ckgit init -q -b main
ckgit add .
ckgit -c user.name=check -c user.email=check@example.invalid commit -q -m "larder board"
ckgit status --short | wc -l
```

4. [ ] Terminal 2, real `HOME`. Start the app, with `claude` and `node` on `PATH` as in your normal shell, and keep the
   terminal in view: the app's errors print there. A line starting `collide:` means something failed (the endpoint did
   not start, an ask could not be cancelled). When all is well it prints nothing. The window may open behind others:
   click the Dock icon. Widen it past 900 px, or the drawer lies over the board.

```sh
# Terminal 2 is a new shell: from inside your Collide checkout, set CHECKOUT again.
CHECKOUT="$(git rev-parse --show-toplevel)"
env -u COLLIDE_DAEMON_ROOT "$CHECKOUT/target/debug/collide-app"
```

5. [ ] Terminal 1. The daemon has written the port to your settings file, and nothing else of yours changed. Expect a
   `ui_tools:` block with a `port`; the rest as in `config.before.yaml` (empty when step 2 found no file).

```sh
cat "$HOME/.config/collide/config.yaml"
diff "$SCRATCH/config.before.yaml" "$HOME/.config/collide/config.yaml"
```

   In the window, open the board menu (top left), type the result of `echo "$SCRATCH/board"` in "Folder path", and
   press "Open folder". Then "Open the board". The Tasks page shows 12 cards in Ready and no epic card (`ts-0226-ec`).

**Keychain: the endpoint token** (Success criterion 1)

6. [ ] Make the token. It is made at first use, so open Settings, then the tab "Agents": the endpoint card under the
   agents shows the address and the token masked (its first 3 and last 4 characters). In terminal 1 see the item by
   its attributes only. The command has no `-w` and no `-g`, so it prints no value and asks for no password. Expect
   `"svce"<blob>="collide"` and `"acct"<blob>="ui_tools.endpoint_token"`. "Could not be found" means the token went
   elsewhere: record it.

```sh
security find-generic-password -s collide -a ui_tools.endpoint_token | grep -E '"(svce|acct)"'
```

7. [ ] The token is in no file. The command reads the token from the keychain into a shell variable, prints only its
   length (64 is right: 32 random bytes as hex, `random_token` in `host/src/ui_tools.rs`) and then, only when the
   length is 64, the names of files that hold it. If the length is not 64 nothing is searched: record it and stop.
   The keychain may ask to let `security` read the item: choose "Allow", not "Always Allow". The search covers the
   daemon's folder (socket, token file, store, asks, log), your settings folder, the scratch folder and the files the
   WebView and the app keep. Expect `none`.

```sh
T="$(security find-generic-password -s collide -a ui_tools.endpoint_token -w)"; echo "token length: ${#T}"
[ "${#T}" -eq 64 ] && { printf '%s\n' "$T" | grep -rlF -f /dev/stdin \
  "$HOME/Library/Application Support/Collide" "$HOME/.config/collide" "$SCRATCH" \
  "$HOME/Library/WebKit/collide-app" "$HOME/Library/Caches/collide-app" \
  "$HOME/Library/Preferences/collide-app.plist" 2>/dev/null || echo none; }
unset T
```

   If it prints a path, that file holds the token: record the path (never the content), and stop.

**Keychain: a throwaway key** (Success criterion 2)

The Agents page has no box for a key. An agent's key is a name in the entry's `secrets`
(`agents.<id>.secrets.<ENV>`) and a value in the keychain. The entry is a hand edit of the file (`kind` and `secrets`
are not written from the page, `ts-0210-mz`); the page shows the entry, its problems and its fields; the value goes in
with `collide config set --secret`. A missing item is a load problem that blocks every other settings write, so set
the key (step 9) right after step 8 and make no other settings write between them.

8. [ ] Add the throwaway entry to your settings file by hand: under `agents:` if the file has one, else append it.
   The entry holds only the item's name.

```sh
grep -n '^agents:' "$HOME/.config/collide/config.yaml" || echo "no agents key: append the whole block"
cat >> "$HOME/.config/collide/config.yaml" <<'YAML'
agents:
  collide-check-throwaway:
    kind: acp
    command: opencode
    args: [acp]
    secrets: { COLLIDE_CHECK_KEY: collide-check-throwaway-key }
YAML
```

   (Run the `cat >>` only when the `grep` found no `agents:` line; otherwise add the five lines under it by hand.)
   Close and open Settings, "Agents" again. The card `collide-check-throwaway` shows a red line: the keychain has no
   item `collide-check-throwaway-key`, and says to set it with `collide config set --secret
   agents.collide-check-throwaway.secrets.COLLIDE_CHECK_KEY`. Under Details, "Secrets" shows
   `{"COLLIDE_CHECK_KEY":"collide-check-throwaway-key"}`: the name, as set by "You".

9. [ ] Put the key in. The value is made up and read from standard input, so it is on no command line (`--secret`,
   `host/src/config_set_cli.rs`). The command goes to the same daemon as the app. It prints `agents.collide-check-
   throwaway.secrets.COLLIDE_CHECK_KEY = <secret, in the keychain>  (user)`. Reopen Settings, "Agents": the red line
   is gone.

```sh
printf %s 'collide-check-not-a-secret' | "$CHECKOUT/target/debug/collide" config set --secret \
  agents.collide-check-throwaway.secrets.COLLIDE_CHECK_KEY
```

10. [ ] See the item, and that the value is in no file. The first command prints attributes only: service `collide`,
    account `collide-check-throwaway-key`. The second names any file that holds the made-up value; expect `none`.

```sh
security find-generic-password -s collide -a collide-check-throwaway-key | grep -E '"(svce|acct)"'
grep -rlF 'collide-check-not-a-secret' "$HOME/Library/Application Support/Collide" "$HOME/.config/collide" \
  "$SCRATCH" "$HOME/Library/WebKit/collide-app" "$HOME/Library/Caches/collide-app" 2>/dev/null || echo none
```

**Asks and the differences** (budget, one full ask, Success criterion 4)

11. [ ] The Claude entry's budget, from the Agents page. On the card `claude-haiku`, open Details, put `0.05` in
    "Budget in dollars for one ask" and press Enter. The card reads "$0.05 an ask", set by "You". (The page writes
    it with `config.set`; it works now because the throwaway entry has no problem.)

12. [ ] One full ask. Open the Ask box (top right). It names `claude-haiku`; if it names another agent, pick
    `claude-haiku`. Type and press Ask:

```text
Can you show me tasks that can be grouped together, where code changes would affect similar files?
```

    Read the lens and the chip against the differences below. Expect: the first chip line is "N groups, M tasks; K
    not grouped" with no "show_groups:" and no mention of "dimmed"; "Close the lens" is a button; the chip's last line
    says "N files read" and/or "N searches", not "2 files read" for one glob and one grep; the epic is in no column,
    and "Not grouped" holds tasks only; if the agent's closing words were cut at 600 characters they end in "…".
    A lens chip offers "Save snapshot…", not "Save as a view…"; the filter bar's "Save as a view…" stays greyed until
    a filter is set. So ask once more, for a view: "Show only the tasks about reminders and expiry dates." Its chip's
    first line starts "set_view:" and it offers "Save as a view…". Save it: Undo is still offered, and pressing it
    puts the Tasks page back while the view stays in the view menu (a file under the board's `views/` folder). Then on
    the Agents tab, the card `claude-haiku` shows the asks under last use and this week's spend.

**Close** (Success criterion 3)

13. [ ] Close the window during an ask. Open the Ask box and ask the same request again. When its first tool line
    shows (a few seconds), close the window with Command-W or the red button; do not use Command-Q. Then watch
    terminal 2. Record: whether the app quit or stayed in the Dock, and any line starting `collide:`. Expect no such
    line: `Shell::window_gone` (`app/src-tauri/src/shell.rs`) sends `ask.cancel` for each live ask, and a line
    `collide: could not cancel the ask <id>: <the daemon's words>` prints only when that failed.

    Read the error. The window's own text is `cancelled: the window was closed or reloaded`
    (`app/src/ask/model.ts`, `ask/window_closing`, set by the page's `pagehide` in `app/src/ask/useAsk.ts`). It is set
    in a page that is going away, so on a real close nothing is left on screen to read it; `ts-0228-dw` met the same
    after `drive.quit`. Record whether you saw anything. The daemon's record of the ask is what remains. Wait 10
    seconds, then in terminal 1:

```sh
ASKS="$HOME/Library/Application Support/Collide/asks"
LAST="$ASKS/$(ls -t "$ASKS" | head -1)"; echo "$LAST"
grep -E '"(agent|duration_ms|type|amount|quality)"' "$LAST/record.json"
ps -ax -o pid=,command= | grep -F -e '--restricted' | grep -F -e '--model haiku' | grep -v grep | wc -l
```

    Expect: `"agent": "claude-haiku"`, an `outcome` whose `"type"` is `cancelled`, and `0` live asks (the ask's child
    ended; `ts-0228-dw` saw it end 5.2 s after a quit). If the record is missing or says `lost`, or the count is not
    0, record it. Then start the app again as in step 4. Open the board: the page loads, no ask is running, and the
    box is empty.

**Differences from the walkthroughs**

14. [ ] Each difference `ts-0205-qh` and `ts-0228-dw` recorded is closed or carried. Closed means a later item fixed
    it and its tests pass (step 12 looked at the ones the window shows). Tick each line you agree with.

    `ts-0205-qh`, the owner's look (numbers as in its Results):
    1. [ ] The epic was a card in Ready, in "Not grouped" and in the count of 13. Closed by `ts-0226-ec`
       (`field/load.ts`, `listAll`: an epic is left out of the tasks once).
    2. [ ] The lens chip's first line. Closed by `ts-0227-ch` (`applyShowGroups` in `app/src/ui/reducer.ts`).
    3. [ ] "Close the lens" read as text. Closed by `ts-0227-ch` (`AskChip.tsx`, the outline button).
    4. [ ] Save as a view ended Undo. Closed by `ts-0227-ch` (`saveView` takes `{ select: false }`).
    5. [ ] The Try examples are fixed text. Carried as it is: it matches the mock's note 47, and `ts-0227-ch` records
       that it stays.
    6. [ ] A finished ask's record had no token counts. Closed in commit 930d058 (the record keeps the turn's usage);
       `ts-0227-ch` names it.
    7. [ ] The agent's closing words were cut with no mark. Closed by `ts-0227-ch` (`closingWords` in
       `app/src/ask/model.ts`, "…").

    `ts-0228-dw`, the agent's walkthrough:
    8. [ ] `look --agent real` gave no `USER`; `look stop` after `drive quit` left the daemon; the look never picked
       its board. Closed in commit c5f310e (dev tool).
    9. [ ] opencode titled the session with its hosted small model. Closed by `ts-0229-ma` (`opencode_config` in
       `host/src/adapters/acp/ask.rs` sets `small_model` to the entry's model). No live recheck was made (it needs the
       owner's OK for the local model again). Carried: opencode's own log keeps the ask token in plain text; the token
       dies with the ask, and the module docs say so.
    10. [ ] The body query for 12 tasks timed out. Closed by `ts-0230-yq` (`task.bodies`, one board read; the plan
       pack reuses a scan). Carried, with no item yet: the drawer's own `task.get` takes about 650 ms in a debug
       build (it loads the board's line three times); `ts-0230-yq` proposes "The drawer's `task.get` loads the
       board's line once".
    11. [ ] The chip's "2 files read" for a glob and a grep; the Ask box kept the earlier request; Claude 2.1.332
       outside the tested range; a Test said "Did not reach Collide's endpoint" for an agent that called no tool.
       Closed by `ts-0231-gg` (`readsWords`, `askExample`, `TESTED.through`, `resultRows`).
    12. [ ] A drive edit of a blur field was not saved; the first drive call after idle timed out. Closed by
       `ts-0232-fj` (the blur on a focus move; one retry of a read in `Drive::page`).
    13. [ ] The window's Close could not be run by the drive. Not a defect: it is step 13 here.
    14. [ ] `look` cannot start the app again on an existing root. Carried: no item; it is a dev tool, and a reload
       stands in.
    15. [ ] Neither local model called a tool under opencode's prompt. Not Collide's: the ACP path held (MCP
       connected with 5 tools, the probe found it confined). No item.

**Clean up** (each command removes only what this check added)

15. [ ] Remove the throwaway entry first, from the Agents page: on the card `collide-check-throwaway` press "Remove…"
    and confirm. Do this before deleting the keychain item: while the entry names a missing item the settings have a
    problem, and the page refuses writes. Then clear the budget: on `claude-haiku` Details, empty the Budget box and
    press Enter (the card reads "None" again). Then delete the throwaway item and see it is gone: the second command
    must say the item could not be found and exit non-zero.

```sh
security delete-generic-password -s collide -a collide-check-throwaway-key
security find-generic-password -s collide -a collide-check-throwaway-key; echo "exit=$?"
diff "$SCRATCH/config.before.yaml" "$HOME/.config/collide/config.yaml"
```

    The `diff` shows what the app wrote since step 5: the `ui_tools` block and a rewrite of your own lines with every
    string double-quoted (`core/src/yaml_out.rs`). It must show no `collide-check-throwaway` and no `budget_usd`.
    Leave `ui_tools: port`: the daemon needs it.

16. [ ] The endpoint token. Leave it if it was already there (step 2) or if you keep using Collide: it is yours. If
    step 2 said "not yet" and you want it gone, delete it, and the app makes a new one at its next use:

```sh
security delete-generic-password -s collide -a ui_tools.endpoint_token
```

17. [ ] The scratch board. In the app's board menu choose "Remove from Collide…" for the scratch board and confirm
    (`ts-0222-gx`: the folder is not touched, and its saved view is kept in your files, which step 18 removes). The
    window moves to your last board or to the first-run page. Then quit with Command-Q. Only if the app was already
    closed, the CLI does the same (after the menu it prints "no board is named or kept in", which is expected):

```sh
"$CHECKOUT/target/debug/collide" board remove "$SCRATCH/board"
```

18. [ ] See what is left, then remove the scratch folder by its exact path. A line starting `<` or `>` in the two
    diffs is new since step 2; read each path before you act, and remove a new path only by its exact name, never one
    that is also in `lib-before.txt`. The scratch board's own folder under `boards/` holds only what this check
    saved (its `views/` file): find the one whose `views/` holds your saved view, read its name, and remove that
    folder by exact path, typed by hand, with `rm -r`. Leave every other folder there.

```sh
launchctl list | grep dev.collide.daemon | sort | diff - "$SCRATCH/launchd-before.txt"
find "$HOME/Library" -maxdepth 3 -iname '*collide*' 2>/dev/null | sort | diff - "$SCRATCH/lib-before.txt"
ls "$HOME/.config/collide/boards"
git -C "$CHECKOUT" status --short
echo "$SCRATCH"
case "$SCRATCH" in
  /private/tmp/collide-check.*|/tmp/collide-check.*) rm -rf "$SCRATCH" ;;
  *) echo "not the check folder" ;;
esac
```

    The launchd `diff` shows a new line only when no daemon was loaded before: it is the daemon the app started, and
    it outlives the app by design. Leave it, or boot it out yourself; this check does not. `git status` must print
    nothing: the build left only ignored files.

**Record** (write under this item as owner judgement)

```text
Check on <date>. It took <minutes> from step 4 to step 13. Spend $<sum of the asks' records> of $0.50.
claude version: <claude --version>. A daemon already loaded before step 4: <yes, line | no>.
Set up (1-5): <ok | what failed>. Endpoint token (6-7): item seen <yes|no>; length 64 <yes|no>; in a file <none|path>.
Throwaway key (8-10): red line before <yes|no>; gone after <yes|no>; item seen <yes|no>; value in a file <none|path>.
Ask (11-12): chip, button, Undo after Save as a view, "files read"/"searches" words, cut mark: <as expected | what not>.
Close (13): app quit or stayed <which>; terminal 2 lines <none | text>; anything seen in the window <none | text>;
  record outcome <cancelled | other>; live asks after <0 | n>; cost in the record <amount | not reported>.
Differences (14): each of 1-15 <agreed | disagree: why>.
Clean up (15-18): key deleted <yes>; entry removed <yes>; budget cleared <yes>; token <kept | deleted>; board
  removed <yes>; scratch folder removed <yes>; anything left <none | list>.
Awkward: <what was hard to read, to find or to do>.
Errors: <any error text, as the app showed it>.
Stage 6b judged done by the owner on: <date> | not yet, because <reason>.
```

**Tests this check leans on** (none touches your home, launchd, the keychain or the network; keychain writes in them
go through `MemorySecretStore`):
- `ts-0199-xz`, the listener and the token: `app/src-tauri/tests/endpoint.rs`, `host/tests/ui_tools.rs`,
  `host/tests/config_set.rs`.
- `ts-0200-gs`, the ask line: `host/tests/adapters/claude/ask.rs`. `ts-0201-us`, the ask path:
  `host/tests/adapters/claude/ask_run.rs`, `app/src-tauri/tests/ask.rs`, `app/src-tauri/tests/rpc.rs`.
- `ts-0202-ab`, the tools and the manifest: `app/test/ui-tools-agent.test.ts`, `ui-tools-window.test.ts`,
  `ui-tools-manifest.test.ts`; `app/src-tauri/tests/manifest.rs`; `app/browser/bridge-tools.spec.ts`.
- `ts-0203-xn`, the box and the chip: `app/test/ask-model.test.ts`, `ask-controller.test.ts`, `ask-chip.test.ts`,
  `ask-ui.test.tsx`; `app/browser/fake-ask.spec.ts`, `bridge-ask.spec.ts`. `ts-0204-ea`, the lens and snapshots:
  `host/tests/snapshot_files.rs`; `app/test/ui-lens.test.ts`, `field-lens.test.tsx`; `app/browser/fake-lens.spec.ts`.
- `ts-0206-nf`, describe: `app/test/describe-box.test.tsx`, `app/browser/bridge-describe.spec.ts`. `ts-0207-en`,
  `query` at scale: `app/test/ui-tools-query-scale.test.ts`.
- `ts-0208-dx`, the ACP ask: `host/tests/adapters/acp/ask_profile.rs`, `ask_permission.rs`;
  `host/tests/adapters/claude/ask_run/acp.rs`; `host/tests/listeners.rs`. `ts-0209-kb`, Test this agent:
  `host/tests/adapters/claude/ask_run/test_agent.rs`, `core/tests/ask_protocol.rs`.
- `ts-0210-mz`, the Agents page: `app/test/agents-model.test.ts`, `agents-controller.test.ts`, `agents-page.test.tsx`;
  `host/tests/ask_usage.rs`, `host/tests/config_agents_write.rs`; `app/browser/fake-agents.spec.ts`,
  `bridge-agents.spec.ts`. `ts-0211-xg`, the endpoint card: `app/test/endpoint-card.test.tsx`,
  `endpoint-controller.test.ts`, `endpoint-snippets.test.ts`; `app/browser/bridge-endpoint.spec.ts`.
- `ts-0212-km` and `ts-0213-as`, the opt-in real-agent tests: `app/browser/real-agent.spec.ts`,
  `app/browser/real-flow.spec.ts`; `ts-0213-as` ran them on 2026-11-29 (4 of 4, $0.03).
- The fix items: `host/tests/adapters/acp/ask_profile.rs` (`ts-0229-ma`), `packs/plan/test/get-reuse.test.ts` and
  `host/tests/daemon_plan_task_bodies.rs` (`ts-0230-yq`), `app/test/ask-chip.test.ts` (`ts-0231-gg`),
  `app/src-tauri/tests/drive.rs` and `app/browser/drive.spec.ts` (`ts-0232-fj`), `app/test/field-epic.test.tsx`
  (`ts-0226-ec`), `app/test/ask-chip-lens.test.tsx` (`ts-0227-ch`).

### Results, 2026-11-29

The owner's check on the debug `--no-bundle` binary, read from the owner's notes and the two ask records. Step 12 as
first written asked for "Save as a view…" on a lens chip, which offers "Save snapshot…" only; differences 3 and 4
were then checked by the coordinating agent in the dev app the same evening (`pnpm look start --app --agent real`,
one view ask and one lens ask, $0.006 from `ts-0228-dw`'s cap).

```text
Check on 2026-11-29. It took about 87 minutes from step 4 to step 13 (the endpoint token at 18:16, the cancelled
ask at 19:43), with two stops on checklist faults. Spend $0.0076 of $0.50: the ask $0.00759692 (reported); the
cancelled ask not reported (2.9 s).
claude version: 2.1.332. A daemon already loaded before step 4: no (step 18's diff shows the one the app started).
Set up (1-5): ok after two checklist fixes. Step 3's placeholder for the checkout was read by zsh as a redirect
  (fixed in 08b0b66, `$CHECKOUT`); step 5's diff had no before copy when there was no settings file (39a7423).
Endpoint token (6-7): item seen yes; length 64 yes; in a file none.
Throwaway key (8-10): red line before yes ("the keychain has no item `collide-check-throwaway-key`"); gone after
  yes; item seen yes; value in a file none.
Ask (11-12): budget "$0.05 an ask" set. Lens "4 groups, 12 tasks; 0 not grouped" in 18.5 s. The agent's first
  `query` was refused ("name at most 20 in filter.ids", the limit of ts-0230-yq) and it recovered. Every file and
  symbol the lens named is in the fixture (checked by the coordinating agent). Closing words end in "…".
  Save as a view: not on a lens chip (step 12 fixed). In the dev app a view ask's chip offers it; after saving,
  Undo stays and puts the Tasks page back to 12 tasks, and the view stays in the view menu with its `views/` file.
  "Close the lens" is an outline button.
Close (13): the app quit and is not in the Dock; terminal 2 lines none; anything seen in the window none (it
  closed); record outcome cancelled, quality partial; live asks after 0 (daemon log: 1 signalled, 0 killed, 0 left
  alive); cost in the record not reported.
Differences (14): not ticked by the owner (the app was closed by then). 1, 2, 6 and 7 seen closed in the owner's
  output; 3 and 4 closed in the dev app; the rest stand on their items and tests.
Clean up (15-18): key deleted yes (exit 44 after); entry removed and budget cleared yes (neither left in the file);
  token deleted; board removed yes, by the app's menu (the CLI after it found none, as expected; step 17 now says so);
  scratch folder removed yes. Left: the daemon the app started (by design); Claude's own cache folder for the scratch
  path under `~/Library/Caches/claude-cli-nodejs/`. Six stale board entries from earlier checks were removed by the
  owner.
Awkward: getting used to how Collide works under the hood; to improve in the UI over iteration rounds after use.
  The Tasks page's "Try" row takes a lot of height (ts-0233-tq). The chip shows the agent's words as raw markdown
  (ts-0234-md).
Errors: none from the app.
Stage 6b judged done by the owner on: 2026-11-29, once the faults found here are fixed (ts-0233-tq, ts-0234-md;
  the checklist's own faults are fixed in this item).
```

## Built

Text only, in this item; no code, no test and no other file changed. It wrote the owner's checklist above: 18 numbered
steps in five parts (set up, the endpoint token, a throwaway key, the asks and the differences, close), a clean-up
that removes only what the check added, a Record template with the Stage 6b date line, and the tests it leans on.
What the code gave it:
- The keychain: service `collide` (`SERVICE`, `host/src/secret_store.rs`); the endpoint token is account
  `ui_tools.endpoint_token` (`ENDPOINT_TOKEN_ITEM`, `host/src/ui_tools.rs`), 32 random bytes as hex (`random_token`).
  With `COLLIDE_DAEMON_ROOT` set the app uses memory, not the keychain (`secret_store_for_root`), so the check sets no
  override.
- The throwaway key: the Agents page has no box for a key (`kind` and `secrets` are a hand edit,
  `EDITABLE_AGENT_FIELDS` in `host/src/config_get.rs`; the Secrets tab lists only pack secrets). The checklist hand-adds
  an ACP entry whose `secrets` name an item, reads the page's "keychain has no item" line (`check_agent_environment`,
  `host/src/agent_checks.rs`), sets the value with `collide config set --secret` (`set_secret` in
  `host/src/config_get.rs`) and reads the line gone.
- The window close: `Shell::window_gone` (`app/src-tauri/src/shell.rs`) sends `ask.cancel`; the window's text is
  `cancelled: the window was closed or reloaded` (`app/src/ask/model.ts`), set by `pagehide` (`app/src/ask/useAsk.ts`)
  in a page that is closing, so the real evidence is the ask record (`record_of`, `host/src/ask_runner.rs`) under
  `<home>/Library/Application Support/Collide/asks/`, with `outcome.end.type` `cancelled`.
- The build: `bundle.active` is false (`app/src-tauri/tauri.conf.json`), so `tauri build` makes no `.app`; the app is
  `target/debug/collide-app` (`--debug --no-bundle`, as `ts-0197-uj` Step 1), with `collide-daemon` beside it.
- The fixture board: `fixtures/larder-board`, as `ts-0205-qh` and `ts-0212-km` use it.
- The differences: from the Results of `ts-0205-qh` and the Run of `ts-0228-dw`, closed by `ts-0226-ec`, `ts-0227-ch`,
  commits 930d058 and c5f310e, and `ts-0229-ma` to `ts-0232-fj`; carried: the Try examples, opencode's log keeping the
  ask token, the drawer's `task.get` time, `look` on an existing root.

Sources read: the Built or record sections of `ts-0199-xz` to `ts-0213-as`, `ts-0228-dw`, `ts-0205-qh`, `ts-0226-ec`,
`ts-0227-ch`, `ts-0229-ma` to `ts-0232-fj`, `ts-0197-uj` (Part B, its real-`HOME` steps) and `ts-0105-jv` (the secret
steps); IMPLEMENTATION_PLAN.md Stage 6b; the code named above.

Not settled by the code, left for the owner to record: whether the app quits or stays in the Dock when its window
closes; whether a daemon already loaded for the real `HOME` is this build's. App Nap is settled: measured after
`ts-0232-fj`, with no timeout after 2, 5 and 10 idle minutes (IMPLEMENTATION_PLAN.md Stage 6b, revision 35).
