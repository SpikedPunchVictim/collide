---
id: ts-0205-qh
kind: task
status: done
title: "Owner look: an ask drawing a chip and a lens on the Tasks page"
owners: []
links:
  - { type: blocked-by, to: ts-0204-ea }
  - { type: blocked-by, to: ts-0225-sz }
---

## Goal

The owner looks at the ask box, the chip and the lens in the dev app, beside the board mock, before the rest of
Stage 6b builds on them. One real ask with Claude Code haiku draws a lens on S6's fixture board, so the owner sees
the real path once, early. A difference found here costs one fix item now.

A build agent never runs it. It never starts the app or a daemon against the owner's data, and never runs `claude`.
Once `ts-0204-ea` is done, it writes the command lines and a short checklist under `### Owner checklist`, from the
code and from the Built sections of `ts-0199-xz` to `ts-0204-ea`. The owner runs them and records the result here
as owner judgement, with what was awkward.

## Success criteria

- The ask box, its lines, the chip, Undo and a failure match notes 47, 49, 50, 52 and 53. Owner-run, in the dev app.
- The Tasks request of 0.11, asked once on S6's fixture board with the real Claude Code haiku, draws a lens whose
  columns, reasons and "Not grouped" match note 48. The owner reads the reasons of two groups against the code.
  Owner-run.
- One filter request draws a chip whose chips and CEL show in the filter bar. Owner-run.
- Save snapshot, then Snapshots, opens the same lens. Owner-run.
- The time to the first line and to the chip, the cost and the input tokens of the real ask are recorded.
- Each difference is a numbered note, and becomes a fix item or a change to the mock. A line records the date.

## Tests

None by a build agent: this check is the owner's. The checklist names the automated tests it relies on:

- `ts-0199-xz`: the listener and the token; `ts-0200-gs`: the ask line;
- `ts-0201-us`: the ask path over fake Claude; `ts-0202-ab`: the tools and the manifest;
- `ts-0203-xn`: the ask box and the chip; `ts-0204-ea`: the lens and snapshots.

## Notes

- IMPLEMENTATION_PLAN.md:
  - Stage 6b: The ask box; The Tasks page's tools; Success Criteria (the owner walkthrough, first half). Part L.
  - The board mock, notes 47 to 53. S6's record, Live runs (the request and its intended groups).
- What the checklist covers. The build agent fills in the exact commands once the earlier items are built.
  - **Set up.** Build the CLI, the daemon and the dev app from `<collide checkout>` (`pnpm tauri dev`, not a bundled
    build). Open S6's fixture board (`fixtures/`, from `ts-0202-ab`) copied to a scratch folder. Use a temp
    `COLLIDE_DAEMON_ROOT`. Say that `claude` reads the real `HOME` for its login.
  - **Ask.** The Tasks request; the lines; the lens; two groups against the code; Undo; Save snapshot; Snapshots.
  - **Filter.** One request that `set_view` answers; the chips; Advanced; Save as View.
  - **Failure.** Cancel during an ask; close the box during a second ask and see the dot.
  - **Record.** The notes, the times, the cost, the input tokens, what was awkward, and the date.
- **Owner's choice, recommendation taken (2026-11-24): the midway look, with one real ask.** Recommend this item: the
  ask box, the chip and the lens are what the rest of 6b builds on, and the owner designs by looking. Alternative: no
  midway look, the differences waiting for `ts-0214-rz`; or a look over fake agents only, at $0.
- **Owner's choice, recommendation taken (2026-11-24): spend cap $0.25, time 30 minutes.** S6's lens asks cost under
  $0.01 each. The ask line carries `--max-budget-usd` only if the entry sets one, so the owner sets a budget of $0.05 on
  the Claude entry for this look.
