---
id: ts-0333-np
kind: task
status: done
title: "Containment spike: evaluate unifying Claude runs under Stage 3f's Collide sandbox"
owners: []
links:
  - { type: blocked-by, to: ts-0316-hb }
---
## Goal

Once Stage 3f's macOS Seatbelt profile and per-run egress proxy (`ts-0316-hb`) are working, empirically measure
whether running Claude Code with its own sandbox disabled inside Stage 3f's uniform Collide sandbox works cleanly—
potentially replacing the two-sandbox stack (Stage 3e + Stage 3f) with one auditable boundary that also contains
Claude's `Read`, `Edit`, `Write`, `WebFetch`, and MCP servers (not just Bash).

## Success criteria

- A measured spike record under `.collide/planning/spikes/` tests running real Claude Code sessions inside Stage
  3f's Seatbelt + egress proxy (with Claude's own sandbox off):
  - confirms whether Claude Code starts cleanly, reaches its model API via the egress proxy, and runs Bash/Read/Edit
    without Seatbelt nesting issues;
  - runs the S15 escape probes across Bash *and* Claude's own Read/Edit/WebFetch tools;
  - measures any overhead or prompt/permission regressions compared to Stage 3e.
- Concludes with a clear recommendation (unify onto Stage 3f, or keep Stage 3e + 3f separate with documented reason).

## Tests

- Reproducible probe script and recorded pass/fail measurements in the spike record (opt-in real Claude run).

## Notes

- Directly tests the two-sandbox maintenance trade-off documented in `IMPLEMENTATION_PLAN.md` 0.1 ("What Stage 3e's
  sandbox does not hold").

### Built

- `.collide/planning/spikes/sp-0013-cu-claude-under-stage-3f/` (S16, 2026-12-22): `record.md` and how to rerun it.
- `host/tests/adapters/claude/spike_3f.rs`: the opt-in harness, ignored in a normal run.
- Result: Claude runs under Stage 3f once the profile allows `com.apple.SecurityServer`; every escape probe tried was
  stopped across Bash, Read, Write, Edit, WebFetch and MCP; no measurable overhead. $0.024 spent.
- Recommendation: keep Stages 3e and 3f separate for now. The keychain opens to the whole run, and transcripts and
  Collide's real launch line are not shown to work yet.

### Decision

- The owner accepted the recommendation (2026-12-22): Stages 3e and 3f stay separate. `ts-0338-uc` holds the three
  conditions for unifying.
