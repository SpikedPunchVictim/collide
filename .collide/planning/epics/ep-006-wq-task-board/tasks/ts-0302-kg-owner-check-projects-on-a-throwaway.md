---
id: ts-0302-kg
kind: task
status: ready
title: "Owner check: Projects on a throwaway project"
owners: []
links:
  - { type: blocked-by, to: ts-0301-qy }
---

## Goal

The Stage 6c checks that only the owner runs, against the real GitHub, on a throwaway Projects v2 project: that a
Status change made in Collide shows on github.com, what one poll costs and which interval to use, and which token
scopes and kinds work. It is also where the hand-written GraphQL fixtures of `ts-0292-qb` to `ts-0298-qa` are
compared with GitHub's real answers.

A build agent never runs it. It never touches the owner's real projects or repositories, never reaches the network,
never runs the real `gh`, never reads a token, never starts a daemon against the owner's data, and never runs
`claude`. The builder writes the command lines and a short checklist under `### Owner checklist`, from the code and
the Built sections of `ts-0291-ej` to `ts-0301-qy`, after those are done (as `ts-0177-hd` was written after
`ts-0176-ds`). The owner runs it and records the result here as owner judgement, with what was awkward.

Recommended to run after `ts-0177-hd` (nothing here waits on it): the scratch root, the `$SHELL` wrapper that
restores the real home for `gh`, the daemon environment and the token handed through `GH_TOKEN` in the daemon's
environment only are the same recipe, and that run shows whether the recipe works. Reuse its commands; do not
rewrite them.

The project is a throwaway of the owner's own (a user's project; an organisation's too if the owner has one),
made for the check and deleted after. It holds a draft item, an issue of a throwaway repository that is the board's
origin, an issue of a second throwaway repository, and a Status field with options for each category the mapping
names and one more the mapping leaves out. Never this public repo's issues or any real project.

## Success criteria

All owner-run.
- A Status change made in Collide (`collide task` `setStatus` with category `done`, and by an option's own name)
  shows on github.com within a few seconds; the same on a draft.
- A stale write (the item changed on github.com after Collide last read it) returns a conflict before the write,
  and github.com is unchanged.
- A classic token without the `project` scope fails at start with the message that names
  `gh auth refresh -s project`; with the scope it works. Record what GitHub does for: a classic token with
  `read:project` only (read and write), a fine-grained token with and without access to the project, and a project of
  a user versus one of an organisation. Anything recorded here that the plan did not state is new knowledge: write it
  down as such.
- A draft item shows as untrusted in the app and its key is `github:<owner>/projects/<n>/draft/<id>` with an id GitHub
  really gives; if the id does not fit the key's pattern, say so (a fix item).
- An option the mapping does not list shows under its own name in `backlog`, a category write never sets it, and the
  Queue names it with the fix.
- The cost of one poll is measured on a project of a stated size and the interval is chosen from it (see the
  measurement below). The number goes in this item, and a one-line follow-up changes the default of
  `projectsPollSeconds`.
- The fixtures match GitHub's real answers, or each difference is written down as a fix item. The names compared
  include: the query and mutation names, the fields read, the option ids, the `X-OAuth-Scopes` header on a GraphQL
  answer, the form of a rate-limit report, the draft id, the user-versus-organisation lookup, and the way GitHub
  words a missing scope.
- The Stage 6c items' own inferred statements (each "inferred, to check in the owner's live run") are each marked
  confirmed or wrong.

## Tests

None. The owner's run is the test.

## Notes

- From `ts-0295-yc`, also to check live: whether a project's `items` returns archived items (if so, the read should
  skip `isArchived` ones; file a fix item); what GitHub gives for an item whose content the token cannot see (the
  pack skips it); and every GraphQL shape the builders marked inferred (`node(id:)`, `items`, `fieldValueByName`,
  `issueOrPullRequest`, `projectItems`).
