---
id: sp-0012-oq
alias: S15
kind: spike
status: concluded
title: "S15: guardrail open questions, measured"
owners: []
links: []
---
# S15: guardrail open questions, measured

- **Date:** 2026-12-02
- **Spike:** the measurements the owner asked for on open questions 12 to 25 of the uncommitted revision 36 draft
  (`IMPLEMENTATION_PLAN.md`, run guardrails). It decides nothing: each experiment ends with an "evidence for open
  question N" line, and the owner decides. No plan file is edited.
- **Alias:** `S15` was free (`grep -w S15 IMPLEMENTATION_PLAN.md` found nothing).
- **Reproduction:** this folder (`README.md` lists the scripts). Raw captures are in the git-ignored `work/` and `out/`.
- **Cost:** none. No `claude`, no `collide` CLI, no network, no downloads, no installs.
- **Disk:** `df -h $HOME` showed 14 GiB free before and 11 GiB after (E5's clone and install, E4 and E8 scratch work);
  the 6 GiB stop line was never near. The scratch folder was removed at the end (see "Cleanup").

Labels: **measured** (the observation is named), **inferred** (reasoned from measurements or from strings in the
installed binary, not observed here), **unmeasured** (not checked).

## Versions and conditions

| Item | Version |
| --- | --- |
| macOS | 26.3.1 (25D771280a), arm64 |
| claude | 2.1.333 (native Mach-O; strings only, never run) |
| git, node, pnpm, cargo | 2.50.1 (Apple Git-155), v24.18.0, 12.21.0 (it ran the repo's pinned 11.17.0 in E5), 1.98.0 |
| `sandbox-exec` | `/usr/bin/sandbox-exec`, S14's `scripts/sb/base.sb` as the profile where a profile is named |
| Data | the owner's Collide data folder, read-only: 17 run records (all one phase, `build`), 81 permission requests |

The two repos are Collide and the owner's local copy of the second repo, written here as "Orchard (stand-in)".

## E1. Replay the real permission asks against the draft's rules

### What the data is (measured)

- Format checks. A run's `stdout.log` holds stream-json with `control_request` / `can_use_tool` lines (81 over the 17
  runs, matching the 81 "asks permission" lines in `daemon.log`, whose stamp is within 1 s of the request's journal
  stamp, median 32 ms). The `tool_use` blocks give every Bash call, so calls that never asked are countable. Each
  run's shim `journal` holds the host's `control_response` (`behavior`, `updatedInput`): E2 uses it.
- Every one of the 81 asks was **allowed**; none was denied; none went unanswered.
- Tools asked about: 70 Bash, 10 Edit, 1 Write. The draft's "Allow for this run" is written for Bash; the 11 file-tool
  asks are outside it (all in two runs; the three dogfood runs had none).
- Which repo (measured for 4 runs, inferred for the rest). A run's worktree still on disk shows its repo in its `.git`
  file: 4 runs are Orchard (stand-in) worktrees. Those four are the owner's early probe runs (write a document, an
  `echo`, a `sleep`, a timing test), 15 asks. The store's board table ties 8 runs to Collide checkouts (the owner's
  checkout, an earlier copy, two test clones); five more runs belong to no board and made no ask. So "both repos" is
  true of the data, but the Orchard asks are probes, not a build task: the build workload is Collide's.
- The three dogfood runs of 2026-11-30 are `run-1796173885693-0`, `run-1796183856325-1` and `run-1796184890165-2`:
  33 asks, 33 allowed, on 34 Bash calls (so 97% of Bash calls asked). A fourth Collide run
  (`run-1794991783994-2`, a real build task) asked 33 times too (23 Bash, 10 Edit).

### How the rules were applied (judgement calls named)

`scripts/guard.py` is a pure classifier, written from the draft's 0.3 text. Where the draft says "and the like" or
"known global options" I chose; each choice is a line in the script and the ones that matter are here.

- **Key** (what "Allow for this run" would cover): the program alone, or program plus first subcommand for `git gh
  npm pnpm yarn cargo go uv pip docker kubectl`, after global options. I accepted only value-less globals
  (`--no-pager`, `--silent`, `--offline`, `--locked`...); any other option before the subcommand (`pnpm --filter x
  test`, `git -C . status`) is "unknown option", so not plain. So `pnpm run` is one key for every script.