- Area: this item's own text. No code.
- The test rule, for anything automated this check leans on: no test touches the real home, real launchd, a real
  daemon, the keychain or the network. Each test that runs the `collide` binary clears the environment
  (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp root, as `host/tests/common/mod.rs` `TempRoot`
  does. Keychain writes go through `MemorySecretStore`, never the login keychain. The owner's own look uses the dev
  app and a scratch board by choice, where the checklist says so.
- Stage 6b item (revision 26 scope, split 2026-11-24). Items of Stage 6b run one at a time, in id order, because they
  share `app/`, `core`, `host` and the generated files. The next item waits for this look.
- Nothing a build agent runs here starts a model. The owner's one ask does, within the cap.
- Owner decisions (2026-11-24): the owner took the recommendations at the split.

### Owner checklist

You run this by hand. A build agent ran nothing here: no app, daemon, `collide` or `claude`. Placeholders:
`<collide checkout>` is this repository. `$LOOK` is a folder made for this look with `mktemp -d /tmp/look.XXXXXX`. The
cap is $0.25 and 30 minutes. The plan below makes five asks, about $0.005 each (S6: $0.0005 to $0.0082). Tick each box
and write the result under Record.

**Where each thing is, from the code.**
- Settings. The daemon reads `$HOME/.config/collide/config.yaml`, and for one board
  `$HOME/.config/collide/boards/<board id>/config.yaml` (`user_config_dir`, `read_user_files`, in
  `host/src/settings_files.rs`). Only `HOME` moves them. The daemon's `HOME` is the app's (`daemon_access` in
  `app/src-tauri/src/lib.rs`; `FORWARDED_ENV` in `host/src/launch.rs`). So the app runs with a temp `HOME`, and the
  settings file, the board's views and its snapshots (`boards/<board id>/snapshots/<name>.json`, `snapshots_dir` in
  `host/src/snapshots.rs`) all land under `$LOOK/home`. Your own `~/.config/collide` is not read or written.
- The daemon writes `ui_tools.port` into that settings file on the first start (`config.set`, `ConfigService`). It
  refuses a file that holds a comment (`has_comment` in `host/src/config_get.rs`), and then the endpoint does not
  start and no ask can work. The file below has no comment. Keep it so.
- The daemon's files. `COLLIDE_DAEMON_ROOT` moves the socket, token, store, runs, log and asks
  (`DaemonPaths::under` in `host/src/daemon.rs`). Under it no launchd job loads and secrets stay in memory, not in
  the keychain (`secret_store_for_root` in `host/src/secret_store.rs`).
- Claude's login. `claude` reads `HOME` for its login; under an empty `HOME`, `claude auth status` said
  `loggedIn: false` (`ts-0185-ge`). The ask child's environment is built from nothing: the daemon's captured
  login-shell environment (`base_env.rs`: so the temp `HOME` and the `PATH` of the fake shell below), minus every
  `CLAUDE*` variable (`env_strip`), then the entry's own `env` on top (`for_child` in `host/src/base_env.rs`,
  `layered_env` in `host/src/file_run.rs`, used by `host/src/ask_runner.rs`); the shim then runs it with `env_clear`
  and only that (`host/src/shim.rs`). So a temp `HOME` for the whole app would break the login. This look keeps the
  temp `HOME` for the app and daemon, and gives the Claude entry `env: HOME: <your real home>`, so only `claude` sees
  the real one.
- The entry. The built-in entry `claude-haiku` (`builtin_agents` in `core/src/settings.rs`) is Claude Code, model
  `haiku`, `config: none`, `read: <board root>`. `ask.agent` names the entry the box uses and defaults to it. The
  user's file changes it field by field (`agent_layers` in `core/src/agent_layers.rs`). `budget_usd` on the entry makes
  the line carry `--max-budget-usd` (`ask_launch_spec` in `host/src/adapters/claude/ask.rs`).
- The record. `<COLLIDE_DAEMON_ROOT>/data/asks/<ask id>/record.json` is written when the ask ends
  (`record_of` in `host/src/ask_runner.rs`). It holds `argv`, `started_ms`, `ended_ms`, `duration_ms`, `tool_calls`
  (each with `tool` and `at_ns`) and `usage` (`input`, `cache_read`, `cache_write`, `output`, `cost.amount`,
  `quality`). `usage.input` is Claude's `input_tokens` alone, without the cache. S6's "input tokens" included the
  cache reads and writes, so add the three.

