---
id: ep-010-vc
alias: hygiene
kind: epic
status: active
title: "Containment unification and toolchain cache hygiene"
owners: []
links: []
---
## Goal

Reduce long-term operational and security maintenance surface once the Milestone B vertical slice (`ep-007-mr`)
lands: evaluate unifying Claude runs under Stage 3f's uniform Collide sandbox, and add disk visibility and
refresh/prune controls for per-board private toolchain caches.

## Success criteria

- `ts-0333-np` concludes with a measured decision on whether Stage 3f can replace the dual-sandbox stack for Claude
  runs.
- `ts-0334-qs` gives users clear per-board toolchain cache disk usage, refresh, and prune controls in Settings.
- `ts-0336-rv` hardens `ReadOnlyReviewerAdapter` against untrusted `.git/config` and workspace plugin/config loading.
- Schema consolidation (`ts-0315-kp`) is already complete in `ep-006-wq`.

## Notes

Follows `ts-0316-hb` (Stage 3f slice) and `ts-0319-wy` (minimal run UI).