- **Plain, Stage 3e as written** (`3e`): one simple command; no metacharacter outside spaces and plain quotes (a
  backslash or `!` inside quotes counts, a `2>&1` counts); no `~` or glob; no absolute path, `..`, or option value
  starting `/`, `~`, `..`; no variable assignment; no `/` in the program word; no program that runs programs (`sh env
  xargs sudo ssh open npx time timeout nohup nice watch eval exec`, `npm exec`, `pnpm exec`, `pnpm dlx`, an
  interpreter's inline flag or a script on stdin); no command-carrying option; `cd` and `ln` never covered; a
  `blocked_path` outside the run's folder makes it not plain.
- **Plain, Stage 3g's subset as written** (`3g`): the same, but simple commands joined by `&& || ; |` and newline are
  allowed when every part is plain, redirects only to `/dev/null`, a descriptor or a path inside the run's folder,
  and `$`, backtick and unquoted metacharacters still disqualify. A heredoc is not in that list: not plain.
- **A what-if, `3gx`** (not in the draft): 3g plus a `cd` or an absolute path that stays inside the run's folder,
  and a heredoc into a program that is not an interpreter. It shows what the observed `cd` habit costs.
- **A ceiling, `free`**: ignore plainness entirely; every part of a command gets a key; only the never-list still asks.
  No design that keys by program can do better than this.
- **A command-rewriting hook**: the measuring machine has a user-level `PreToolUse` hook that rewrites commands to
  `<wrapper> <tool> ...`; a user may have no such hook. 11 asks arrive in that form, as `<wrapper> git status ...` or
  `<wrapper> cargo ...` (the run line loads the user's settings). I unwrapped `<wrapper> <tool>` to `<tool>` for keys
  and the never-list; the wrapper's own subcommands are keyed `<wrapper> <sub>`. Without unwrapping, a prefix rule
  written for `git push` would not match `<wrapper> git push` (**inferred**: no push occurs in the data, so
  the counter `never_if_wrapped_unseen` is 0; I constructed the form by hand and the classifier agrees).
- **Never-list**: the draft's list in 0.3, plus open question 19's additions in a separate counter: those it
  recommends (pushes and publishes, `git credential`, `git maintenance`, `kubectl` writes, `git branch -f/-D`) and
  those it names but recommends leaving (`git reset --hard`, `git clean`).
- **Runs code**: `pnpm` (any subcommand but a short read-only list), `yarn`, `npm run|test|build|install|exec`,
  `cargo build|test|check|run|clippy|bench|doc|install`, `go build|test|run|vet`, `make`, `npx`, `vitest`, `tsc`, a
  script run by `node`, `python`, `bash`, `./x`. Inline scripts (`python3 - <<EOF`, `node -e`) are counted
  separately: the code is in the command the person is shown.
- Not measurable here (**unmeasured**): where a program resolves on the run's `PATH`, and paths through links the agent
  made, because the worktrees are gone. These could only make more commands not plain.

### Results (measured over 81 asks; Bash-only figures are over 70)

Asks per run, all runs that asked (the other ten runs made no ask):

| Run | Repo | Asks | Bash asks | Bash calls | no ask | Plain 3e | Plain 3gx | Per-key asks 3e/3g/3gx/free |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1794988754212-0 | Orchard | 12 | 11 | 11 | 0 | 0 | 5 | 12 / 12 / 11 / 10 |
| 1794990220187-1 | Orchard | 2 | 2 | 2 | 0 | 1 | 2 | 2 / 2 / 2 / 2 |
| 1794991040805-1 | Orchard | 1 | 1 | 1 | 0 | 0 | 1 | 1 / 1 / 1 / 1 |
| 1794991783994-2 | Collide | 33 | 23 | 23 | 0 | 0 | 10 | 33 / 33 / 29 / 24 |
| 1796173885693-0 | Collide (dogfood) | 18 | 18 | 19 | 1 | 0 | 5 | 18 / 18 / 17 / 14 |
| 1796183856325-1 | Collide (dogfood) | 5 | 5 | 5 | 0 | 0 | 3 | 5 / 5 / 5 / 5 |
| 1796184890165-2 | Collide (dogfood) | 10 | 10 | 10 | 0 | 0 | 6 | 10 / 10 / 7 / 7 |
| **Total** | | **81** | **70** | **70 + 10** | **10** | **1** | **32** | **81 / 81 / 72 / 63** |

("Bash calls" counts every `tool_use`; the ten that never asked are one-command probe runs and one dogfood call, so
**80** Bash calls in all. "Asks if one allow per key" counts the 11 file-tool asks as asks that always remain.)

Totals by scenario:

| Scenario | All 81 asks | Dogfood 33 | Collide 66 | Orchard 15 |
| --- | --- | --- | --- | --- |
| Allow once, today | 81 | 33 | 66 | 15 |
| One allow per key per run, 3e as written | 81 | 33 | 66 | 15 |
| One allow per key per run, 3g as written | 81 | 33 | 66 | 15 |
| One allow per key per run, 3gx what-if | 72 | 29 | 58 | 14 |
| One allow per key per run, free ceiling | 63 | 26 | 50 | 13 |
| Allows kept across runs on a board, 3e / 3g | 81 | 33 | 66 | 15 |
| Allows kept across runs on a board, 3gx | 66 | 25 | 54 | 12 |
| Allows kept across runs on a board, free ceiling (upper bound) | 54 | 19 | 43 | 11 |

Not plain (Bash asks): under 3e **69 of 70 (99%)**; under 3g **64 of 70 (91%)**; under 3gx 38 of 70 (54%). For the
three dogfood runs: 33 of 33 (3e), 31 of 33 (3g), 19 of 33 (3gx).

Why (Bash asks, a command can have several reasons):

| Reason | 3e, all 70 | 3e, dogfood 33 |
| --- | --- | --- |
| compound (`&&`, `;`, `\|`, newline) | 68 | 33 |
| starts with `cd` (`cd` is never covered) | 60 | 28 |
| absolute path | 56 | 23 |
| metacharacter (`$`, `(`, `>`, `&`...) | 55 | 25 |
| backslash or `!` inside quotes | 23 | 9 |
| glob or `~` | 16 | 4 |
| runs other programs (`npx`, `pnpm exec`, `timeout`) | 13 | 7 |
| inline script (`python3 - <<EOF`) | 7 | 7 |
| `..` argument | 7 | 6 |
| unknown option before the subcommand | 5 | 4 |

The leading `cd` (`scripts/cdstats.py`, counts): 59 of 70 Bash asks start with `cd`; 31 `cd` to the worktree root by
absolute path, 22 to a subfolder of it by absolute path, 4 to a relative subfolder, 2 elsewhere. 68 of 70 are
compounds. 11 have a heredoc (10 in the dogfood). Under 3g the remaining blockers are the `cd` and the absolute path;
under 3gx they are interpreter and runner commands (`python3 -`, `npx`, `pnpm exec`, `timeout`), globs, `$`.

Agent-written code (Bash asks): 20 of 70 (29%) run code from files the agent could have written (`pnpm`, `cargo`,
`npx`...); the dogfood: 12 of 33 (36%). Another 7 run an inline script visible in the command (all dogfood), so
22 of 70 (31%) either way. Of the 32 asks that are plain under 3gx, 1 runs files-code. Not counted in these: `git
commit`, which can run a hook the agent wrote.

Never-list: **0 hits in 80 Bash calls** (70 asked, 10 not), for the draft's list, for open question 19's recommended
additions and for the two it would leave (`git reset --hard`, `git clean`). So no false positive and no true
positive: the data cannot test the list's precision. The runs were told not to push, and none did; no `git push`,
`git config`, `git worktree`, `gh`, `docker`, `kubectl`, publish, or pipe into a shell appears.

A read-only ceiling (not in the draft): 27 of 70 Bash asks (10 of 33 in the dogfood) are made only of read-only
programs (`cat sed head tail grep ls wc cut sort`, `git status|log|diff|ls-files`, the wrapper's read-only
subcommands, `cd`), with no redirect and no heredoc. These asked only because of the compound or the `cd`.

### Phases and roles (open question 22)

All 17 runs have exactly one phase (`build`) and one role (the builder). **Whether a later role would ask for keys an
earlier role had been allowed is unmeasured: no run has a second role.** What the data does give: the distinct keys a
run's offered asks need under 3gx, which bound what a fresh role would ask again if it needed the same ones: 15, 2, 2,
13, 10, 7 and 7 for the seven runs that asked (median 7), against 12, 2, 1, 33, 18, 5 and 10 asks. (**Inferred** upper
bound for the cost of "ask once more per role": about a third to a half of a build run's asks, if the reviewer
needed the same keys, which a reader would not.)

### Evidence for open questions (E1)

- **Open question 21** (allow for a run before containment): the draft's Stage 3e as written would have offered
  "Allow for this run" on 1 of 70 Bash asks (3g: 6); the three dogfood runs would have asked 33 times, as today. The
  friction that started it is not removed by the rules as written, because the agent's commands are compounds that
  begin with `cd <absolute worktree path>`. With a `cd` inside the worktree, absolute paths inside it and heredocs
  accepted (3gx), the dogfood asks fall from 33 to 29, and to 25 if allows last across runs; even ignoring plainness
  altogether the floor is 26 and 19 (**measured**, a count over this one owner's three runs). The "pnpm test twice"
  example in the success criteria is not the shape of these asks. Also measured: 20 of 70 asks
  (29%) run code the agent can write, so most of what a key would cover is not read-only; and the 27 asks that are
  purely read-only are the ones keyed allows would not need if reads were allowed another way.
- **Open question 19** (what else the never-list holds): 0 hits in 80 Bash calls for the draft's list and for every
  addition, so no false positive here (and no catch). The one surprise is the rewriting hook: a command it rewrites
  arrives as `<wrapper> <tool> ...`, which a prefix rule on the unwrapped form misses (**inferred**).
- **Open question 12** (what "no person is present" means): see E2. E1 adds that the runs the person answered were
  answered every time (81 of 81 allowed), so a refusal would have refused only asks the person approved.
- **Open question 22** (allow spans phases and roles): unmeasured; no run has a second role (see above).

## E2. Time to answer an ask

**Where it is timed (measured):** the shim journal (`runs/<run>/<phase>/journal`) is a framed log: eight bytes of
sequence, eight of time in nanoseconds since the epoch, one byte of direction (0 to Claude, 1 from Claude), four of
length, then the JSON line. A `control_request` frame (direction 1) and the `control_response` frame with the same
`request_id` (direction 0) give the latency from the shim's receipt to its write of the answer, so the person's time
plus the app's. `daemon.log` has only the "asks permission" line, no answer line.

**Result (measured, 81 asks, every one answered):**

| Set | n | Median | p90 | Max | Min |
| --- | --- | --- | --- | --- | --- |
| All asks | 81 | 8.8 s | 31.2 s | 248.0 s | 1.2 s |
| Dogfood (3 runs, 2026-11-30) | 33 | 10.2 s | 45.3 s | 76.1 s | 2.2 s |
| Not dogfood | 48 | 7.3 s | 22.0 s | 248.0 s | 1.2 s |
| Bash asks | 70 | 9.3 s | 32.9 s | 248.0 s | 1.2 s |
| File-tool asks (Edit, Write) | 11 | 4.3 s | 11.4 s | 29.8 s | 1.5 s |

Asks answered after more than T seconds (all / dogfood): 10 s: 33 / 17; 30 s: 10 / 7; 60 s: 4 / 2; 120 s: 2 / 0;
300 s: 0 / 0. Buckets: under 2 s 3; 2 to 5 s 21; 5 to 15 s 40; 15 to 30 s 7; 30 to 60 s 6; 60 to 300 s 4.
Command length and latency, dogfood: Spearman 0.10 (n=33): longer commands were not read measurably longer.

**Would a time-out have refused asks the person was still reading?** Whether the person was reading or away cannot be
told from this data (**unmeasured**). What can be said (**measured**): a 30 s rule would have refused 10 of 81 asks
(7 of 33 in the dogfood) and a 60 s rule 4 (2); **every one of those was answered allow.** The two answers over 120 s
were in probe runs where the owner was testing a daemon restart. Only a time-out above the 248 s maximum would have
refused none.

**Evidence for open question 12:** a time-out trigger for "no person present" would have refused, in this sample,
between 5% (60 s) and 12% (30 s) of asks that the person went on to allow; a presence flag set at launch refuses none
of them. The data does not say how long an unattended run waits, only that people here answer in about ten seconds
when present and sometimes much longer.

## E3. Can Seatbelt nest (open question 15, option b)

`scripts/e3.sh`, with S14's `base.sb` as the outer profile and `(version 1)(allow default)` as the inner one.

**Result (measured):**

- outer `base.sb` > `sandbox-exec -f inner.sb /bin/echo ok` (direct child) / rc 71, `sandbox-exec: sandbox_apply:
  Operation not permitted`
- outer `base.sb` > `sh` > `sh` > `sandbox-exec` inner (two levels deep) / rc 71, the same line
- no outer, inner alone (control) / `ok`
- outer is `(allow default)` only, inner trivial (control) / `ok`
- outer `(allow default)` plus any one of: `deny file-write*`, `deny network*`, `deny file-read*` of a folder, `deny
  process-fork`, `deny sysctl-write` / rc 71, the same line each time
- outer `(allow default)(deny network*)(allow network*)`, or the same for `file-write*` / `ok` (the profile denies
  nothing)
- `sandbox_init` (libsandbox, called from a python child) under `base.sb` / `sandbox initialization failed: Operation
  not permitted` (control without an outer: rc 0)

So a process under any profile that still denies something cannot apply a second one, whether by `sandbox-exec` or by a
direct `sandbox_init` call, at any depth. I tried three further things before stopping (a deny-only-writes outer, adding
a write allowance for the temp folder, and an `(allow file-issue-extension)` rule); none changed it. The system log
names
the
denial `forbidden-sandbox-reinit` (the `sandbox-exec` process, seen in `log show`).

**Does Claude Code's macOS sandbox use `sandbox-exec`? (inferred, from strings in the installed binary; `claude` was not
run).** The binary contains an argument list built as `env ... /usr/bin/sandbox-exec -p <profile> <shell> -c <command>`,
a log line `[Sandbox macOS] Applied restrictions - network: ..., read: ...`, and an error pattern whose named groups
include `nested` for exactly `sandbox-exec: sandbox_apply: Operation not permitted` (beside `refused`, `vague` and
`aborted`). So Claude's own sandbox is `sandbox-exec` and its code already knows this nesting failure by name. What it
does on seeing it (runs the command unsandboxed, fails the call, or turns itself off) is **unmeasured**.

**Evidence for open question 15:** option (b), "turn on Claude's own sandbox inside Collide's to hide the credential
from Bash", cannot work by nesting on macOS as measured: once Collide's profile is applied to the `claude` process
tree, Claude's per-command `sandbox-exec` fails to apply. The measurement does not say what Claude does then. Only one
of the two sandboxes can wrap a given process tree here.

## E4. Warm builds with the toolchain caches read-only (open question 24)

`scripts/e4.sh`. Profile: S14's `base.sb` (writes only to the temp worktree and `TMPDIR`; reads open; no network). The
caches `~/.cargo/registry`, the pnpm store and `~/.npm` are readable and not writable under it. `CARGO_TARGET_DIR` was
inside the temp folder. Sizes (`du`, totals only): `~/.cargo/registry` 1.4 GiB (cache 207 MiB, index 61 MiB, extracted
sources 1.2 GiB); pnpm store `v11` 14 GiB (22.5 GiB with the older `v3` and `v10` stores beside it); `~/.npm` 14.1 GiB;
pnpm's metadata cache 2.7 GiB.

**(a) cargo, offline (measured):**

- tiny crate with one dependency already extracted in `registry/src` (`itoa`), `cargo build --offline`, `~/.cargo`
  read-only / **works**; the binary ran and printed `42`; nothing under `~/.cargo` changed
- same, what cargo tried to write / denials (non-fatal): `file-write-data ~/.cargo/.package-cache` (its lock file) and
  `file-write-xattr ~/.cargo/registry`; cargo went on without them
- a dependency that is in `registry/cache` but not yet extracted into `registry/src` (`cc 1.4.5`), read-only /
  **fails**, rc 101: `failed to unpack package 'cc v1.4.5'` ... `failed to create directory
  '~/.cargo/registry/src/<index>/cc-1.4.5'` ... `Operation not permitted (os error 1)`

76 of the 400 cached crates on this machine are not extracted yet. I did not repeat the failing case with a writable
registry: that would extract into the person's real cache. (One earlier run with `~/.cargo/registry` and
`.package-cache`
writable built the `itoa` crate and wrote nothing, since it was already extracted.)

**(b) pnpm, offline (measured; pnpm 12.21.0, a Rust build whose store index is SQLite):**

- `pnpm install --offline`, store read-only / **fails**: `ERR_PNPM_STORE_DIR_OPEN_OPERATION_LOCK` ... `Failed to open
  the store operation lock at "pnpm-store-operation-locks": Operation not permitted` (it wants
  `/private/tmp/pnpm-store-operation-locks-*`)
- + allow that one `/tmp` lock file / **fails**: `Failed to fetch tarball for clsx@2.1.1 ... in offline mode: snapshot
  not present in local store` (the same install outside the sandbox finds it; **inferred**: pnpm's probe file next to
  the store was denied, so it fell back to another store location)
- + allow `~/Library/pnpm/_tmp_*` (probe files) / **works**; `node -e "typeof require('clsx')"` printed `function`
- installed files' link count / 1 for all 10 files: a copy or APFS clone, not a hard link into the store

Writes pnpm tried and was denied while it still succeeded (non-fatal): the store's `index.db`, `-wal` and `-shm`, its
`projects/` registry entry, `lockfile-verified.jsonl` in its cache, and a `dir-clone-cache` probe. Three allowances
tried for the first two failures, a fourth for the third; so more than the three attempts I usually allow, because each
attempt found a new, distinct cause.

**Not measured:** `~/.npm` (nothing here used `npm`); a cold cache with the network proxy of Stage 3f; `cargo` with a
build script (the tiny crate has none); a poisoned entry (the write denials are the measurement of the wall).

**Evidence for open question 24:** a fourth option exists and works while warm: shared caches **readable and not
writable**. A warm cargo build needs no write to `~/.cargo`; a warm pnpm install needs two small write allowances
(one `/tmp` lock file, `~/Library/pnpm/_tmp_*` probe files) and the store itself stays read-only, so a poisoned entry
cannot be written by the run (the write denials show it). It fails on a miss: a crate not yet extracted (76 of 400
here) or a package not in the store, which needs a writable cache or the network. The pnpm result is tied to pnpm
12.21.0 here; the repo pins 11.17.0, which E5 ran with the same two allowances.

## E5. Do Collide's own tests run under the profile (open question 13)

`scripts/e5.sh`, `scripts/e5b.sh`. `git clone --local` of the repo into the temp folder (no `git worktree add`); outside
the sandbox `pnpm install --offline --frozen-lockfile` (261 packages, 1.1 s; it switched to the repo's pinned pnpm
11.17.0 from pnpm's own store with no network); inside the profile, with `TMPDIR` in the temp folder.

**One file, `app/test/filters-keys.test.ts` (measured):**

- `pnpm exec vitest run test/filters-keys.test.ts` / **fails**: `ERR_PNPM_STORE_DIR_OPEN_OPERATION_LOCK` ... `lock the
  package-manager engine store`
- same, + the two pnpm allowances from E4 / passes, 6 of 6 tests (205 ms)
- `./node_modules/.bin/vitest run ...`, nothing added / **passes**, 6 of 6 (136 ms)

With the two allowances pnpm still logged denials that did not stop it: `pnpm-dir-locks-*` in `/tmp`, an engine lock
under `~/Library/pnpm/package-manager-store/`, an npm debug log under `~/.npm/_logs`, and a `forbidden-exec-sugid` from
a
`bash` child (a setuid program it tried to run).

**The whole `app/` vitest suite (measured, one run each):**

- outside any sandbox / 78 files, 1936 tests pass, 12 s
- inside `base.sb`, nothing added / 77 files pass; 1 file fails, 3 tests (1933 of 1936 pass), 19 s
- the failing file, with `(allow network-bind (local ip "localhost:*"))` and `(allow network-inbound (local ip
  "localhost:*"))` added / 18 of 18 pass

The three failures are one test file that starts a local HTTP server: `Error: listen EPERM: operation not permitted
127.0.0.1`. S14's `base.sb` lets a process connect out to the loopback address but not listen on it.

**Not measured:** cargo (skipped: the disk was 99% full), Playwright (a browser), the repo's `vitest` run through
`pnpm run test:unit`, and any test that needs the network. Whatever else a gate needs beyond the profile for those is
unknown.

**Evidence for open question 13:** Collide's own unit tests run under the profile: 1933 of 1936 with nothing added, all
1936 once loopback listening is allowed. What a gate needs beyond the write wall is small and listable: a loopback
`bind` and `inbound` allowance, and (only if the gate goes through `pnpm`) the two pnpm allowances; running the tool's
binary directly needs neither. This shows the "gate under the run's profile" recommendation is workable for a JS unit
gate here. It says nothing about cargo or browser gates.

## E6. How often "runs code later" files change (open question 18)

`scripts/e6.py`: `git log --no-merges --name-only` (read-only), per repo. A commit counts once per pattern. The
Orchard (stand-in) path is not printed. "Agent-run" commits are those whose author time falls inside a run's start to
end window from `daemon.log` (plus or minus 5 s) on any ref of the repo: **inferred** attribution, small samples.

| Pattern | Collide (587 commits) | Orchard (stand-in) (11,530) | Agent-run: Collide (5) | Agent-run: Orchard (1) |
| --- | --- | --- | --- | --- |
| `package.json` (any folder) | 19 (3.2%) | 182 (1.6%) | 0 | 0 |
| ... of which the `scripts` object changed | 16 (2.7%) | 90 (0.8%) | 0 | 0 |
| `Makefile` | 0 | 0 | 0 | 0 |
| `.envrc` | 0 | 0 | 0 | 0 |
| `.vscode/tasks.json` | 0 | 1 | 0 | 0 |
| `.github/workflows/` | 6 (1.0%) | 78 (0.7%) | 0 | 0 |
| `.husky/` | 0 | 0 | 0 | 0 |
| `.pre-commit-config.yaml` | 0 | 0 | 0 | 0 |
| `build.rs` | 5 (0.9%) | 0 | 0 | 0 |
| `Cargo.toml` | 24 (4.1%) | 0 | 0 | 0 |
| **Any of the nine** | **41 (7.0%)** | **235 (2.0%)** | **0** | **0** |
| Any except `package.json` and `Cargo.toml` | 11 (1.9%) | 78 (0.7%) | 0 | 0 |

The latest 500 commits: Collide 29 (5.8%) touch any, 7 (1.4%) any except the two; Orchard 2 (0.4%) and 0.
Median files per commit: Collide 1, Orchard 2, agent-run (Collide) 3.

**Evidence for open question 18:** a review note on these files would fire on about 2 to 7% of commits, and on
about 1 to 3% if it is limited to a changed `package.json` `scripts` object and the non-manifest files; it fired on
none of the six agent-run commits. That is rare enough to carry meaning in these two repos, with two cautions:
`Cargo.toml` and `package.json` are most of the Collide hits (30 of 41), and most of those are dependency edits, not
scripts, so a note keyed on the file name alone is noisier than one keyed on a changed `scripts` object or a build
script. Six agent commits is too few to say how often an agent touches them.

## E7. SSH use (open question 23)

- Remote protocol (measured, `git config --get remote.origin.url`, reduced to the scheme): Collide **https**; Orchard
  (stand-in) **https**. Each has one remote and no `url.*.insteadOf` rewrite and no `core.sshCommand`.
- Both repos set `credential.helper` to `osxkeychain` (measured). **Inferred:** an https fetch from an agent's Bash
  would call the keychain helper, which matters to open question 15's keychain allowance; not tried (it needs the
  network and the keychain, and `security` is off limits here).
- Commands needing `SSH_AUTH_SOCK` among the 80 Bash calls of E1 (**measured**): **0**. No `ssh`, `scp`, `sftp`; no
  `git fetch`, `pull`, `push`, `clone`, `ls-remote` or `remote` at all (also 0 for the https form).
- `SSH_AUTH_SOCK` is set in the owner's shell (measured here, by name only).

**Evidence for open question 23:** in this data no agent command needs SSH, and both repos fetch over https, so
stripping `SSH_AUTH_SOCK` costs nothing measured. The data covers two repos and three dogfood runs that were told
not to push; a repo with an ssh remote would lose a fetch.

## E8. Deny reads by default (open question 25; time-boxed to 30 minutes)

`scripts/e8.py` (the iteration), `scripts/e8b.py` (the coarsened list, the checks). Profile: S14's `base.sb` (writes
only to the worktree and `TMPDIR`, no network but loopback) plus `(deny file-read*)`, `(allow file-read-metadata)`
everywhere (stat only; names, not contents), and read allows. Cases: `git status`, `git add` and `commit`, `node -e`,
`pnpm run <script>`, and E4's offline cargo build. Denials came from `log show --predicate 'sender == "Sandbox"'`.
The time-box held: the loop took 4 minutes of run time and the debugging after it about 20.

