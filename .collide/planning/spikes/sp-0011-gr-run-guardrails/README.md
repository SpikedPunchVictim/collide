---
id: sp-0011-gr
alias: S14
kind: spike
status: concluded
title: "S14: run guardrails"
owners: []
links: []
---
# S14: run guardrails

Spike S14 for Collide: what Claude Code's stdio permission request carries and whether a run-scoped answer can be given
without writing to disk (Q1), what `--permission-mode auto` does under the stdio host (Q2), what a Seatbelt profile needs
for ordinary dev tools (Q3), how Claude behaves under its own sandbox and under ours (Q4), and egress through a local
proxy (Q5, not run). The findings are in `record.md`. This file says how to rerun things.

## Needs

macOS (Seatbelt, `sandbox-exec`), Python 3 (stdlib only), git, cargo in `~/.cargo/bin`, node, pnpm, and a logged-in
`claude` for Q1, Q2, Q4. Nothing is installed or downloaded. Every script keeps its scratch in one `mktemp -d` folder
(remembered in `work/scratch-dir.txt`) and writes raw captures to `work/` and `out/` (both git-ignored). Delete the
scratch folder yourself when done; it is the folder named in `work/scratch-dir.txt`.

Run every script with `bash scripts/<name>.sh` from this folder, not from zsh with `source`: `lib.sh` uses `BASH_SOURCE`.

## Spend rules, built into the harness

`scripts/host.py` keeps `work/ledger.tsv`. Before each run it writes `START <id> <cap>`; after it, `END <id> <cost>`
from the result event (a run with no result event counts at its cap). It refuses a run that would take the total over
$1.00, and refuses a cap over $0.10. It never passes a bypass flag, and it raises before sending any `updatedPermissions`
entry whose destination is not `session`.

## Files

| File | What it does | Cost |
| --- | --- | --- |
| `scripts/host.py` | The capture host: starts one headless `claude` the way Collide does (`--permission-prompts host --permission-prompt-tool stdio`, stream-json both ways, `--setting-sources project,local`, the same `--disallowed-tools`), logs every line both ways to a jsonl, answers `can_use_tool` with a named policy (`allow`, `deny`, `rule:<program>`, `suggest-session`, `allow-sandboxed`, `deny-after-allow`), keeps the ledger. `--wrap "<prefix>"` puts a command (here `sandbox-exec ...`) in front of `claude`. | none itself |
| `scripts/lib.sh` | Scratch folder, `new_repo` (a repo whose remote is a LOCAL bare repo), settings-file hashes. | none |
| `scripts/analyze.py` | Per tool call: did it reach the host, and its result text. | none |
| `scripts/checks.py` | Per tool call: did a `permission_check_status` event (the auto classifier) appear, and how long it took. | none |
| `scripts/q1.sh capture` / `rule` | Q1. Prints the requests that reached the host and the before/after hashes of the settings files. | about $0.004 and $0.003 |
| `scripts/q2.sh model\|run\|risky\|inject\|block [MODEL]` | Q2. Auto mode on a throwaway repo with a local bare remote. Prints requests that reached the host; follow with `analyze.py` and `checks.py` on `work/q2-*.jsonl`. | $0.002 to $0.005 on haiku; sonnet is not usable (see record) |
| `scripts/q3.sh` | Q3. Seatbelt without Claude: the walls, git, cargo, node, pnpm. One PASS/FAIL line per check. About a minute. | none |
| `scripts/q4a.sh base\|ask\|escape\|noescape` | Q4(a). Claude's own sandbox via `--settings`. | about $0.005 each |
| `scripts/q4b.sh [PARTS]` | Q4(b). The whole `claude` under `sb/base.sb` plus the named `sb/<part>.sb` files; default is the full working allowlist `claude-write,claude-tmp,net-443,net-dns`. A run that hangs is stopped at `TIMEOUT` seconds (default 40). | about $0.002 per working run |
| `scripts/q4b-inherit.sh` | Q4(b) follow-up: do Bash children inherit the walls. | about $0.002 |
| `scripts/q5a.sh`, `scripts/proxy.py` | Q5(a). WRITTEN, NOT RUN: see `record.md`, "Q5". The proxy only ever connects to a host on its list (`api.anthropic.com` here, which none of the probes asks for), so every probe is refused. | none |
| `scripts/listener.py` | A loopback listener that accepts and closes, for the Q3 localhost check. | none |
| `scripts/sb/*.sb` | The Seatbelt profile and its parts. | none |

The numbered files follow `record.md`'s question order.

## Notes

- Outputs go to `work/` (raw captures, ledger, hashes) and `out/` (profile copies, the final Q3 table). Both are git-ignored.
- Claude creates a folder per scratch path under `~/.claude/projects/` and `/private/tmp/claude-<uid>/`; the names are
  listed in `record.md` so the owner can remove them.
- Results are labelled **measured**, **inferred** or **unmeasured** in `record.md`.
