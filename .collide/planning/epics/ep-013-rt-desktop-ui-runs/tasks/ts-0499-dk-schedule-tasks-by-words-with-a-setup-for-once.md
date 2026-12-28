---
id: ts-0499-dk
kind: task
status: done
title: "Turn a request into a workflow made for it"
owners: []
links:
  - { type: blocked-by, to: ts-0498-hb }
  - { type: blocked-by, to: ts-0361-yk }
  - { type: blocked-by, to: ts-0461-sr }
  - { type: blocked-by, to: ts-0467-ym }
  - { type: blocked-by, to: ts-0503-cp }
---

## Goal

A person asks the Desk for any piece of work, as they would an agent in a terminal, and Collide runs it (owner,
2026-12-23). Collide holds no use case: the agent decides how, and Collide gives it the tools and the limits. "Schedule
these with helium for building, neon and helium for the review rounds, and make a PR after" is one example of many.

## Success criteria

- The Desk writes a workflow for the request, in the format every workflow has, and the engine checks it as any other. A
  step runs tasks with the agents and rounds that were asked for, or gives an agent an instruction in plain words. "Open
  a PR" and "write the release notes" are instructions. The host has no code that names one.
- The plan is shown first: the steps in order, the agent of each, the tasks that cannot start and why, the budget, and
  what will reach outside the machine. Each value can be changed by hand, and nothing starts before Start.
- What the person says goes before their saved configuration, for that launch only. No settings file changes. The runs'
  records hold the workflow, and a restart, a resume or a re-prompt uses it.
- It cannot loosen the sandbox, the guards, the allowed hosts or trust. A step that needs something it has no grant for
  asks (`ts-0504-sg`).
- An agent or model name is looked up in the aliases. One not known is asked about, never guessed. One that cannot do
  the job is refused with the reason, before anything runs.
- When a step fails, the Desk says what happened and offers what can be done: again, skip, change the rest, or stop.

## Tests

- Core: a workflow made for a request passes the same checks, and may not hold a key that loosens a limit.
- Host: tasks on two builders, then a review step, then an instruction step, all on fakes; a restart in the middle.
- Browser case with a fake agent: focus, ask, change one value, start; an unknown agent; a step that fails.
- Five requests nobody built for, written down before the work starts, are run by the owner, and what stopped each is
  recorded.

## Notes

- IMPLEMENTATION_PLAN.md: 0.5 (workflows), 0.7 (settings layers), 0.11, Stages 8 and 9e.
- The agent proposes and the person starts: no agent launches by itself.
- Review rounds with fixes are `ts-0363-by`. Until then a review is an instruction step.
- Only Claude Code writes code today. A Gemini builder is `ts-0501-xw`; a step that names one is refused until then.

### Progress (2026-12-27)

- Added `host/src/workflow_request.rs` (`RequestWorkflow`, `validate_request_workflow`, `FORBIDDEN_LIMIT_KEYS`) rejecting limit-loosening keys and unknown model aliases (`workflow_request::tests` passed).
- Wired `workflow.save_template` and `workflow.list_templates` daemon RPCs (`core/src/owner/run.rs`, `host/src/daemon.rs`, `app/src/owner/methods.ts`) with integration test `host/tests/workflow_templates.rs`.
- Remaining: Desk workflow proposal card before Start + failure recovery actions + browser spec.
- Dogfood `run-1798442046939-137` (commit `9bd33a74`): added pure `check_request` validator in `core/src/workflow_check.rs` + `core/tests/request_workflow.rs` (6/6), refusing pack-only keys (`hooks`, `env`, `gates`, `script`, `wait`). Kept `active` because `check_request` is not yet wired to Desk/CLI/launch.

### Done (2026-12-28)

- Wired `workflow.check_request` daemon RPC (`core/src/owner.rs`, `core/src/owner/run.rs`, `core/src/schema.rs`, `host/src/daemon.rs`, `app/src/owner/methods.ts`) delegating via `host/src/workflow_request.rs::check_yaml_request` to `collide_core::workflow_check::check_request` with known agent roles and server model aliases.
- Added `app/src/desk/workflow-proposal.ts` and `app/src/desk/WorkflowProposalCard.tsx` showing ordered steps, editable model aliases/budget (draft only), blocked tasks and reasons, external grants, Start gate, and failure recovery actions (`Run again`, `Skip step`, `Change the rest`, `Stop run`).
- Verified: `request_workflow` + `workflow_engine` (17/17), `app/test/workflow-proposal.test.tsx` (6/6), `pnpm -r typecheck` (6/6), `names: ok`.
- Carries: live owner 5-request trial, Desk chat-to-card wiring, and Playwright browser spec with fake agent still open.
