---
id: ts-0316-hb
kind: task
status: done
title: "Stage 3f slice: Seatbelt profile and per-run egress proxy for hooks and gates"
owners: []
links: []
---
## Goal

Implement the core Stage 3f whole-process containment layer (per-run macOS Seatbelt profile + loopback egress proxy
with host allowlist) so that Stage 7 hooks, gates, and workspace provisioning run contained from their first run
(per `IMPLEMENTATION_PLAN.md` Stage 3f and revision 41).

## Success criteria

- A Seatbelt profile generator in `host` restricts writes to the run's worktree, its board toolchain cache, and
  declared extra write paths, and denies reads of the secret/read-deny list.
- A per-run egress proxy filters outbound connections by host allowlist (including hosts allowed for the run) and
  rejects unlisted hosts with a clear denial record.
- Running a hook or gate child under `collide shim` attaches the Stage 3f profile and proxy; a positive-control
  escape probe (writing outside the worktree, reading a denied secret path, or connecting to an unlisted host) is
  blocked by the OS sandbox / proxy.
- Containment cleanly separates Stage 3e (Claude's own sandbox) from Stage 3f so Seatbelt never nests.

## Tests

- Unit tests for Seatbelt profile rendering and host allowlist matching.
- Integration tests in `host/tests/` running escape probes (unauthorized write, denied secret read, blocked host,
  allowed host) under the real Seatbelt profile and egress proxy on macOS.

## Notes

- Prerequisite for Stage 7 (`ts-0317-qn`). See `IMPLEMENTATION_PLAN.md` Stage 3f for profile rules and S14/S15
  findings.
- After this lands, `ts-0333-np` evaluates whether Claude runs can also unify onto this sandbox.

### Built

- `core/src/sandbox_plan.rs`: added `SandboxKind` (`ClaudeOwned` vs `WholeProcess`, non-nesting) and shared
  `git_protected_files()` / `git_protected_dirs()` helpers.
- `core/src/seatbelt.rs`: pure sans-IO macOS Seatbelt (SBPL) profile generator (`render_profile`,
  `bind_proxy_port`, `PROXY_PORT_PLACEHOLDER`, `BASE_MACH_SERVICES`) enforcing default-deny writes/network/IPC,
  secret/CLI-token read denies with run-path exceptions, git-pointer write denies, and SBPL path escaping/injection
  refusal.
- `host/src/sandbox_plan.rs` & `host/src/adapters/claude/sandbox_settings.rs`: moved the shared `HOME_ROWS` /
  `ReadDeny` table out of the Claude adapter into `host/src/sandbox_plan.rs` (re-exported for Stage 3e) and added
  `build_seatbelt_config`.
- `host/src/egress_proxy.rs`: synchronous per-run loopback HTTP/CONNECT egress proxy (`EgressProxy`, `EgressConfig`,
  `EgressDecision`, `HostDecider`) enforcing host allowlist, IP-literal/loopback refusal, pre-dial TLS ClientHello
  SNI verification, dynamic `allow_host`/`revoke_host`, upstream proxy chaining, non-blocking clean shutdown, and
  durable `egress.jsonl` decision logging.
- `host/src/shim.rs`: added optional `ContainmentSpec` + `ProxySpec` to `ShimSpec` (`spec.json` round-trip),
  hosting `EgressProxy` inside the shim, injecting proxy env vars, binding `PROXY_PORT_PLACEHOLDER`, and launching
  the child via `/usr/bin/sandbox-exec -p <profile> -- <program> <args...>` on macOS.
- `host/tests/containment_3f.rs`: unit + live macOS Seatbelt and proxy escape-probe integration tests (all 13
  escape probes denied with `EPERM`/`403`, durable `egress.jsonl` verified, worktree writes + `run_temp` + `git
  commit` verified passing inside the same contained child).
