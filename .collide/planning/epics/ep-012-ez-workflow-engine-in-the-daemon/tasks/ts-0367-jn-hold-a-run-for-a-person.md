---
id: ts-0367-jn
kind: task
status: done
title: "Hold a run at `human` phases, `ask_human` and unverified gates"
owners: []
links:
  - { type: blocked-by, to: ts-0361-yk }
---

## Goal

Let the engine hold a run for a person and take the answer back.

## Success criteria

- A `human` phase takes one of its tokens and carries its `show:` list.
- `ask_human` records its cause: the decision's token, a budget, or an agent's stop-and-report.
- An `unverified` result holds the run with no fix phase started; retry, proceed and stop each work, and a retry after
  the fake environment is back passes.
- The hold and its answer survive a daemon restart.

## Tests

- Each hold, each answer and the restart, through the daemon.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
- Merged from dogfood run `run-1798503579027-262` (`9bdb9165`). Fixed three issues exposed when running the daemon
  `holds::` tests outside the sandbox: `next_phase.rs::build_decision_payload` only requires `collide/review`'s
  `decision-state.json` for `pack_name == "collide"`; `host/tests/common/procs.rs` also scans gate child records
  under `<phase>/gates/<uuid>/<hook>/child.json` and checks `is_same_and_was_ours` on reparent races; and
  `host/tests/adapters/claude/holds.rs` adds `node` to `Fixture`'s captured `PATH` and uses ESM `import` under the
  staged pack wrapper's `"type": "module"`.
- Verified: `holds::` 10/10 passed (`--test-threads=1` with `COLLIDE_BUILTIN_PACKS=/tmp/collide-pack-stage-test`),
  unit tests `holds next_phase` passed. Carry: `AskHumanCause::AgentReport` is defined but unused.
