---
id: ts-0213-as
kind: task
status: done
title: "Agent run, owner-approved: the opt-in real-agent tests"
owners: []
links:
  - { type: blocked-by, to: ts-0212-km }
---

## Goal

The coordinating agent runs the four opt-in checks of `ts-0212-km` with `COLLIDE_REAL_AGENT=1`, and records their
results here: the contract test's pass count, time, cost and input tokens per run, the Claude snippet check,
`opencode mcp list`, and the strict line's token comparison.

Owner's decision (2026-11-29): the coordinating agent runs the checks, not a build agent, with the owner's approval
and within the cap below, and records the results here as agent-run measurements. No build agent sets
`COLLIDE_REAL_AGENT=1` or runs `claude` or `opencode`.

## Success criteria

- The contract test passes two of three runs, or its failure is recorded with each run's groups. The pass count,
  time, cost and input tokens of each run are recorded. Agent-run, owner-approved.
- The planted marker reached no answer. Agent-run, owner-approved.
- The Claude snippet connects a real `claude -p` that calls `query` once. Agent-run, owner-approved.
- `opencode mcp list` shows the endpoint connected, or the check is recorded as skipped. Agent-run, owner-approved.
- The input tokens of the two example asks under `config: none` and `config: user` are recorded beside S6's 28K to
  107K. Agent-run, owner-approved.
- The total spend and the time are recorded, within the cap. A line records the date.

## Tests

None by a build agent: this run is the coordinating agent's, by the owner's approval. It runs the checks of
`ts-0212-km`.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 6b, Success Criteria (Real-agent contract test and the three more opt-in checks);
  The token cost of the strict line is measured here. Part L.
- **Owner's choice, recommendation taken (2026-11-24): spend cap $1.00, time 45 minutes.** Three contract runs, one
  snippet call and four token asks; S6's asks cost under $0.01 each. The ledger's limit is set to the cap.
- `claude` uses the real `HOME`, for its login, by choice; everything Collide writes is in a temp root.
- Area: this item's own text. No code.
- The test rule, for anything automated this run leans on: no default test touches the real home, real launchd, a
  real daemon, the keychain or the network. The opt-in checks reach the network only through `claude` and
  opencode, only with the variable set, by the owner.
- Stage 6b item (revision 26 scope, split 2026-11-24). Items of Stage 6b run one at a time, in id order, because they
  share `app/`, `core`, `host` and the generated files.
- Nothing a build agent runs here starts a model. The coordinating agent's run does, within the cap, by the owner's
  approval (2026-11-29).
- Owner decisions (2026-11-24): the owner took the recommendations at the split.

### Run

Run by the coordinating agent on 2026-11-29, with the owner's approval, from `app/`:

```
COLLIDE_REAL_AGENT=1 COLLIDE_REAL_LEDGER=<scratch>/ledger.tsv \
  pnpm exec playwright test browser/real-agent.spec.ts --workers=1 --global-timeout=2400000 --reporter=list
```

- **First attempt: all four failed at set-up, before any ask; $0.** The board listed 0 of its 12 tasks within 60 s.
  `realWorld` put only the folder of the real `claude` on the daemon's `PATH`, not `node`'s, so the board's pack could
  not start. Every other world passes `dirname(process.execPath)`; the gated spec now does too. The default suite never
  runs that spec, so the gates could not see it. The opencode check alone ($0) then confirmed the set-up.
- **Second run: 4 passed in 3.0 minutes.**

| Check | Result | Time | Cost | Input tokens |
|---|---|---|---|---|
| Contract run 1 | pass | 29.8 s | $0.0085 | 103,025 |
| Contract run 2 | pass | 14.9 s | $0.0038 | 49,781 |
| Contract run 3 | pass | 17.1 s | $0.0066 | 93,519 |
| Claude snippet, `claude -p` | pass: `query` called once | 2.9 s | $0.0015 | 13,223 |
| `opencode mcp list` | pass: "collide connected" | 1.2 s | $0 | none |
| Strict line, `config: none`, Tasks | pass | 23.0 s | $0.0036 | 52,235 |
| Strict line, `config: none`, Tracks | pass | 17.8 s | $0.0018 | 47,923 |
| Strict line, `config: user`, Tasks | pass | 23.7 s | $0.0033 | 52,025 |
| Strict line, `config: user`, Tracks | pass | 10.3 s | $0.0012 | 45,551 |

- The contract test passed three of three. The planted marker reached no answer, and each ask ran the pinned line.
  The groups of a passing run are not printed; a failing run would print them.
- The strict line: `config: user` came to 210 fewer input tokens than `config: none` for the Tasks page ask and 2,372
  fewer for Tracks, beside S6's 28K to 107K. The difference between the two configs is small next to the spread of
  one request across runs (49,781 to 103,025 for the Tasks request), so `config: none` costs nothing measurable here.
- Total spend $0.0303 of the $1.00 cap (the ledger). Time about 8 minutes in all, within 45.
