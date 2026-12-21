---
id: ts-0337-aw
kind: task
status: done
title: "Host: opt-in run-bound Stay Awake ownership with battery safety floor"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

Prevent macOS idle sleep from stalling long-running or unattended Collide runs by adding an opt-in, run-bound Stay
Awake manager in `collide-host` that uses bounded rolling deadlines, a battery safety floor, and automatic teardown on
daemon exit or crash.

## Success criteria

- Settings exposes an opt-in toggle (off by default) for keeping the machine awake while one or more Collide runs are
  active, plus a configurable battery floor (default `10%`, minimum `10%`).
- `collide-host` implements a cross-OS `StayAwake` abstraction with macOS shipping first via
  `caffeinate -i -t <secs> -w <daemon_pid>` (Linux `systemd-inhibit` / Windows `SetThreadExecutionState` cleanly
  stubbed as unsupported/follow-up):
  - Wake ownership is active only while the setting is enabled and at least one run is live; no wake process runs when
    idle or disabled.
  - Uses rolling finite deadlines (`-t`) renewed before expiry with a bounded overlap and conservative earliest-deadline
    expiration so a stalled reconciler or crashed daemon can never leave the machine awake indefinitely.
  - Enforces the battery safety floor with hysteresis (`3%`) so wake ownership withdraws on low battery and does not
    oscillate.
  - Never resurrects manual or prior-daemon wake requests after a daemon restart, and terminates any owned `caffeinate`
    child cleanly on shutdown.

## Tests

- Unit tests with an injected clock, fake `caffeinate` process handle, and fake battery probe verifying:
  - idle/disabled spawns nothing;
  - active run acquires and renews on rolling deadline with bounded overlap;
  - battery dropping below the floor withdraws ownership and requires `+3%` hysteresis before re-acquiring;
  - daemon shutdown / run completion releases every owned process cleanly.
- Manual macOS smoke check confirming `pmset -g assertions` shows the assertion during an active run and clears it
  immediately when the run ends or `collide-host` stops.

## Notes

- Motivation and comparison with `OrchestratorInc/agent-orchestrator` ADR 0006 are recorded in
  `docs/research/agent-orchestrator.md` (§2B).
- Follows the same opt-in, cross-OS abstraction pattern as `ts-0332-mz` (optional notifications).

### Built

- `host/src/stay_awake.rs` (exported in `host/src/lib.rs`):
  - `StayAwake`, a sans-IO manager over two injected traits, `WakeBackend` and `BatteryProbe`, driven by
    `reconcile(now_ms, live_runs, settings)` on the continuous clock. It holds nothing while `power.stay_awake` is off
    or no run is live; otherwise it keeps one lease of `LEASE` (60 s) and takes the next `RENEW_MARGIN` (7.5 s) before
    the deadline, releasing the old one after `MAX_OVERLAP` (5 s). A lease past its deadline is released, not
    trusted, so a stalled reconciler holds the machine for one lease at most. `awake_until_ms` reports the
    **earliest** deadline held. It only ever releases what it started, and a new manager starts empty, so a request of
    an earlier daemon or a manual `caffeinate` is never taken over or remade. `shutdown` and `Drop` release
    everything.
  - Battery floor with hysteresis: on battery power under `power.battery_floor_pct` (clamped to 10–100) it withdraws,
    and takes the machine again only at the floor + 3%, or on AC power. No battery (a desktop Mac) means no floor.
  - Backends: macOS `Caffeinate` (`/usr/bin/caffeinate -i -t <secs> -w <daemon pid>`, killed and reaped on release)
    and `Pmset` (`pmset -g batt`, parsed by `parse_pmset_batt`); Linux and Windows are `Unsupported` (reported once as
    the state, nothing held) with `NoBattery`, the follow-up being `systemd-inhibit` and `SetThreadExecutionState`.
- `host/src/daemon.rs`: `DaemonOptions::stay_awake` (default `None`, so no test daemon starts `caffeinate`); with a
  backend, a `collide-stay-awake` thread reconciles every 2 s against `Phases::live()` and `power.*` read from the
  user's `config.yaml` (any fault reads as off), logs each change of state, and calls `shutdown` when the daemon
  stops. `collide-daemon` sets it through `stay_awake::for_root` only when no root is overridden.
- `core`: `power.stay_awake` (boolean, default `false`) and `power.battery_floor_pct` (10–100, default 10) in
  `ConfigFile`/`PowerSettings`, the settings registry (both per user: never in a repo file) and
  `check_config_file`; schemas regenerated (`pnpm gen`).
- App: a Power tab in Settings (`app/src/settings/PowerTab.tsx`) with the toggle (off by default) and the floor,
  written with `config.set` to the user's layer; the General table names both keys (`model.ts`).
- Verified: `stay_awake::tests` (fake clock, fake wake process, fake battery: idle/disabled spawns nothing, rolling
  renewal with bounded overlap, earliest deadline, stall, dead process replaced, battery withdrawal and +3%
  hysteresis, AC lifts the floor, 10% minimum, release on run end/disable/shutdown/drop, no resurrection, failing and
  unsupported backends, `pmset` parsing, settings read), a real child reaped on release, the core settings tests and
  `app/test/power-settings.test.tsx`.
- Manual macOS check (measured, 2026-12-21): `caffeinate -i -t 30 -w <pid>` shows in `pmset -g assertions` as
  `PreventUserIdleSystemSleep` and is gone once killed; with `-w` on a process that ends after 2 s, the assertion is
  gone and `caffeinate` has exited 3 s later.
