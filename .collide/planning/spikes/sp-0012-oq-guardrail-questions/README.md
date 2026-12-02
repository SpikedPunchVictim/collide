# sp-0012-oq: guardrail open questions, measured (S15)

Free, local experiments that answer open questions 12 to 25 of revision 36's draft (run guardrails) with measured
evidence. `record.md` has the results; this file says how to rerun them. It follows S14 (`sp-0011-gr-run-guardrails`),
whose Seatbelt profile (`scripts/sb/base.sb`) it reuses.

Needs: macOS with `sandbox-exec`, Python 3 (standard library only), git, node, pnpm, cargo, and Collide's own data
folder
(`~/Library/Application Support/Collide/`, opened read-only: the loader never writes there and never talks to the
daemon).
Nothing is installed or downloaded. No `claude`, no `collide` CLI, no network. Scratch work lives in one `mktemp -d`
folder
remembered in `work/scratch-dir.txt`; delete it yourself when done. Raw captures go to `work/` and `out/` (git-ignored).

Run with `bash scripts/<name>.sh` or `python3 -I scripts/<name>.py` from this folder.

- `scripts/journal.py` / Parses a shim `journal` (framed records; see `record.md` E2 for the layout).
- `scripts/load_runs.py` / Read-only loader: each run's stream-json, permission requests, answers and their journal
  times.
- `scripts/guard.py` / The draft's rules as a pure classifier: key, plain (Stage 3e, Stage 3g), never-list, runs-code.
- `scripts/e1.py` / E1 and the E7 count: replays the asks. Writes `out/e1.json`, `work/e1-rows.jsonl`.
- `scripts/summary.py`, `scripts/cdstats.py` / The aggregates `record.md` quotes.
- `scripts/e2.py` / E2: ask-to-answer latency. Writes `out/e2.json`.
- `scripts/e3.sh` / E3: can Seatbelt nest?
- `scripts/e4.sh` / E4: warm cargo and pnpm builds with the toolchain caches read-only.
- `scripts/e5.sh`, `scripts/e5b.sh` / E5: a vitest file, then the whole unit suite, of a `git clone --local` under the
  profile.
- `scripts/e6.py` / E6: how often files that run code later change (git log, read-only).
- `scripts/e8b.py` / E8: the coarsened allowlist, the negative checks (needs E8's scratch folder).
- `scripts/e8.py` / E8: the smallest read allowlist under `(deny file-read*)`. Time-boxed (`E8_MINUTES`, default 30).
- `scripts/lib.sh` / Scratch folder and S14 path.

E7's remote protocol is one `git config --get remote.origin.url` per repo, reduced to `ssh` or `https`; nothing else of
the URL is kept.

To rerun E1 or E6 against a second repo, set `SECOND_REPO_MARK` (a name found in that repo's worktree path) for
`load_runs.py` and `SECOND_REPO_PATH` (its folder) for `e6.py`; without them the second repo is not separated.

A user-level hook may rewrite every command to `<wrapper> <tool> ...` (the measuring machine had one; a user may have
none). To unwrap it in E1, set `REWRITE_WRAPPER` (its word), `REWRITE_WRAPPER_OWN` (its own subcommands, comma list),
`REWRITE_WRAPPER_RUNNER` (its subcommand that runs another program as given) and, for `summary.py`,
`REWRITE_WRAPPER_READONLY` (its read-only subcommands). Unset, nothing is unwrapped and the wrapped counts are 0.