**The first pass (measured):** seeded with 8 system subpaths (`/usr /bin /sbin /System /Library /private/etc /dev
/private/var/db`), 6 toolchain subpaths (`~/.cargo`, `~/.rustup`, node's install folder, `~/Library/pnpm`, `~/.npm`,
`~/Library/Caches/pnpm`), the worktree and `TMPDIR`. The loop then took 20 rounds and found 39 more paths: 33 under
`/opt/homebrew` (the dynamic libraries of a Homebrew `node`, one per round, because the loader reports one missing
library per run), `~/.npmrc`, `/` itself, and a cache file of Apple's `xcrun` shim. `node -e`, `pnpm run` and the cargo
build passed; both git cases failed with rc 128.

**The coarsened list that passes all five cases (measured, `e8b.py`):** 22 read allows, plus `file-read-metadata`
open and `file-map-executable` for `/usr /System /bin`:

- system / 8 subpaths, as above
- toolchain / `~/.cargo/bin`, `~/.cargo/registry`, `~/.rustup`, node's install folder, `~/Library/pnpm`, `~/.npm`,
  `~/Library/Caches/pnpm` (7)
- Homebrew and others / `/opt/homebrew/Cellar`, `/opt/homebrew/lib/node_modules/pnpm`, `/opt/homebrew/etc/openssl@3`,
  `/` (the folder entry only), `~/.gitconfig` (5)
