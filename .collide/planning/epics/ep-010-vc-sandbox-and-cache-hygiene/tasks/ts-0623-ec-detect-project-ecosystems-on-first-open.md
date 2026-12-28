---
id: ts-0623-ec
kind: task
status: done
title: "Detect project ecosystems on first open and offer opt-in cache optimizations"
owners: []
links: []
---

## Goal

When a project folder is opened for the first time, detect its programming environments and offer configurable, host-owned pipeline cache optimizations (or let the user skip them), without pre-installing external tools.

## Success criteria

Read-only marker detection runs on first open (Rust, TS/JS, Go, C/C++, C#/F#, Java/Kotlin) and checks PATH for optional accelerators (sccache, ccache). UI presents Enable selected, Skip, and Never ask for this project. Never silently downloads executables; missing accelerators require explicit confirmation. Cache dirs are per-board and trust-scoped (untrusted repos default to isolated or skip). Settings exposes toggle, disk size, and Clear cache (ts-0560-cc).

## Tests

## Notes

### Done (2026-12-28)

- Merged dogfood run `run-1798497781994-391` (`89ee9d81`, `4a6a95f6` — 23 files, +1,005 lines) adding `core/src/ecosystems.rs`, `host/src/ecosystems.rs`, `board.ecosystems`/`board.set_ecosystems` RPCs, `host/tests/board_ecosystems.rs` (1/1), and `app/src/settings/EcosystemCaches.tsx` (`EcosystemBanner` + `EcosystemSettings` inside Settings → Storage).
- Fixed all 3 round 1 review blockers: `r1-A-1` (`GOFLAGS=-modcacherw` for Go module caches so `Clear cache` succeeds), `r1-A-2` (`toolchain_cache::inspect` counts all non-hidden board cache subfolders), and `r1-A-3` (`skippedBoards` survives tab switches in `EcosystemBanner`).
- Carries: click-through browser spec for `EcosystemBanner`/`EcosystemSettings`; `sccache` opt-in enablement/install flow currently shown as unavailable.