**Set up**

1. [ ] Terminal 1, real `HOME`. Build, and check `claude` is on your `PATH`. The page is `app/dist`
   (`tauri.conf.json` has no `devUrl`), so rebuild it after any change.

```sh
cd <collide checkout>
pnpm install
pnpm build:packs
pnpm --filter @collide/app build
cargo build -p collide-host
command -v claude && claude --version
```

2. [ ] Same terminal. Make `$LOOK`, the env file, and the fake login shell. The daemon runs `$SHELL -l -i -c <script>`
   to read its environment, so the script's fourth argument is that text. `$LOOK` is under `/tmp`: an ask's
   shim socket is `<daemon root>/data/runs/<ask id>/ask/shim/s`, and under macOS's own temp folder that is over the
   103-byte limit (`MAX_SOCKET_PATH_BYTES`). The last number must be 103 or less. `pwd -P` matters: the board compares
   real paths.

```sh
LOOK="$(cd "$(mktemp -d /tmp/look.XXXXXX)" && pwd -P)"; echo "$LOOK"
mkdir -p "$LOOK/home/.config/collide"
: > "$LOOK/empty"
printf '#!/bin/sh\nexport PATH="%s"\neval "$4"\n' "$PATH" > "$LOOK/shell"
chmod +x "$LOOK/shell"
cat > "$LOOK/env.sh" <<EOF
export LOOK="$LOOK"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export HOME="$LOOK/home"
export COLLIDE_DAEMON_ROOT="$LOOK/d"
export SHELL="$LOOK/shell"
EOF
printf %s "$LOOK/d/data/runs/ask-xxxxxxxx-99/ask/shim/s" | wc -c
```

3. [ ] Same terminal (`$HOME` is still your real home here). Write the settings file: the Claude entry with a budget of
   $0.05 and your real `HOME` for `claude`. No comment lines.

```sh
cat > "$LOOK/home/.config/collide/config.yaml" <<EOF
ask:
  agent: claude-haiku
agents:
  claude-haiku:
    budget_usd: 0.05
    env:
      HOME: "$HOME"
EOF
```

4. [ ] Same terminal. Copy S6's fixture board and make it a git repository (a board must be in a checkout,
   `checkout_of` in `host/src/boards.rs`). The two `GIT_CONFIG_*` variables make git ignore your own git config, as
   the tests do. The last command must print 0. The helper is `lookgit`, defined with `function`, because a
   shell may alias a short name such as `g`.

```sh
cp -R <collide checkout>/fixtures/larder-board "$LOOK/larder"
function lookgit { env GIT_CONFIG_GLOBAL="$LOOK/empty" GIT_CONFIG_SYSTEM="$LOOK/empty" git -C "$LOOK/larder" "$@"; }
lookgit init -q -b main
lookgit add .
lookgit -c user.name=look -c user.email=look@example.invalid commit -q -m "larder board"
lookgit status --short | wc -l
```

5. [ ] Terminal 2. Start the dev app. The first build takes minutes. Watch this terminal for a line that starts
   `collide:`: it means the endpoint did not start (`app/src-tauri/src/lib.rs`). If one shows, stop, and record it.

```sh
. "$LOOK/env.sh"
cd <collide checkout>/app
pnpm tauri dev
```

6. [ ] Terminal 1. The daemon has added the port to your temp settings file, and the entry you wrote is still there.

```sh
cat "$LOOK/home/.config/collide/config.yaml"
```

   Expect `ask`, `agents` as written, and a `ui_tools:` block with a `port`. If `agents` is gone, record it and stop.

7. [ ] In the window the Tasks page says no board is open. Open the board menu (top left, "Board and code line"), type
   the result of `echo "$LOOK/larder"` in "Folder path", and press "Open folder". The Tasks page shows 12 cards in
   Ready, one epic. Open `<collide checkout>/docs/mockups/board.html` in a browser beside it: press "Mock", then "Show
   design notes".

**Ask** (notes 47 to 50)