- The measurement. Pick a project with at least two sizes (a small one and one grown to a stated number of items,
  with how many of them are drafts). For each, with the daemon running and the pack at a long interval, record: the
  rate-limit remaining and its reset time before and after a fixed number of polls (the number of polls is the
  owner's), as GitHub's own report in a GraphQL answer says it (its shape is inferred); the time one poll takes; the
  number of GraphQL requests a poll made (the fake's request log is for tests only: read the pack's own debug log if
  it has one, else count from the interval and time). Then say what interval keeps the cost under a share of the
  limit that the owner is content with, and write the owner's choice with the figures that led to it. Do not pick the
  number before the measurement.
- Measurement is part of this one check, not an item of its own (the split's Decision 2): the cost depends on the
  queries of `ts-0295-yc` and `ts-0296-av`, which exist only once they are built, and until then the setting holds the
  placeholder default.
- Cost: no model, no real run; the check is free apart from the owner's time. Never needs `claude`.
- The test rule of Stage 5 applies to the builder who writes the checklist.
- Owner decisions: the interval, from the figures.

### Owner checklist

Written from the code; not dry-run. The writer ran no `gh`, no network call, no daemon, no cargo and no token. A command
that does not run as written is a defect of this list: write it under the step's result and go on.

Names. `<you>` is the GitHub account that owns the throwaways. `<check-a>` is the first throwaway repository (the
board's origin). `<check-b>` is the second. `<org>` is an organisation you own (optional: steps 23 and 24 use it).
`<repo>` is your checkout of Collide. `$S` is the scratch folder of step 2. `$PN` is the number of the throwaway
project (step 5), `$ORGPN` the number of the organisation's (step 23). Both repositories and both projects are
private. Nothing here touches this public repository's issues or any other project of yours.

This is `ts-0177-hd`'s recipe, so its steps are cited as `0177/<n>` and not copied: `0177/1` (tools), `0177/2` (build
and scratch folder), `0177/3` (the `$S/shell` wrapper and `$S/env.sh`), `0177/5` (the scratch board over a clone),
`0177/15` (a token typed into the daemon's environment only), `0177/21` (cleanup by exact path). What differs:

- The scratch folder is `$S=$(mktemp -d /tmp/c302.XXXXXX)`. The answers of GitHub go to `$S/answers`, so the one
  cleanup removes them.
- The whole run uses a token typed into the daemon's environment (`GH_TOKEN`, `0177/15`), not your stored `gh`
  sign-in, so that sign-in never needs the `project` scope for Collide. Your stored sign-in is used only to make and
  delete the throwaways (steps 4, 5 and 26), and for that it needs `project` for a while (taken off again in step 26).
- Every Collide call is `colt` (the token variable `TOK` is set): a `col` call with the daemon down would start it
  with your stored sign-in. The packs are the built-in ones (`COLLIDE_BUILTIN_PACKS`), `apiUrl` is left unset.
- The CLI form of a Status write is `collide task <key> setStatus <value>` (`host/src/task_cli.rs`, the help text:
  "one bare value that sets the op's main property (setStatus active sets status)"). `0177/8` writes
  `col task <key> done`, which has no op word: it is not used here (see Gaps).
- Exit codes (`exit` in `host/src/task_cli.rs`): 0 ok, 2 wrong command line, 3 no such id, 4 conflict, 5 refused.

Where it runs, and what it leaves, are as `0177`'s introduction says: the daemon is a new one over `$S`
(`COLLIDE_DAEMON_ROOT`), its settings and trust file are under `$S/home`, no keychain is used, no app is started
until step 12. Outside `$S`: `<repo>/target/debug`, `gh`'s own files, and what you do on GitHub.

1. Check the tools (as `0177/1`), and the project commands.
   - `gh --version`, `jq --version`, `node --version` (22.18 or later), `git --version`.
   - `gh project --help` lists `create`, `item-create`, `item-add`, `item-edit`, `item-archive`, `item-delete` and
     `field-list`. If one is missing, do that part on github.com and say so in the results.
   - `gh auth refresh -s project` (a browser step you do). Write down the scopes `gh auth status` lists first, then
     it lists `project` as well.
   - `env | /usr/bin/grep -E '^(GH_TOKEN|GITHUB_TOKEN|COLLIDE_)'` prints nothing.

2. Make the scratch folder and build the current main, exactly as `0177/2` (with `c302` in the name):
   `S=$(mktemp -d /tmp/c302.XXXXXX); echo "$S"`, `cargo build -p collide-host --bins`, `BIN=<repo>/target/debug`,
   `node scripts/build-packs.ts --out "$S/packs"`. Then `mkdir "$S/answers" "$S/answers/q"; F="$S/answers"`.

3. Write the helper files as `0177/3` (the `$S/shell` line, `mkdir -p "$S/home"`, then `$S/env.sh` with `cx`, `cxt`,
   `col`, `colt`, `down` and `stale`), with these changes: `stale` and `gl` call `colt`, and `gl` is
```
gl() { colt tasks --json 2>/dev/null | jq -r '.tasks[] | select(.key | startswith("github:")) |
  [.key, .kind, .state.status, .state.category, .title, (.fields.project // "-"), (.fields.project_status // "-"),
   .version] | @tsv'; }
key() { gl | awk -F'\t' -v t="$1" '$5 == t { print $1 }'; }
```
   (columns: 1 key, 2 kind, 3 status, 4 category, 5 title, 6 project, 7 project status, 8 version). Source
   `$S/env.sh` in every terminal after setting `S`, `BIN` and `F`.

4. Make the throwaway repositories and seed them.
   - `gh repo create <you>/<check-a> --private --add-readme`, and the same for `<check-b>`.
   - Seven issues in `<check-a>`, numbered 1 to 7 in this order:
     `for t in "check one" "close me" "review me" outside "stale me" "no value" "leave me"; do
     gh issue create --repo <you>/<check-a> --title "$t" --body x; done`
   - One issue in `<check-b>`: `gh issue create --repo <you>/<check-b> --title "other repo" --body x`.

5. Make the throwaway project of your user, with the Status options and the items.
   - `PN=$(gh project create --owner <you> --title check-302 --format json --jq .number); echo "$PN"`
   - On github.com (`https://github.com/users/<you>/projects/<n>`, with `<n>` the number just printed): Settings, the
     `Status` field, the options exactly `Todo`, `In Progress`, `Done`, and a fourth, `Review`. The mapping of step 6
     leaves `Review` out on purpose. Check:
     `gh project field-list "$PN" --owner <you> --format json --jq '.fields[] | select(.name == "Status") |
     [.options[].name]'` prints `["Todo","In Progress","Done","Review"]`.
   - On github.com, Settings, Workflows: switch every built-in workflow off, so that nothing sets a Status by itself.
   - Append the project's helpers to `$S/env.sh` (type the number in; it is not read from the variable at call time):
```
cat >> "$S/env.sh" <<'END'
PN=<the number>
pj() { gh project "$@" --owner <you>; }
IT() { pj item-list "$PN" --format json --limit 500 --jq ".items[] | select(.title == \"$1\") | .id"; }
st() { pj item-list "$PN" --format json --limit 500 --jq ".items[] | select(.title == \"$1\") | .status"; }
OPT() { pj field-list "$PN" --format json --jq ".fields[] | select(.name == \"Status\") | .options[] |
  select(.name == \"$1\") | .id"; }
setst() { gh project item-edit --id "$(IT "$1")" --project-id "$(pj view "$PN" --format json --jq .id)" \
  --field-id "$(pj field-list "$PN" --format json --jq '.fields[] | select(.name == "Status") | .id')" \
  --single-select-option-id "$(OPT "$2")"; }
RL() { GH_TOKEN="$TOK" gh api rate_limit --jq '.resources.graphql | [.limit, .used, .remaining, .reset] | @tsv'
  date +%s; }
END
. "$S/env.sh"
```
   - Three drafts: `for t in "draft one" "draft two" "archive me"; do pj item-create "$PN" --title "$t" --body d; done`
   - The seven issues (issue 4, `outside`, stays out of the project on purpose):
     `for n in 1 2 3 5 6 7; do pj item-add "$PN" --url https://github.com/<you>/<check-a>/issues/$n; done` and
     `pj item-add "$PN" --url https://github.com/<you>/<check-b>/issues/1`
   - The Status of each (`setst "<title>" "<option>"`): `setst "draft one" Todo`, `setst "draft two" "In Progress"`,
     `setst "archive me" Todo`, `setst "check one" Todo`, `setst "close me" "In Progress"`, `setst "review me" Review`,
     `setst "stale me" Todo`, `setst "leave me" Todo`, `setst "other repo" Done`. `no value` is left alone.
   - `st "no value"` prints nothing. If it prints a Status, GitHub set one when the item was added: write that down
     (new knowledge) and clear it on github.com, so that the item has no value.
   - `pj item-archive "$PN" --id "$(IT "archive me")"` (or archive it on github.com).

6. Make the scratch board: as `0177/5` (the clone of `<check-a>`, the git identity copied into the clone, `colt init`,
   the plan epic and plan item for the control row), with `.collide/board.yaml` made from three pieces. Inside
   `$S/board`:
```
cp .collide/board.yaml "$S/board-head.yaml"
cat > "$S/b-main.yaml" <<END
sources:
  github:
    repos: [<you>/<check-a>]
    projects:
      - { owner: <you>, number: $PN }
status_mapping:
  github:
    categories:
      ready: [Todo]
      active: [In Progress]
      done: [Done]
END
sed 's/^      done: \[Done\]$/&\n      review: [Review]/' "$S/b-main.yaml" > "$S/b-fixed.yaml"
printf 'sources:\n  github:\n    projects:\n      - { owner: <you>, number: %s }\n' "$PN" > "$S/b-only.yaml"
sed -n '/^status_mapping/,$p' "$S/b-main.yaml" >> "$S/b-only.yaml"
cat >> "$S/env.sh" <<'END'
use() { ( cd "$S/board" && cat "$S/board-head.yaml" "$S/$1.yaml" > .collide/board.yaml && git add .collide &&
  git commit -q -m "$1" && col trust --yes ); down; }
END
. "$S/env.sh"
mkdir -p .collide/views
printf 'name: projects\nwhere: '"'"'source == "github"'"'"'\nlayout:\n  default: board\n  groupBy: status\n' \
  > .collide/views/projects.yaml
printf 'name: reliable\nwhere: '"'"'source == "plan" || trust == "trusted"'"'"'\n' > .collide/views/reliable.yaml
use b-main
```
   - Keys: `sources.github.repos`, `sources.github.projects` (each `{ owner, number }`),
     `status_mapping.github.categories`
     and `status_mapping.github.status_field` (not used: the field is named `Status`) are those of
     `GithubStatusMapping` in `core/src/board.rs` and `BOARD_YAML` in `host/tests/daemon_github_projects.rs`.
   - `b-only` is a board with no `repos`: the origin is not added then (`effectiveRepos` in
     `packs/github/src/provider.ts`;
     the plan's Decision 5). `b-fixed` adds `review: [Review]`.
   - `use` is `col` and not `colt` on purpose: no token is typed yet, so this daemon (as in `0177/5`) reads nothing of
     the project and `down` stops it. The next `colt` call (step 7) starts the daemon that has the token. A board
     change is read at that start, which is why `use` ends with `down`.
   - Why `trust --yes` after each change: `0177/5`.

7. Type the first token, start the daemon with it, and read the project (the "with the scope it works" half).
   - Make a classic token `check-302-full`, one day, scopes `repo` and `project` (github.com, Settings, Developer
     settings). Then, as `0177/15` does:
     `printf 'token: '; read -rs TOK; echo` (nothing is shown, nothing is written to a file), then
     `[ "$(GH_TOKEN="$TOK" gh auth token)" = "$TOK" ] && echo gh-uses-the-typed-token`. If the sentence is not printed,
     stop: the check would use your stored token. `account` stays empty, so the pack runs `gh auth token` (the
     wrapper of `$S/shell` restores the real home for it), and that prints `GH_TOKEN`.
   - `colt tasks`, then `stale`, then `gl` (inside `$S/board`).
   - Look for: no stderr line `collide: source github may be out of date: ...`; `stale` prints `[]`; `gl` lists
     `github:<you>/<check-a>#1`, `#2`, `#3`, `#4`, `#5`, `#6`, `#7`, `github:<you>/<check-b>#1` and the drafts as
     `github:<you>/projects/<PN>/draft/<id>`. The columns 3 and 4 are, by title: `check one` Todo/ready,
     `close me` In Progress/active, `review me` Review/backlog, `stale me` Todo/ready, `leave me` Todo/ready,
     `no value` `No status`/backlog, `outside` `open`/ready (no project: it keeps the status of the issue's own state;
     its column 6 is `-`), `draft one` Todo/ready, `draft two` In Progress/active, `other repo` Done/done.
   - Why those words: `projectStatuses` in `packs/github/src/statuses.ts` (a mapped option takes its category, an
     option the mapping does not list is `backlog` and `unmapped`, `No status` is `backlog` and not `unmapped`,
     names compared exactly); `status_mapping` in `core/src/board.rs`; the keys in `task.ts` of the pack.
   - `other repo` is in the project and not in `repos`: it is read from the project (its column 6 is
     `<you>/projects/<PN>`) and it is not launchable, as its repository is not the board's origin.
   - `archive me` is step 14's. Write down whether `gl` lists it now.

8. `setStatus`, by category and by option name, on an issue and on a draft (the Collide-to-GitHub half).
   - Forms: `colt task <key> setStatus <value>` (`host/src/task_cli.rs`: one bare value sets the op's main property).
   - A category on an issue: `colt task "$(key 'close me')" setStatus done; echo "exit $?"`. Look for: exit 0.
     Within a few seconds `st "close me"` prints `Done` (the Status on github.com: `projectItem` of
     `packs/github/src/project-write.ts` wrote the option the mapping lists first under `done`), `gl` shows
     Done/done, and the issue is still open: `gh issue view 2 --repo <you>/<check-a> --json state` says `OPEN`. An
     issue held by a project is not closed by this write (`REST_STATUSES` in `apply.ts` are `open`, `closed`,
     `not_planned`; the Stage 5 REST write is for an issue no project holds). Record how many seconds it took.
   - An option by its own name: `colt task "$(key 'check one')" setStatus "In Progress"; echo "exit $?"`. Look for:
     exit 0; `st "check one"` prints `In Progress`; `gl` shows Active/active.
   - A category on a draft: `colt task "$(key 'draft one')" setStatus done; echo "exit $?"`. Look for: exit 0;
     `st "draft one"` prints `Done`. A draft has no state of its own: only the Status is written.
   - An option by name on a draft, the unmapped one: `colt task "$(key 'draft two')" setStatus Review; echo "exit $?"`.
     Look for: exit 0; `st "draft two"` prints `Review`; `gl` shows Review/backlog. (A write by an option's own
     name is allowed, mapped or not: Decision 9 of the plan, `optionOf`.) Core might read `Review` as the category
     `review`, which is a different word (exact match): if this exits 5 with a message of core's, write it down.
   - Already there is not a write: `colt task "$(key 'close me')" setStatus done; echo "exit $?"` again prints exit 0
     and `st "close me"` is unchanged (`writeStatus` does not mutate when the item is at that status).
   - A refusal that writes nothing: `colt task "$(key 'no value')" setStatus "No status"; echo "exit $?"`. Look for:
     exit 5 and the words `No status is no option of <you>/projects/<PN>: pick one of its Status options`;
     `st "no value"` still prints nothing.
   - Optional, a draft has no comments: `colt task "$(key 'draft one')" comment body=hi; echo "exit $?"`. Look for
     exit 5, `a draft item has no comments`. If the op never reaches the pack, record the words you got.

9. A stale write: the item changed on github.com after Collide last read it.
   - Make the cache stay old: `colt config set collide/github.projectsPollSeconds 3600` (the provider restarts and
     lists once). Setting key: `projectsPollSeconds` of `packs/github/pack.yaml`.
   - The version of an issue in a project is `<issue updated_at>|<item updatedAt>` (`projectItems` in
     `project-items.ts`). Record it and compare with GitHub's two:
     `colt task "$(key 'stale me')" --json | jq -r .task.version`, then
     `gh api repos/<you>/<check-a>/issues/5 --jq .updated_at` and
     `GH_TOKEN="$TOK" gh api graphql -f i="$(IT 'stale me')" -f query='query($i: ID!) { node(id: $i) {
     ... on ProjectV2Item { updatedAt } } }' --jq .data.node.updatedAt`. The two halves must equal those two answers.
   - Change it on github.com, then at once run the op: `setst "stale me" "In Progress"` and
     `colt task "$(key 'stale me')" setStatus done; echo "exit $?"`.
   - Look for: exit 4 (conflict, before the write); `st "stale me"` still prints `In Progress`, which is
     github.com's own change, not Collide's. The pack reads the item again and compares the item half of the version
     (`writeStatus` in `project-write.ts`; the CLI sends the cached version, `host/src/task_daemon.rs`).
   - Make the provider list again: `colt config set collide/github.projectsPollSeconds 3599` (a change restarts the
     provider and it lists once), then run the same op again. Look for exit 0 and `st "stale me"` printing `Done`.
   - A draft, the same way: `colt config set collide/github.projectsPollSeconds 3600`, `setst "draft two" Todo`,
     `colt task "$(key 'draft two')" setStatus done; echo "exit $?"`. Look for exit 4, and `st "draft two"` still
     `Todo`. (A draft's version is the item's `updatedAt` alone.)
   - Back to the working value for the next steps: `colt config set collide/github.projectsPollSeconds 60`.

10. The draft's key and the untrusted mark (the CLI half; the app half is step 12).
    - `D=$(key "draft one"); echo "$D"`. Check the shape: `echo "$D" | grep -E -x
      'github:<you>/projects/[0-9]+/draft/[A-Za-z0-9_-]+' && echo key-fits` (the pack's `DRAFT_PATTERN` is
      `[A-Za-z0-9_.-]+/projects/[0-9]+/draft/[A-Za-z0-9_-]+`). The last part is the item's node id, which starts
      `PVTI_`. If `key-fits` is not printed, record the raw id and file a fix item: that is the criterion's
      "say so".
    - `colt task "$D" --json | jq '.task.provenance, .task.fields'`. Look for: `provenance` with an `author` and no
      `association` (core counts that as untrusted: `core/src/owner/task.rs`); `fields.launchable` false and
      `fields.launch_reason` `A draft item has no issue to launch from` (`DRAFT_REASON`); `fields.project`
      `<you>/projects/<PN>`.
    - Trust, from the other side: `colt tasks --view reliable --json | jq -r '.tasks[].title'` omits `draft one`
      and `draft two` and lists the plan items and the issues you made (`trust == "trusted"`). Record which issues
      are missing: an issue's trust comes from its author association, and yours is `OWNER`.

11. The unmapped option, on the CLI (the app's half is step 12).
    - `gl` shows `review me` as Review/backlog (step 7). `Review` is in the project and not in the mapping of
      `b-main`.
    - A category write never sets it: `colt task "$(key 'leave me')" setStatus review; echo "exit $?"`. Look for:
      exit 5 and `no status is mapped to the category review: map a status for `review` in `board.yaml``;
      `st "leave me"` still prints `Todo`. (`optionOf` compares the category word with option names exactly, so
      `review` does not find `Review`.)
    - The same for `backlog`: `colt task "$(key 'leave me')" setStatus backlog; echo "exit $?"`: exit 5, the same
      shape with `backlog`, and `st "leave me"` still `Todo`.
    - By its own name it can still be set: `colt task "$(key 'leave me')" setStatus Review` exits 0, `st "leave me"`
      prints `Review`. Put it back: `setst "leave me" Todo`, then wait one poll (60 s) or run
      `colt config set collide/github.projectsPollSeconds 59` and back.

12. The app: the unmapped column, the Queue card, the draft's mark. Optional only if you have no display.
    - Start it as `0177/20` does (`pnpm tauri dev` from `<repo>/app` with the same environment: `HOME`,
      `COLLIDE_DAEMON_ROOT`, `SHELL`, `COLLIDE_BUILTIN_PACKS`, and `GH_TOKEN="$TOK"` on that command only), after
      `colt tasks` shows the daemon is up. Open the folder `$S/board`, then the view `projects`.
    - The column: with `groupBy: status` the board has a column `Review` with the chip `Not mapped` (hover text:
      "board.yaml does not list this Status option, so its cards count as backlog") and the sub-text
      `not in board.yaml, counts as backlog` (`app/src/field/FieldPage.tsx`, `columnsOf` in `field/model.ts`). The
      cards in it are `review me` and `draft two` (set to Review in step 8).
    - The Queue: a card with the chip `Status not mapped`, the title `Review is not mapped in github`, the detail
      ``Map `Review` in `status_mapping.github` of `board.yaml`.``, and the snippet
      `status_mapping:` / `github:` / `categories:` / `review: [Review]` (`status_check_title`,
      `status_check_detail` in `core/src/owner/queue.rs`; `app/src/loop/StatusCheckCard.tsx`). Also on the card: the
      count line (`Its N tasks show in a column of its own and count as backlog.`), the button `Copy the snippet`
      (paste it somewhere and check it), and the text "A category op, such as Done from a menu, never writes
      Review. A person can still pick it by name."
    - Dismiss it (`Dismiss the card`; the note says "Hides it until a restart. The column stays marked."). The
      message is "Dismissed. It shows again after a restart, while the option stays unmapped." Then `down`, start the
      app again: the card is back, and the column still carries the chip. (The dismissal is in memory: `app/src/loop`.)
    - The draft's mark: a badge `Untrusted` on the cards of `draft one` and `draft two`, and in the drawer when one is
      opened. Hover text: "Untrusted: A draft item in a project has no author on record. Its text reaches an agent
      only fenced as untrusted, and a run on it asks before every command." (`untrustWhy` in `app/src/field/trust.ts`;
      `components/untrusted-mark.tsx`, `CardButton.tsx`, `drawer/DrawerView.tsx`.) The issues you made carry no mark.
    - The card is app-only: the CLI has no Queue. If it does not show, record that, with the chip of the column.

13. The fix the Queue names, applied.
    - `use b-fixed` (it adds `review: [Review]` to the mapping), then `colt tasks`.
    - Look for: `review me` is now Review/review; the column has no `Not mapped` chip; the Queue card is gone. A
      category write now reaches it: `colt task "$(key 'leave me')" setStatus review; echo "exit $?"` exits 0 and
      `st "leave me"` prints `Review`. Put it back with `setst "leave me" Todo`.
    - `use b-main` again, then `colt tasks`, so the next steps run with the unmapped option.

14. Archived items and an item that leaves the project.
    - Archived: does the list include `archive me`? `gl | awk -F'\t' '$5 == "archive me"'`. Write down yes or no. If
      yes, the read does not skip archived items (the pack's queries do not read `isArchived`): file a fix item.
    - Leaving: `pj item-delete "$PN" --id "$(IT 'leave me')"`. Time how long until `gl` shows `leave me` with no
      project: `until gl | awk -F'\t' '$5 == "leave me" && $6 == "-"' | grep -q .; do sleep 5; done` (stop it with
      Ctrl-C after ten minutes and say so). The expected row is the Stage 5 task: status `open`, column 6 `-`.
      Record the delay: the project pass (60 s) drops the item, but the issue's own row comes from the repository
      poll (`pollSeconds`, 30 s) and the reconcile (`reconcileSeconds`, 3600 s).
    - Put the item back for the other steps: `pj item-add "$PN" --url https://github.com/<you>/<check-a>/issues/7`
      (it comes back with no Status, which later steps do not mind).

15. Measure one poll, small project. Size first.
    - `pj item-list "$PN" --format json --limit 500 --jq '.items | length'` (items), and the drafts among them:
      `pj item-list "$PN" --format json --limit 500 --jq '[.items[] | select(.content.type == "DraftIssue")] |
      length'`. Pages of a poll: `ceil(items / 100)` (`PAGE_SIZE` 100 in `project-items.ts`; no ETag and no `since`:
      every poll reads every item). Write down items, drafts, pages.
    - Quiet the other polls so only the project pass costs GraphQL points: `colt config set collide/github.pollSeconds
      3600` and `colt config set collide/github.projectsPollSeconds 60` (`pack.yaml`: `pollSeconds` default 30,
      `projectsPollSeconds` default 30, minimum 1). Wait 90 s for the provider to restart and list once.
    - Close every other consumer of your GraphQL budget for the window: no app open, no `gh project ...`, no
      `gh api graphql`, no other tool signed in as `<you>`. (The limit belongs to the account, not to the token.)
    - Reading 1: `RL` prints the limit, used, remaining, reset (all from REST `rate_limit`, which GitHub does not
      count) and then the time. Write the line down. `sleep 600` (ten polls at 60 s: `N=10`). Reading 2: `RL`.
    - Look for: the same reset in both lines. If the reset differs, the hour turned over: start again.
    - Points per poll: `(used2 - used1) / N`. Compare it with the pages: if it is about equal to the pages, GitHub
      counted one point per request here; if it is more, it counted points by the nodes asked (the query's
      `labels(first:50)`, `assignees(first:20)` and `items(first:100)` multiply). Write down which.
    - Time of one poll: `time ( for i in $(seq 1 <pages>); do GH_TOKEN="$TOK" gh api graphql -f query="$(cat
      "$F/q/items.graphql")" -f project="$PID" -f field=Status > /dev/null; done )` (step 18 makes the file and
      `PID`: do its first two commands now; the loop asks the first page `<pages>` times, so it is an estimate).
      Write it down. The pack keeps no debug log of its requests (see Gaps), so this time is `gh`'s, not the daemon's.

16. Measure one poll, large project.
    - Grow it with drafts, a second apart so GitHub's secondary limit is not hit:
      `for i in $(seq 1 250); do pj item-create "$PN" --title "fill $i" --body f > /dev/null; sleep 1; done`.
      That takes about five minutes. Each is a GraphQL write that spends points: take Reading 1 only after `RL`
      shows the same `used` twice, a minute apart.
    - Count again as step 15 (about 260 items, about 253 drafts, 3 pages), then repeat step 15's readings with the
      same `N`. Write down: items, drafts, pages, used1, used2, reset, points per poll, time.
    - If you want a third size, up to 1000 items is the cap (`MAX_ITEMS` in `project-items.ts`): the same loop with a
      bigger count. A project over the cap is stale with `<message>, more than Collide reads (1000 for each project)`:
      not tested here, see Gaps.

17. The interval, from the figures (the owner picks the number).
    - Write down `P` (points per poll, the larger project's, summed over the projects the board names), `L` (the
      limit from `RL`, usually 5000 an hour) and `s`, the share of the limit you are content to spend on this pass.
    - One hour at an interval `I` seconds costs `P * 3600 / I` points, which is a share `P * 3600 / (I * L)` of the
      limit. So the interval for a share `s` is `I >= 3600 * P / (s * L)`.
    - Worked: `P = 3`, `L = 5000`, `s = 0.1` gives `I >= 3600 * 3 / 500 = 21.6`, so 22 s. With `s = 0.05` it is 44 s.
      Put your figures in the table in the results. The default is `projectsPollSeconds` 30.
    - Remember what else spends the same budget: the other polls and writes of the pack, and everything else you run
      as `<you>`. Below `LOW_WATER` (50 remaining, `watch.ts`) the pack doubles its interval on its own.
    - Your number goes in this item (the results). The follow-up is one line: change `default: 30` of
      `projectsPollSeconds` in `packs/github/pack.yaml` and `DEFAULT_PROJECTS_POLL_SECONDS` in
      `packs/github/src/provider.ts` to it.
    - Put the settings back: `colt config set collide/github.pollSeconds 30`.

18. The fixtures, first half: write the real query texts to files and get the ids.
    - The pack's own texts, imported from its source (`PROJECT_LOOKUP` of `projects.ts`; `PROJECT_ITEMS`,
      `PROJECT_ITEM`, `ISSUE_ITEMS` of `project-items.ts`; all exported):
```
node --input-type=module -e '
import { writeFileSync } from "node:fs"
const dir = process.argv[1]
const projects = await import("<repo>/packs/github/src/projects.ts")
const items = await import("<repo>/packs/github/src/project-items.ts")
const all = { lookup: projects.PROJECT_LOOKUP, items: items.PROJECT_ITEMS, item: items.PROJECT_ITEM,
  "issue-items": items.ISSUE_ITEMS }
for (const [name, text] of Object.entries(all)) writeFileSync(`${dir}/q/${name}.graphql`, text)
' "$F"
```
      Node 22.18 or later runs a `.ts` file as it is. If an import fails, say so and copy the four texts by hand from
      those two files.
    - The mutation text is a constant that is not exported from `project-write.ts` (`SET_STATUS`), so it is copied:
```
cat > "$F/q/mutation.graphql" <<'END'
mutation SetStatus($project: ID!, $item: ID!, $field: ID!, $option: String!) {
  updateProjectV2ItemFieldValue(input: {
    projectId: $project, itemId: $item, fieldId: $field, value: { singleSelectOptionId: $option }
  }) { projectV2Item { id } }
}
END
```
    - Write down the names of the five queries: `grep -h -E '^(query|mutation) ' "$F"/q/*.graphql`. Compare each with
      the pack's name (the first word after `query` or `mutation`).
    - The ids: `PID=$(pj view "$PN" --format json --jq .id)` and
      `FID=$(pj field-list "$PN" --format json --jq '.fields[] | select(.name == "Status") | .id')`.
    - A helper that keeps the headers: `gq() { GH_TOKEN="$TOK" gh api graphql -i "$@"; }` (put it in `$S/env.sh`).

19. The fixtures, second half: capture GitHub's real answers (each with the headers; the body starts at the first `{`).
    - The lookup, as a user (the pack asks `user(login:)` and `organization(login:)` together):
      `gq -f query="$(cat "$F/q/lookup.graphql")" -f owner=<you> -F number=$PN -f field=Status > "$F/lookup-user.txt"`.
    - The items, one page: `gq -f query="$(cat "$F/q/items.graphql")" -f project="$PID" -f field=Status >
      "$F/items.txt"`.
    - One item: `gq -f query="$(cat "$F/q/item.graphql")" -f item="$(IT 'check one')" -f field=Status > "$F/item.txt"`.
    - The issue's project items: `gq -f query="$(cat "$F/q/issue-items.graphql")" -f owner=<you> -f name=<check-a>
      -F number=1 -f field=Status > "$F/issue-items.txt"`.
    - The mutation, to the value the item already has (no change): `gq -f query="$(cat "$F/q/mutation.graphql")"
      -f project="$PID" -f item="$(IT 'check one')" -f field="$FID" -f option="$(OPT 'In Progress')" >
      "$F/mutation.txt"` (`check one` has `In Progress` since step 8).
    - A rate-limit report as GraphQL gives it, and the REST one, and the header source for a classic token:
      `gq -f query='query { rateLimit { cost limit remaining resetAt } }' > "$F/rate-graphql.txt"`,
      `GH_TOKEN="$TOK" gh api -i rate_limit > "$F/rate-rest.txt"`, `GH_TOKEN="$TOK" gh api -i user > "$F/user.txt"`.
    - What the items query costs, as GitHub counts it: `sed '0,/{/s/{/{ rateLimit { cost remaining resetAt }/'
      "$F/q/items.graphql" > "$F/q/items-cost.graphql"`, then the same call as `items.txt` with that file, to
      `items-cost.txt`. Look at `cost` in it and compare with step 15's points per poll. (The pack's own queries do
      not ask for `rateLimit`: it reads only the headers, `api.ts`.)
    - Look at the headers of all of these:
      `grep -i -E '^(x-oauth-scopes|x-accepted-oauth-scopes|x-ratelimit-[a-z]+|etag|http/)' "$F"/*.txt`.
      Record: is `X-OAuth-Scopes` on the GraphQL answers (the pack reads it first and falls back to
      `GET /user`); the three `X-RateLimit-` names the pack reads (`limit`, `remaining`, `reset`); whether
      any answer has an `ETag` (the pack sends none and does not use `since`).

20. The fixtures, third half: compare names with the hand-written files in `<repo>/packs/github/test/fixtures`.
    - Helpers (append them to `$S/env.sh` and source it again):
```
FX=<repo>/packs/github/test/fixtures
NAMES='[paths(scalars) | map(select(type == "string")) | join(".")] | unique | .[]'
body() { sed -n '/^{/,$p' "$1"; }
real() { body "$1" | jq -r "[.data | .. | objects | select(has(\"$2\"))] | first | $NAMES"; }
fix() { jq -r "del(._follows) | $NAMES" "$1"; }
cmpf() { diff <(fix "$FX/$1") <(real "$F/$2" "$3") && echo same; }
```
    - `cmpf project-user.json lookup-user.txt fields` (the lookup of a user's project),
      `cmpf project-items.json items.txt items` (a page of items). A line starting `<` is a name only the fixture has,
      a line starting `>` is a name GitHub gave and the fixture does not. Write down both kinds, per file. A name the
      pack reads that only the fixture has is a fix item (the real answer would not carry it).
    - The organisation file `project-small.json` is compared in step 23 (`lookup-org.txt`).
    - The shapes by name: `body "$F/items.txt" | jq -r '[.. | .__typename? // empty] | unique | join(" ")'` (the
      fixtures use `DraftIssue`, `Issue`, `PullRequest`); the id forms:
      `body "$F/items.txt" | jq -r '.. | .id? // empty' | cut -c1-5 | sort | uniq -c` (item ids start `PVTI_`, the
      project `PVT_`, a field `PVTSSF_`; write down what you see), and
      `body "$F/lookup-user.txt" | jq -r '.. | .options? // empty | .[0].id'` against the option ids in
      `project-user.json` (write down whether a real option id looks like the fixture's).
    - The user-versus-organisation lookup, in the answer: `body "$F/lookup-user.txt" | jq -c '[.data | to_entries[] |
      {side: .key, found: (.value != null)}], [.errors[]? | {type, path}]'`. Expected: `user` found, `organization`
      not, and an error of type `NOT_FOUND` on the path of `organization`. The pack takes the non-null side
      (`projectOf` in `projects.ts`); compare the error with `error-not-found.json`
      (`jq -c .errors "$FX/error-not-found.json"`).
    - The mutation answer against the pack's reading: `body "$F/mutation.txt" | jq -c .` should be
      `{"data":{"updateProjectV2ItemFieldValue":{"projectV2Item":{"id":"PVTI_..."}}}}`.

21. A classic token without the `project` scope, first for the failure at start (the same environment route as step 7).
    - `down`. Make a classic token `check-302-repo`, one day, scope `repo` only. `printf 'token: '; read -rs TOK;
      echo`, then the look of step 7 (`gh-uses-the-typed-token`). Then `colt tasks`.
    - Look for: on stderr one line `collide: source github may be out of date: the token has no `project` scope, which
      <you>/projects/<PN> needs: run `gh auth refresh -s project``; `stale` prints a list with the entry
      `"source":"github"` and `"cause":"auth"` (`lacksProjectScope` and `PROJECT_FIX` in `projects.ts`;
      `host/src/task_daemon.rs`). The fix it names is for your own sign-in, and this run does not use that one: it
      must not be run here.
    - Record what the rows do: `gl` may still list the issues of `<check-a>` (Stage 5
      reads) and no project row. Does it?
    - How GitHub words the missing scope, and where it says it: `gq -f query="$(cat "$F/q/lookup.graphql")" -f
      owner=<you> -F number=$PN -f field=Status > "$F/lookup-noscope.txt"`, then `grep -i -E '^(http/|x-oauth-scopes)'
      "$F/lookup-noscope.txt"` and `body "$F/lookup-noscope.txt" | jq -c .errors`. Write down the HTTP status, the
      header `X-OAuth-Scopes`, and each error's `type` and `message`. The pack calls a refusal that (`refuses` in
      `projects.ts`): `type` is `FORBIDDEN` or `INSUFFICIENT_SCOPES`, or the message has "not accessible" or "not been
      granted"; `NOT_FOUND` means "absent". If GitHub's words fit none of these, the cause would read `missing` and not
      `auth`: that is a fix item.
    - `down; unset TOK`. Delete the token on GitHub.

22. A classic token with `read:project` only (new knowledge: the plan says it is not enough).
    - A classic token `check-302-read`, one day, scopes `repo` and `read:project` (not `project`). Type it as step 21.
    - `colt tasks`. Per the code (`projectCheck` in `provider.ts` demands `project` for a classic token) the same
      stale line as step 21 comes, with the same words. Record what you see.
    - Then what GitHub itself allows with that token, by the raw calls (they change nothing): the lookup,
      `gq -f query="$(cat "$F/q/lookup.graphql")" -f owner=<you> -F number=$PN -f field=Status >
      "$F/lookup-readproject.txt"`, and the items, as `items.txt` to `items-readproject.txt`. Then a write, to the value
      the item already has: the mutation as step 19 to `mutation-readproject.txt`. Write down, for each: HTTP status,
      `X-OAuth-Scopes`, errors. If the reads work and the write is refused, `read:project` is enough for a read-only
      board and the pack's rule is stricter than GitHub's: that is the finding, with the words of the refusal. If the
      write works too, say so.
    - `down; unset TOK`. Delete the token on GitHub.

23. An organisation's project, the user-versus-organisation lookup. Skip with "no organisation" if you have none.
    - `ORGPN=$(gh project create --owner <org> --title check-302-org --format json --jq .number)`. On github.com
      give it the Status options `Todo`, `In Progress`, `Done`, `Review`, and switch every workflow off. Add one draft
      `gh project item-create "$ORGPN" --owner <org> --title "org draft" --body d`, and the two issues
      `gh project item-add "$ORGPN" --owner <org> --url https://github.com/<you>/<check-a>/issues/1` and
      `... /<you>/<check-b>/issues/1`. If GitHub refuses an issue of a repository outside the organisation, write
      that down (new knowledge) and use drafts only. Set the Status of the draft to `Todo` on github.com.
    - The board for it: `printf 'sources:\n  github:\n    projects:\n      - { owner: <org>, number: %s }\n'
      "$ORGPN" > "$S/b-org.yaml"`, then `sed -n '/^status_mapping/,$p' "$S/b-main.yaml" >> "$S/b-org.yaml"`, then
      `use b-org`. (A board with no `repos` reads no repository: Decision 5.)
    - Type the full token of step 7 again (`check-302-full`; if the organisation uses SAML single sign-on, authorise
      the token for it on GitHub first: write it down if you had to). `colt tasks`, `stale`, `gl`.
    - Look for: `stale` prints `[]`; `gl` lists `github:<org>/projects/<ORGPN>/draft/<id>` (the draft) and the issues
      you added; the key's owner part is `<org>`. The lookup answer: `gq -f query="$(cat "$F/q/lookup.graphql")" -f
      owner=<org> -F number=$ORGPN -f field=Status > "$F/lookup-org.txt"`, then the user-versus-organisation command
      of step 20 on it: expected `organization` found, `user` not, with `NOT_FOUND` on the path of `user`.
    - `cmpf project-small.json lookup-org.txt fields` (the organisation file). Write down the differences.
    - A write: `colt task "$(key 'org draft')" setStatus done; echo "exit $?"` exits 0 and
      `gh project item-list "$ORGPN" --owner <org> --format json --jq '.items[] | select(.title == "org draft") |
      .status'` prints `Done`. Record the same for an issue of it, if you could add one.
    - `down; unset TOK`. Keep the project for step 24.

24. Fine-grained tokens, with and without access, and an item whose content the token cannot see.
    - Fine-grained tokens are made on github.com (Settings, Developer settings, Fine-grained tokens), each one day.
      A fine-grained token has one resource owner. What GitHub offers for a user-owned project is not known to the
      writer: write down what the page offers.
    - 24a, with access, on the organisation's project (skip with "no organisation" if you have none): a token
      `check-302-fg-org`, resource owner `<org>`, repository access `Public repositories` only, organisation
      permission `Projects` read and write. Type it (as step 21; the look of `gh-uses-the-typed-token` applies).
      `use b-org` is already in place: `down`, then `colt tasks`, `stale`, `gl`.
    - Look for: `stale` prints `[]` (a fine-grained token sends no scopes header, and the pack treats "no scopes" as a
      fine-grained token); `gl` lists `org draft` and not the issues of `<you>`'s repositories (the token cannot see
      their content, so the pack skips the items: `content` is null). This is the hidden-content case: write down
      whether the item is gone, and whether anything on stderr says so. A write: `colt task "$(key 'org draft')"
      setStatus "In Progress"; echo "exit $?"`: exit 0 and the Status changed on github.com, or the refusal words.
      Raw: the headers of `gq` for the lookup, to `lookup-fg.txt`: is `X-OAuth-Scopes` absent or empty?
    - 24b, without access: edit the token on github.com, remove the `Projects` permission (or make
      `check-302-fg-none`, the same without it), type it, `down`, `colt tasks`, `stale`.
      Look for: a stale entry with cause `auth` and the words `the token needs access to the project <org>/projects/
      <ORGPN> (GitHub refused it)` (`projectAccess`, a fine-grained token refused), or cause `missing` and
      `<org>/projects/<ORGPN> was not found: it is not there, or the token cannot see it`. Which one comes depends on
      whether GitHub says `FORBIDDEN` (auth) or `NOT_FOUND` (missing) for a project it hides: write down which, and the
      raw answer (`gq` the lookup again to `lookup-fg-none.txt`, `body ... | jq -c .errors`). If it says `NOT_FOUND`,
      the plan's "auth with a way to fix it" is wrong for this case: that is new knowledge and a fix item.
    - 24c, a user's project: `use b-main` (`down` is in it), a token `check-302-fg-user`, resource owner `<you>`, all
      repositories, every permission the page offers that mentions projects. Type it, `colt tasks`, `stale`, `gl`.
      Record: stale or not, cause and words; the raw lookup to `lookup-fg-user.txt`. Whether GitHub lets a
      fine-grained token reach a user-owned project at all is the finding.
    - `down; unset TOK` after each. Delete each token on GitHub.

25. The inferred statements of `ts-0291-ej` to `ts-0301-qy`, each marked confirmed or wrong. Only `ts-0292-qb` to
    `ts-0297-jv` carry any ("inferred, to check in the owner's live run"); `ts-0291-ej`, `ts-0298-qa` to `ts-0301-qy`
    name none of their own (their parts are checked in the steps listed). Write confirmed, wrong (with what GitHub
    did) or not checked next to each.

    - ts-0292: `X-OAuth-Scopes` is on a classic token's GraphQL answer (steps 19, 21, 22).
    - ts-0292: an error comes in a 200 body, with `type` names such as `FORBIDDEN`, `INSUFFICIENT_SCOPES` and
      `NOT_FOUND` (steps 19, 21, 24b).
    - ts-0292: the rate-limit headers `X-RateLimit-Limit`, `-Remaining`, `-Reset` and the `rateLimit` field names
      (step 19).
    - ts-0292: GraphQL is counted in points, not requests (steps 15, 16, and `items-cost.txt` of step 19).
    - ts-0293: for a user versus an organisation, the other side is null with `NOT_FOUND` (steps 20, 23).
    - ts-0293: a classic token needs `project`, and `read:project` is not enough for the pack (steps 21, 22).
    - ts-0293: a fine-grained token sends no scopes header (step 24a).
    - ts-0293: `GET /user` carries the scopes header when GraphQL does not (step 19, `user.txt`).
    - ts-0293: a fine-grained token refused a project gives `auth` with the access words (step 24b).
    - ts-0294: option names are compared exactly, and `No status` stands for an empty Status (steps 7, 11, and the
      column name on the github.com board).
    - ts-0295: the shapes of `node(id:)`, `items`, `fieldValueByName`, `__typename`, `issueOrPullRequest` and
      `projectItems` (steps 19, 20).
    - ts-0295: a draft's id fits the key pattern, and its version is the item's `updatedAt` (steps 10, 9).
    - ts-0295: an archived item is or is not returned, and hidden content gives a null `content` (steps 14, 24a).
    - ts-0295: the cap of 1000 items for each project (not tested: see Gaps).
    - ts-0296: no `ETag` and no `since` on a GraphQL answer, and the cost of a pass (steps 19, 15, 16).
    - ts-0297: the mutation's and the item's field names (step 19 `mutation.txt`, and step 8).

26. Cleanup, last. Each by its exact path or name. (As `0177/21`; only what differs is written out.)
    - The daemon: `down`; `lsof -t "$S/run/d.sock"` prints nothing; `ps -A -o command | grep -c "[c]ollide-daemon"`
      prints `0` (or only a daemon that is not yours, which you leave); `unset TOK`. Close the app if it is open.
    - Tokens: on github.com delete every token made here: `check-302-full`, `check-302-repo`, `check-302-read`,
      `check-302-fg-org`, `check-302-fg-none`, `check-302-fg-user`.
    - The projects: `gh project delete "$PN" --owner <you>`; `gh project delete "$ORGPN" --owner <org>` (if made).
      `gh project list --owner <you>` shows no `check-302`.
    - The repositories: `gh auth refresh -s delete_repo`, then `gh repo delete <you>/<check-a> --yes` and
      `gh repo delete <you>/<check-b> --yes`, then `gh auth refresh -r delete_repo`.
    - Your sign-in back to what it was: `gh auth refresh -r project`. `gh auth status` lists the scopes you wrote
      down at step 1, no more.
    - The scratch root, with the answers: copy out of `$F` first only what you want to keep for a fix item, then
      `echo "$S"` (check it is `/tmp/c302.<random>`), `chmod -R u+w "$S" && rm -rf -- "$S"`.
    - The leak check of `0177/21` (its last bullet) with `c302` for `c177`. The same tokens are in no file: the
      answers hold headers, and a header never holds a token (the request's header is not printed by `gh api -i`).
      Confirm it before you copy anything out: `grep -r -l -E 'gh[pous]_|github_pat_' "$F"` prints nothing.

#### Results

Record these in the item as owner judgement, with what was awkward. One row for each criterion.

| Criterion | Steps | Result |
| --- | --- | --- |
| Status change reaches github.com in seconds: category, option name; issue, draft (exit, seconds) | 8 | ___ |
| A stale write is a conflict (exit 4) before the write, on an issue and on a draft; github.com unchanged | 9 | ___ |
| Classic without `project`: stale, `auth`, words name `gh auth refresh -s project`; with it, works | 21, 7 | ___ |
| Classic `read:project` only: pack result, and what GitHub allows for read and for write (new knowledge) | 22 | ___ |
| Fine-grained with access and without: cause, words, header, write; user versus organisation project | 23, 24 | ___ |
| The draft's key fits the pattern (the id GitHub gave); the draft shows untrusted in the app | 10, 12 | ___ |
| The unmapped option: own column in `backlog`, no category write sets it, the Queue names the fix | 11, 12, 13 | ___ |
| Poll cost: small project (items, drafts, pages, points per poll, time); large project (the same) | 15, 16 | ___ |
| The interval chosen from the figures (`P`, `L`, `s`, `I`), and the follow-up line | 17 | ___ s |
| Fixtures: per file same or the differences; names; headers; rate-limit form; draft id | 18-20 | ___ |
| The user-versus-organisation lookup and how GitHub words a missing scope | 20, 21, 23 | ___ |
| Each inferred statement of `ts-0292` to `ts-0297`: confirmed, wrong or not checked | 25 | ___ |
| Archived listed or not; content the token cannot see; an item leaving the project (delay) | 14, 24a | ___ |
| Cleanup: what was left, if anything | 26 | ___ |

#### Gaps

- The pack keeps no debug log of its requests (the only line it writes on stderr is the `last-reconcile` one in
  `watch.ts`). The item's measurement says to read it "if it has one, else count from the interval and time": steps 15
  and 16 therefore count by pages and take `used` from GitHub's own `rate_limit` before and after, and the time of a
  poll is `gh`'s for the same query, not the daemon's.
- The pack's queries do not ask for `rateLimit`; it reads the three `X-RateLimit-` headers only. Step 19 captures both
  forms so you can compare them with each other and with `api.ts`.
- `SET_STATUS` is not exported from `project-write.ts`, so step 18 copies its text. If the file changes, the copy is
  stale.
- The `gh project` subcommands and flags (`create`, `item-create`, `item-add`, `item-edit`, `item-archive`,
  `item-delete`, `field-list`, `item-list`, `view`, `delete`) are from the writer's memory, not from the code.
  Their output field names (`.items[].status`, `.content.type`, `.id`) are the same.
- The `node` import of the pack's `.ts` source (step 18) was not run.
- Whether `comment` on a draft reaches the pack or is refused by core first (step 8, optional).
- Whether core reads `setStatus Review` as the option's name or as the category `review` (step 8). The pack compares
  exactly, so `Review` is the option and `review` the category.
- Step 14: whether an item that leaves a project is seen by the project pass, the repository poll or only the
  reconcile. The delay is the finding.
- The Queue card has no CLI: step 12 needs the app, and so does the dismissal. The app was not run.
- Whether GitHub lets a fine-grained token reach a user-owned project at all (step 24c), and whether it lets an
  organisation's project hold an issue of a repository outside the organisation (step 23). The hidden-content case
  (24a) depends on the second.
- The 1000-item cap is not tested: the way to reach it is 1000 `item-create` calls, an hour of secondary-limit care.
  The cap and its wording are `MAX_ITEMS` in `project-items.ts`.
- A default workflow of a new project may set a Status when an item is added; step 5 turns them off and checks
  `no value` stays empty, but the setting is on github.com and its menu may differ.
- The GraphQL limit belongs to the account, so every other tool signed in as `<you>` spends the same budget during
  steps 15 and 16. A stray reading makes the point count too large, not too small.
- Whether a `board.yaml` change needs a daemon restart is not known: `use` ends with `down`, so a restart is always
  done. The setting changes of `config set` restart only the provider.
- `ts-0177-hd` step 8 writes `col task <key> done`. The command line in `host/src/task_cli.rs` is
  `collide task <id> <op> [<value>]` with the op a name from the kind, so this list writes
  `colt task <key> setStatus done`. If `done` alone works as a shorthand, the writer did not find it.
