---
id: ts-0504-sg
kind: task
status: done
title: "Approve once what a plan may do outside the machine"
owners: []
links:
  - { type: blocked-by, to: ts-0461-sr }
  - { type: blocked-by, to: ts-0346-bt }
---

## Goal

A step can use the person's sign-in for what they agreed to, and for nothing else (owner, 2026-12-23). Collide judges
the effect, such as a push to this repository, and does not know why it is wanted.

## Success criteria

- A plan lists what it will do outside the machine: the host, the kind of effect (push, write through an API, a message)
  and which sign-in. The person approves the list once, with Start.
- A grant names its host, repository or account and effect, holds for that launch, and ends with it. Anything not on the
  list asks in the Queue. A grant never becomes a standing setting by itself.
- No agent or script in a run ever holds the sign-in: Collide performs the effect, or adds the sign-in outside the
  sandbox. A test looks for it in the environment, the files and the process list.
- A run's own files, output or task text cannot add to the list.
- A branch the person did not name is never pushed to, and never with force. Each effect is in the run's record.

## Tests

- Host: an effect on the list, one off it, one for another repository, one after the launch ended; a script that tries to
  push by itself; a task text that asks for a grant.

## Notes

- IMPLEMENTATION_PLAN.md: 0.2 (git signed out), 0.6, Stage 3f (the proxy). Write the design first and have the owner agree
  to it: this decides how far an agent can reach with their name.
- The Desk can already ask for `git push` in its own pane, as in a terminal. This is for steps that run unwatched.

### Progress (2026-12-27)

- Design approved by owner (2026-12-27).
- Added `host/src/external_grants.rs` (`ExternalEffect`, `ExternalGrant`, `GrantSet`, `GrantCheckRecord`) enforcing host/target/effect/branch scope, rejecting force pushes, expiring on launch close, and recording every check (`external_grants::tests` passed).
- Wired `grant.register`, `grant.authorize`, `grant.close`, and `grant.records` daemon RPCs backed by `Shared::grants` (immutable per launch, non-agent registration/close, tested in `host/tests/grants_and_models.rs`).
- Added `app/src/runs/GrantApprovalDialog.tsx` listing each requested external action, branch scope, and no-force notice (`app/test/grant-approval-dialog.test.tsx`).
- Surfaced `grant_checks` on `RunRecordResult` (`core/src/owner/run.rs`, populated in `host/src/daemon.rs` `run_record`).
- A workflow declares `external:`; `run.preview` returns it, the Launch dialog lists it (`ExternalGrantList`), and
  `run.start` binds the approved copy to the run. A list that differs from the workflow's, or one sent by an agent or
  the Desk, is refused. `grant.register` is gone, so Start is the only way to add a grant. Grants close at the run's
  first final state.
- Remaining: nothing performs an approved effect or asks in the Queue for one off the list, so the success criteria
  about the sign-in and Queue are not met. Filed as follow-ups.

### Completed (2026-12-28, dogfood `run-1798440949712-135`, commit `2abfcb85`)

- Completed 2 `collide/review` rounds + `acc` (`ask_acceptance`: closed with carries per owner decision).
- Removed `grant.register`; bound workflow-declared `external:` grants immutably to `run.start` and `LaunchDialog` (`ExternalGrantList`).
- Carries: executor performing approved effects outside the sandbox (`c3`), Queue ask for off-list effects (`c2`), persisted `grant_checks` across daemon restarts (`c5`), task-text/script-push tests.

