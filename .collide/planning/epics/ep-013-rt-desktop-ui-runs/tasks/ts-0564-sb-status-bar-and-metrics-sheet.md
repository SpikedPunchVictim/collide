---
id: ts-0564-sb
kind: task
status: done
title: "A status bar on every page, with a metrics sheet that rises from it"
owners: []
links: []
---

## Goal

A person sees the computer's CPU and RAM, and what else matters while they work, from any page, and opens the detail over
that page without leaving it (owner, 2026-12-26).

## Success criteria

- A bar at the foot of every page, Settings too, shows: agents working and waiting, the branch with what is not pushed,
  CPU, RAM, free disk, open ports, today's cost and the tightest limit. The person chooses which, and the choice is kept.
- A click on an item raises a sheet over the page, with This computer, Branches and Usage. The same item, Escape, or a
  click outside closes it. The page under it keeps its place, its open task panel and what was typed.
- This computer shows five minutes of CPU and RAM, the runs' share apart from the rest, and then each run with its CPU,
  memory and work copy, and a button that shows the run.
- Nearly full memory turns the bar's figure orange and names the run that holds most of it.
- A warning has an icon and words, not colour alone, and is announced once as a sentence. Moving figures are never
  announced. Tabbing out of the sheet closes it, so focus is never on a control it covers.
- Ports list the servers that runs started. Branches lists each open project's own checkout.
- A narrow window drops items in a fixed order, and never CPU, RAM, agents or the limit.
- The sampling costs under 0.5% of one core, and slows down when no window is in front.
- A figure that cannot be read is said to be missing, never shown as zero.

## Tests

- The shares, the order of dropping and the nearly full rule, as plain functions. A fake sampler feeds the bar.
- One browser case: open over a page with a task panel, switch tab, close by each way, reload and keep the choice.

## Notes

- `host/src/sampler.rs` names the sources and has the tick. Its resource functions were planned for Stage 13: this task
  brings the process tree forward, and needs whole-computer CPU and memory too, on macOS, Windows and Linux.
- The Usage tab is `ts-0562-us`. Until it is built, the bar leaves out cost and the sheet has two tabs.
- Drawn in `docs/mockups/board.html`, note 112.

### Progress (2026-12-27)

- Added pure status-bar rules in `app/src/frame/status-bar.ts` (`formatMetric`, `splitShare`, `visibleStatusItems`, `memoryWarning`) with unit tests in `app/test/status-bar.test.ts`.
- Added footer `StatusBar` and rising metrics sheet (`This computer` / `Branches` / `Usage` with Compare models, toggleable persisted items, missing figures shown as `"missing"`, tab-out close, warning icon + single polite announcement) in `app/src/frame/StatusBar.tsx`, mounted on every page via `Frame.tsx` / `App.tsx`.
- Added `host/src/sampler_os.rs`, `sample_process_tree(root_pid)` in `host/src/sampler.rs`, `Phases::live_run_pids()` in `host/src/phases.rs`, and `daemon.host_sample` RPC returning host RAM/load plus deduplicated per-run process-tree usage; `App.tsx` polls every 5s when visible and slows to 30s when `document.hidden`.
- Remaining: per-run CPU% delta calculation (from consecutive `cpu_nanos` samples), open ports/unpushed branch counts, and browser spec.

### Done (2026-12-28)

- Merged dogfood run `run-1798426548146-983` (`ts-0564-sb`, `5af35861` + `8d7bcc28`) into `queue-work` and resolved round 1 review findings: lowered sticky dock/bar wrapper to `z-20` in `app/src/frame/Frame.tsx` so `DrawerShell` (`z-40`) stays on top (`r1-A-1`); kept newly started runs' `ports: undefined` instead of blanking known ports (`r1-A-2`) and summed known non-null run CPU% (`r1-A-3`) in `app/src/frame/host-sample.ts`; rendered `unpushed === null` as `unpushed missing`, added warning triangle icon next to sheet memory warning, and closed sheet on `"Show run"` (`r1-A-4`, `r1-A-6`) in `app/src/frame/StatusBar.tsx`.
- Verified: `app/test/status-bar.test.ts` (8/8), `app/test/status-bar-view.test.tsx` (3/3), `pnpm -r typecheck` (6/6), `names: ok`.
- Carries: no limit source feeds `limitLabel` in `App.tsx` yet (`r1-A-5`, shows `"Limit missing"`); browser reload/tab/focus spec still open.
