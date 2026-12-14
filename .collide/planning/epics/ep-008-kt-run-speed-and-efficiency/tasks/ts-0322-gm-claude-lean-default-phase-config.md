---
id: ts-0322-gm
kind: task
status: done
title: "Claude runs: lean default config for non-interactive phases to cut 30K-token start weight"
owners: []
links:
  - { type: blocked-by, to: ts-0318-dx }
---
## Goal

Reduce per-phase TTFT latency and cold 1-hour cache-write cost by defaulting non-interactive run phases (especially
read-only reviewers, adjudicators, and acceptance checks) to a lean/isolated Claude config rather than loading the
person's full `~/.claude` plugin/skill/MCP bundle (measured at 29–34K tokens per phase in
`docs/research/tokens-and-context.md`).

## Success criteria

- Role and phase config support a config mode (e.g., `lean` vs `user`, plus an explicit allowlist of user skills/MCP
  servers when needed), defaulting read-only/adjudication/acceptance phases to `lean`.
- Launch Preview and run fingerprints record the effective config mode and start weight so before/after savings are
  measurable.
- Existing settings-canary and snapshot guardrails (`collide-guard`, sandbox settings) continue to load cleanly in
  `lean` mode.

## Tests

- Core schema/validation tests for role/phase config-mode settings.
- Claude adapter unit tests verifying generated argv and snapshot settings under `lean` vs `user` modes, ensuring
  the canary hook and sandbox settings remain active.

## Notes

- Directly addresses the largest fixed per-phase token cost measured in `docs/research/tokens-and-context.md` §1.

### Built

- `core/src/profile.rs` & `core/src/pack.rs`: added `RoleConfig::Lean`, `allow_user_skills` / `allow_user_mcp`
  allowlists on `Role` and `RoleOptions`, and `Role::effective_config()` (defaulting `readOnly` roles such as
  reviewers/adjudicators/acceptance checks to `RoleConfig::Lean` while preserving explicit overrides).
- `host/src/adapters/claude/{launch,ask,user_config}.rs`, `host/src/run_cli.rs`, `host/src/file_run/quick_run.rs`:
  wired `effective_setting_sources(role)` (`""` under `lean`/`none`, `"user"` under `user`) while preserving
  `--settings <snapshot>/settings.json`, `--strict-mcp-config`, and `SUBPROCESS_SCRUB_VAR`; skipped `~/.claude`
  reads under `lean`; accepted `--config lean` in `collide run`; surfaced `review_config_mode` in `run.preview`.
- Regenerated schemas & TS types (`pnpm gen`), verified `collide-core` & `collide-host` unit tests, `pnpm typecheck`,
  and `pnpm check`.