- run / the worktree and `TMPDIR` (2)

Nothing else was needed. The seeds were not shrunk: how small the system and toolchain rules can be is **unmeasured**.

**Surprising (measured):**
- **git needs `~/.gitconfig`.** Denied, git does not warn: it dies, `fatal: unable to access '~/.gitconfig': Operation
  not permitted`, rc 128. So the person's global git configuration (name, email, any aliases, credential helper, URL
  rewrites) is readable by the agent under any profile that runs git. `~/.config/git/ignore` and `~/.zshrc` are not
  needed (git only warns about the first).
- **Not needed:** `~/.npmrc` (pnpm ran without it, though pnpm looked for it), the whole of `~/.cargo` (only `bin` and
  `registry`; this machine's `~/.cargo` holds no credentials file, so the credentials-file reason is **inferred**).
- **The Homebrew dependency walk** took 17 dylibs and 20 rounds. A fixed list in Collide would not fit another
  machine's node (an nvm, a Volta or a system node would differ): the paths are machine-specific (**inferred**
  from this one machine).
- **Apple's `git` shim (`/usr/bin/git`) writes an `xcrun_db` cache file into the per-user system temp folder.** With
  reads open the write is denied and git carries on; with reads denied it did not stop git once `~/.gitconfig` was
  allowed either (the xcrun allowance in `e8b.py` turned out unnecessary).
