---
id: ts-0329-fw
kind: task
status: ready
title: "Onboarding: zero-config auto-detected stack presets"
owners: []
links:
  - { type: blocked-by, to: ts-0318-dx }
---
## Goal

Make Collide immediately productive on any newly opened repository without requiring the user to author a `pack.yaml`
on day one, by shipping small built-in auto-detected stack presets (Rust/Cargo, Node/pnpm/TS, Python/pytest, Go).

## Success criteria

- First-run / board-open inspects top-level markers (`Cargo.toml`, `package.json` + lockfile, `pyproject.toml`,
  `go.mod`) and suggests matching built-in stack presets.
- Each preset pre-wires sensible defaults for fast vs. full check commands, common package-registry host allowlists
  (e.g., `crates.io`, `registry.npmjs.org`, `pypi.org`, `proxy.golang.org`), and ignored build artifact paths for
  APFS template cloning (`ts-0321-cf`).
- All preset choices remain transparent, visible in Settings with their layer/source, and overridable in
  `.collide/board.yaml` or a custom pack.

## Tests

- Core/host detector unit tests across single-stack and polyglot (Rust + pnpm) fixture repos.
- App Vitest tests for first-run preset detection summary and override visibility in Settings.

## Notes

- Keeps policy out of core: presets live as declarative data/built-in pack configurations resolved through the normal
  settings and pack layers.