8. [ ] Open the box (Ask, top right). Compare with note 47: it names `claude-haiku`, says what it can do ("can read and
   search this board's folder; cannot write or run commands"), says each ask starts fresh, and offers examples. Check
   the "Try" list against the mock's.

9. [ ] The Tasks request of 0.11. Type it in the box, press Ask, and start a stopwatch:

```text
Can you show me tasks that can be grouped together, where code changes would affect similar files?
```

   Watch the lines, each with its seconds (note 47): `query tasks`, then the agent's own Glob, Grep or Read lines
   (S6 saw Glob and Grep), then a bold `show_groups: N groups, M tasks`. The button says "Asking…". When the lens
   draws, the box closes (note 49). Write down the seconds beside the first line and beside the `show_groups` line.
   S6 saw 2.2 to 3.5 s to the first tool call, 14.8 to 22.4 s to the lens, 18.2 to 25.4 s to the end. If the ask fails
   with a login text, `claude` did not find its login through `HOME`: record the text, and see Record.

10. [ ] The lens, note 48. One column per group, its name, the reason under it marked "Agent:", and a dimmed "Not
    grouped" column. S6's intended groups, by task: quantities `ts-0001`, `ts-0002`; expiry `ts-0004`, `ts-0005`,
    `ts-0006`; reports `ts-0008`, `ts-0009`, `ts-0010`; data file `ts-0011`, `ts-0012`. `ts-0003` and `ts-0007` may be
    in either area or left out. Write down which sets the agent made, and any set it split or mixed. Compare the
    column's look with the mock's lens. "Select group" stands in for the mock's "Add to Up next as a group" (Stage 11).

11. [ ] The chip, notes 49 and 50. Its first line is Collide's: "N groups, M tasks; K not grouped". Under it the agent's
    title and reasons, marked "The agent's words, unverified". The last line gives the agent and model, the time of
    the ask, the seconds, the cost, and "N files read". The amber "No files were read in this ask" must not show: the
    agent read. If it shows, record it.

12. [ ] Two groups against the code. Pick two groups. For each, open the files in `$LOOK/larder/src` that the reason
    names or that the tasks would change (S6's areas sit in `src/parse`, `src/notify`, `src/report` and `src/store`;
    the task texts name no file). Write down whether the reason is true of the code, and whether a task of the
    group belongs elsewhere.

13. [ ] Save snapshot, note 51. Do not change the view or the epic first: a lens draws only while the Tasks page's scope
    is the one it was made under. On the chip press "Save snapshot…", keep the name, press "Save snapshot". The chip
    says "Saved as a snapshot: <name>". Then, in terminal 1, the file is one JSON file of mode `-rw-------`, and no
    view was written:

```sh
ls -l "$LOOK"/home/.config/collide/boards/*/snapshots/
ls "$LOOK"/home/.config/collide/boards/*/views 2>&1 | head -3   # expect: No such file
```

14. [ ] Undo, note 49. Press Undo on the chip. The lens goes and the Tasks page is back as it was. (This follows the
    snapshot on purpose: Undo removes the chip, and the snapshot is saved from the chip. Question: does the chip still
    offer Undo after Save snapshot? Record it if not.)

15. [ ] Snapshots, note 51. Open the view menu (the button titled "The view of this board"). Under "Snapshots, yours"
    the snapshot is listed. Open it. The same groups and reasons draw, and the chip says "Snapshot “<name>”, saved at
    ...". Close the lens ("Close the lens").

**Filter** (notes 49 and 16)

16. [ ] One filter request. Open the box and type:

```text
only tasks that mention expiry, sorted by title
```

    The chip is a "View" chip. Its first line is Collide's statement of the view. Under it, the expression and
    `layout.sort: title asc`. The filter bar above the board shows the matching chips. Open its "Advanced: this view as
    an expression (CEL, read only)": it holds the same expression. Write down the chips the agent set, the count, and
    anything the chip says that the bar does not.

17. [ ] Save as View. On the chip press "Save as a view…", give a name, press Save. The chip says "Saved as a view:
    <name>", and the view menu lists it. The file is under `boards/<board id>/views/` in the temp home (same `ls` as
    step 13, with `views`). Then press Keep, or Undo, and write down which you chose.