- Negative checks (measured, `dd` open of the file): `~/.ssh/known_hosts`, `~/.zshrc`, `~/.config/git/ignore` and
  `~/.cargo/env` are **readable under `base.sb` and denied under the strict profile**; `~/.gitconfig` is readable in
  both. (`~/.aws/config` does not exist here.)

**Evidence for open question 25:** denying reads by default is workable for git, node, pnpm and an offline cargo build
here, with a list of 22 rules, so "denying reads breaks toolchains" (the draft's inference) is not what happened for
these five commands. The cost is a per-machine list (the `node` libraries) and two reads that stay open on purpose:
`~/.gitconfig` for git and the whole system tree. It was tested on one machine with Homebrew node, with no agent in
the loop and without the Claude process or its own reads (its config folder, the keychain) which the plan's Stage
3f measures separately.

## Evidence summary by open question

- 12 no person present: A 30 s or 60 s time-out would have refused 12% or 5% of asks the person then allowed; 0 asks
  over 300 s; E2
- 13 gates under containment: Collide's unit suite: 1933 of 1936 pass under the profile; all pass with loopback
  listen; `pnpm exec` needs 2 allowances, a direct binary none; E5
- 15 option (b) nesting: `sandbox-exec` inside a profile with any deny fails: `sandbox_apply: Operation not
  permitted`; Claude's own sandbox is `sandbox-exec` (inferred); E3
- 18 runs-code files: 2 to 7% of commits touch them; 0 of 6 agent commits; manifests are most hits; E6
- 19 never-list: 0 hits in 80 calls (no false positive, no catch); a rewriting hook's wrapper hides a prefix match
  (inferred); E1
- 21 allow before containment: As written the rules offer an allow on 1 of 70 Bash asks; the dogfood asks stay 33; the
  floor is 26 (19 across runs); E1
- 22 roles: Unmeasured: one role in every run; at most 2 to 15 keys per run to re-ask; E1
- 23 SSH_AUTH_SOCK: 0 of 80 commands need it; both remotes are https; E7
- 24 caches: A fourth option works while warm: shared, read-only, with two small pnpm allowances; fails on a miss; E4
- 25 reads: A 22-rule deny-read profile runs git, node, pnpm and cargo; git needs `~/.gitconfig`; E8

Questions 14, 16, 17, 20 and 26 were not in the experiment list and are untouched.

## Refused, skipped, surprising

- Nothing was refused by the permission system. Two early batches of parallel shell calls got "auto mode classifier
  gave no verdict ... another call in this response was changed" and were reissued one at a time.
- Skipped: cargo and Playwright in E5 (disk and browser), `~/.npm` in E4, the second repo's own history of agent runs
  beyond the six commits found, any `claude` run.
- Surprising: the dogfood asks are almost all `cd <absolute worktree> && ...` compounds, so the draft's own plain test
  rejects 99% of them; a user-level hook can rewrite commands before Collide sees them; Seatbelt refuses to nest
  under any deny; git dies without `~/.gitconfig`.
- Limits: one owner, 7 runs that asked, 5 of 7 on Collide itself; the Orchard (stand-in) runs are probes. Claude 2.1.333
  and sonnet or haiku with the owner's own user settings loaded.

## Cleanup

The scratch folder named in `work/scratch-dir.txt` was removed by its exact path at the end of the spike, and its
absence was checked. Nothing was written outside this folder and the scratch folder, apart from files `pnpm` and
`cargo` write in their own caches when they ran unsandboxed (E5's install, E4's control run, E6 reading git): a
`~/Library/pnpm/store` project registration for the temp worktrees and `.npm/_logs` entries.