**Marks** (note 53, optional)

18. [ ] Type `which tasks touch the list command?`. Expect a "Marked" chip, a ring on each marked card, and "These tasks
    are marked; nothing is hidden". Press "Clear the marks".

**Failure** (notes 47 and 52)

19. [ ] Cancel. Ask the Tasks request again. When the first line shows, press Cancel. The box stays open and says
    `cancelled`. Then, in terminal 1, no `claude` of this look is left (the command prints nothing after a few seconds):

```sh
ps -ax -o pid=,command= | grep -F "$LOOK/d/data/asks" | grep -v grep
```

20. [ ] The red dot. Type `summarise yesterday's runs` (it is one of the "Try" examples), press Ask, and while the button
    says "Asking…" close the box (Escape, or click outside). The ask goes on (note 47). When it ends, the Ask button
    carries a red dot (title "The last ask failed"). Open the box: it says `the agent finished without changing the
    screen (N tool calls, none changed anything)`, with the agent's closing words marked unverified, and the dot is
    gone. If the agent changes the screen instead, no dot shows: record that, and ask `list the runs that failed
    yesterday` once more.

**Record**

21. [ ] Numbers, from the ask records. `jq` is needed; without it, read `record.json` by eye (the key names are above).
    Each block is one ask, oldest first. The first line and the chip are `calls[0].at_s` and the `show_groups` entry's
    `at_s`: seconds from `started_ms`, so expect a small positive number (2 to 4 for the first). The line shows that
    `--max-budget-usd 0.05`, `--restricted` and `--model haiku` were on the ask's line. Compare the seconds with the
    box's.

```sh
A="$LOOK/d/data/asks"
for id in $(ls -tr "$A"); do echo "== $id"; jq '.started_ms as $s | {
  total_s: (.duration_ms / 1000),
  calls: [.tool_calls[] | {tool, at_s: (if .at_ns then ((.at_ns / 1000000 - $s) / 1000) else null end)}],
  cost_usd: .usage.cost.amount, quality: .usage.quality,
  input: .usage.input, cache_read: .usage.cache_read, cache_write: .usage.cache_write,
  input_all: (.usage.input + .usage.cache_read + .usage.cache_write),
  budget_flag: (((.argv // []) | join(" ")) | test("--max-budget-usd 0.05")),
  restricted: (((.argv // []) | join(" ")) | test("--restricted")),
  haiku: (((.argv // []) | join(" ")) | test("--model haiku")),
  outcome: .outcome }' "$A/$id/record.json"; done
jq -s 'map(.usage.cost.amount // 0) | add' "$A"/*/record.json
```

    The last number is the spend of the look; it must be under $0.25.

22. [ ] Questions to answer from what you see. (a) Did `claude` add `$LOOK/larder` to your real `~/.claude.json`? Check:
    `grep -c -F "$LOOK/larder" ~/.claude.json` (the code does not say; it is `claude`'s own behaviour). (b) Is the
    box's first-line time close to `calls[0].at_s`?

23. [ ] Write the result in a `### Results, <date>` section below, as owner judgement, and copy this block. Each numbered
    difference becomes a fix item or a change to the mock.

```text
Look on <date>. It took <minutes>. Spend $<sum>. claude <version>.
Awkward: <what>.
Times (box / record): first line <s> / <s>; chip <s> / <s>; end <s>.
Cost <usd>. Input tokens (input + cache read + cache write) <n>. Flag shown: <yes | no>.
Groups made: <names>. Split or mixed against S6's sets: <none | which>.
Two groups read against the code: <g1: true | false, why>; <g2: ...>.
Differences (mock note, what the mock shows, what the app shows, fix item or mock change):
1. <...>
Failure: cancelled text <...>; red dot <shown | not>; no-change text <...>.
```

   If the first ask failed on the login, the fallback is to start terminal 2 with the real `HOME` and the same
   `COLLIDE_DAEMON_ROOT`. Then your real `~/.config/collide` gains `ui_tools.port` and the agent block, its
   `boards/board-N/` folder may be one you already have, and the snapshot and view land there. Say so in Record if you
   use it, and remove those lines and files by hand.

**Clean up**

24. [ ] Quit the app and press Ctrl-C in terminal 2. Quitting does not stop the daemon. In terminal 1, stop the
    daemon of the look by the pid in its own log, and check nothing of the look runs. Check that your own files did
    not change (the `find` prints nothing, unless your own Collide ran meanwhile).

```sh
pid="$(grep 'starting, pid' "$LOOK/d/data/daemon.log" | tail -1 | sed 's/.*pid //')"
ps -p "$pid" -o pid=,command=
kill -TERM "$pid"
ps -ax -o pid=,command= | grep -F "$LOOK" | grep -v grep
find "$HOME/.config/collide" "$HOME/Library/Application Support/Collide" -newer "$LOOK/env.sh" 2>/dev/null
```

25. [ ] Remove the look by its exact path, and check the checkout is only built, not changed. The daemon keeps its pack
    cache read-only, so `rm -rf` alone fails on it. Close terminal 2.

```sh
echo "$LOOK"
chmod -R u+w "$LOOK" && rm -rf "$LOOK"
git -C <collide checkout> status --short
```

**The automated tests this look leans on** (none touch your home, a real daemon or the keychain: each clears the
environment and uses a temp `HOME` and `COLLIDE_DAEMON_ROOT`, with `MemorySecretStore`).
- `ts-0199-xz`, the listener and the token: `app/src-tauri/tests/endpoint.rs` (each guard, the three window texts,
  rotate, the port); `host/tests/ui_tools.rs` (the token, the external limit); `host/tests/config_set.rs`
  (`ui_tools.port`).
- `ts-0200-gs`, the ask line: `host/tests/adapters/claude/ask.rs` (the argv equals the pinned line with `--restricted`,
  the budget flag only when the entry sets one, the folder and token file modes).
- `ts-0201-us`, the ask path over fake Claude: `host/tests/adapters/claude/ask_run.rs` (the daemon),
  `app/src-tauri/tests/ask.rs` (shell, listener, daemon, shim), `app/src-tauri/tests/rpc.rs`.
- `ts-0202-ab`, the tools and the manifest: `app/test/ui-tools-agent.test.ts` (S6's agent tests),
  `ui-tools-window.test.ts`, `ui-tools-manifest.test.ts`; `app/src-tauri/tests/manifest.rs`;
  `app/browser/bridge-tools.spec.ts`.
- `ts-0203-xn`, the ask box and the chip: `app/test/ask-model.test.ts`, `ask-controller.test.ts`, `ask-chip.test.ts`,
  `ask-ui.test.tsx`; `app/browser/fake-ask.spec.ts`, `bridge-ask.spec.ts`.
- `ts-0204-ea`, the lens and snapshots: `host/tests/snapshot_files.rs`; `app/test/ui-lens.test.ts`,
  `field-lens.test.tsx`, `field-snapshots.test.ts`, `ask-chip-lens.test.tsx`, `field-snapshots-menu.test.tsx`;
  `app/browser/fake-lens.spec.ts`, `bridge-lens.spec.ts`.
- Paused (2026-11-28, revision 34): the owner's first try found the shim socket over macOS's limit under the system's
  temp folder (checklist fixed in 3993e46) and a start race on `app-executable` (fixed in 815a1fc). The look resumes
  after `ts-0224-tj` and `ts-0225-sz`, whose tools let an agent run the checklist first.

### Agent pre-run, 2026-11-28 (fake Claude; not owner judgement)

After `ts-0224-tj` (60d7b9c) and `ts-0225-sz` (a54fa02), the agent ran steps 6 to 8, 11 and 13 to 17 in the dev app's
real window: `pnpm look start --app` with fake Claude's `lens` and `filter` recordings, driven by `pnpm drive`. No real
`claude` ran. Steps 9, 10, 12 and 19 to 22 need the real ask (timings, cost, a slow ask, an ask that changes nothing),
and step 18 has no recording; they stay with the owner.

Matched: the settings file (`ui_tools: port`, 0600); the ask box's words and Try list (note 47); one lens column per
group, reasons marked "Agent:", and a "Not grouped" column; Save snapshot (`Related code.json`, 0600, no `views`
folder); the snapshot under "Snapshots, yours", which redraws the same groups; the View chip's statement, expression
and `layout.sort: title asc`, with the same expression under Advanced; Save as a view (`views/expiry-by-title.yaml`,
0600, selected in the view menu), then Keep, after which the Tasks page shows the view's two tasks.

Answered: Undo is still offered after Save snapshot, and it removes the lens.

Differences, for the owner to judge (each is product behaviour):
1. Ready counts 13: the epic "Larder: kitchen stock tracker" (001-lr) is a card in Ready beside its twelve tasks. It
   also lands in the lens's "Not grouped" column (three, not two), and the View chip says "2 of 13 tasks".
2. The lens chip's first line is "show_groups: 4 groups, 10 tasks, the rest dimmed"; note 50's mock says
   "4 groups, 12 tasks; 7 not grouped".
3. "Close the lens" has no button look: it reads as text at the top right, and wrapped in the first chip.
4. After Save as a view the chip says "Undo ended: you changed the view" and offers only Keep, so step 17's choice of
   Keep or Undo is not there. After Save snapshot (step 14) Undo stays.
5. The Try examples are fixed text, not drawn from the board.

Fixed during the pre-run: fake Claude's `filter` recording asked for the label "api", which the fixture's items do not
have, so the window refused it and drew nothing. It now makes step 16's request (text "expiry", sorted by title), and a
test plays every recording's tool calls over the fixture's tasks. The refusal listed an empty "known:"; it now says
"this board has none".

### Results, 2026-11-29

The owner's look with real `claude-haiku`, five asks over 33 minutes, read from the owner's notes and the ask records.
Steps 13 to 17 rest on the agent's pre-run above; step 18 (optional) was not run.

```text
Look on 2026-11-29. It took 33 minutes from the first ask to the last. Spend $0.0090 (five asks). claude version
not recorded.
Awkward: the first ask (9.2 s) went in with step 9's heading, "the Tasks request of 0.11", rather than its request.
The agent read 0.11 as ts-0011, filtered the Tasks page to it and opened it. The request itself was the second ask.
Times (box / record): first line - / 2.44 s; chip about 10 s by stopwatch / 12.48 s; end - / 15.88 s. S6 saw 2.2 to
3.5 s, 14.8 to 22.4 s and 18.2 to 25.4 s.
Cost $0.0040 (the lens ask). Input tokens: not in the record of a finished ask (difference 6); the cancelled ask's
9367. Flag shown: yes; every ask's line had --max-budget-usd 0.05, --restricted and --model haiku.
Groups made: Quantity parsing (0001, 0002, 0003); Expiry and reminders (0004 to 0007); Reports and CSV export (0008,
0009, 0010); Data file safety (0011, 0012). Not grouped: the epic 001-lr. Split or mixed against S6's sets: none;
0003 went to quantities and 0007 to expiry, both allowed. The agent read eight files before it drew.
Two groups read against the code: the group names align with the files chosen (owner).
Differences (mock note, what the mock shows, what the app shows, fix item or mock change):
1-5. The agent pre-run's, above; the owner's lens also had the epic as its only "Not grouped" card (1).
6. Record: a finished ask's record kept the running total (a cost, no tokens), so step 21's token counts were null.
   Fixed: the record keeps the turn's usage with the ask's cost.
7. Note 49: the agent's closing words are cut at 600 characters (ts-0203-xn) mid-word, with no mark of the cut
   ("...since it's really a list display ch").
Failure: cancelled text "cancelled" (step 19, the third ask, at 3.4 s after a query and a Grep); red dot shown and
the no-change text as described (step 20). Both "summarise yesterday's runs" and "list the runs that failed
yesterday" made the agent call `open` on the Experiments surface, which changed nothing.
```

Step 22: (a) `claude` did not add the look's folder to `~/.claude.json` (the count is 0). (b) Not answered.
