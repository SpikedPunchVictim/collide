---
id: ts-0330-hq
kind: task
status: done
title: "Reviewers: cross-model read-only reviewer adapter before full write-agent policy"
owners: []
links:
  - { type: blocked-by, to: ts-0318-dx }
---
## Goal

Unlock genuine cross-model adversarial review (e.g., Claude builds while Codex or Gemini CLI reviews) earlier than
Stage 3g by shipping a second agent adapter scoped strictly to `readOnly` review roles under Stage 3f containment.

## Success criteria

- A second run-capable adapter (Codex or Gemini CLI, chosen after a short capability/sandbox measurement) implements
  `AgentAdapter` / `AgentSession` in `host` with `readOnly` enforcement (no edit/write tools, Stage 3f Seatbelt +
  egress proxy containment, and verified clean `readOnly` diff check).
- `collide/review` fan-out accepts mixed-model reviewer pairs (e.g., `A: claude-sonnet`, `B: codex` or `gemini`),
  recording each reviewer's model and `found_by` attribution in the round record.
- Attempting to assign the read-only-scoped adapter to a mutating builder/fixer role is cleanly refused at launch
  preview until full write-agent policy (Stage 3g) lands.

## Tests

- Adapter contract tests against a fake child binary + opt-in real-CLI smoke test.
- Engine tests verifying mixed-model fan-out execution, attribution in round records, and capability refusal on a
  mutating role.

## Notes

- Accelerates the highest-signal benefit of multi-model support without pulling Stage 3g's full write-policy engine
  ahead of Milestone B.

### Built

- `core/src/adapter.rs` & `core/src/engine.rs`: added `AgentAdapter::supports_mutating_roles()` (default `true`) and
  enforced it in `Engine::preview` so assigning a read-only-scoped adapter to any mutating (`readOnly: false`)
  builder/fixer role is cleanly refused before launch.
- `core/src/review_loop.rs`: added `ReviewerParticipant` and `ReviewRoundRecord::from_fanout()` to record mixed-model
  reviewer pairs (`reviewer_id`, `agent`, `model`) and normalize `found_by` findings to canonical `id:agent/model`
  attribution tags.
- `host/src/adapters/readonly_reviewer.rs` (exported in `host/src/adapters/mod.rs`): implemented
  `ReadOnlyReviewerAdapter` (`Codex` and `Gemini` CLI profiles), sans-IO `ReadOnlyReviewerSession` (`AgentSession` +
  `Replayable`, blocking mutating tool attempts in stream), and `seatbelt_profile_for_readonly_reviewer` (Stage 3f
  Seatbelt SBPL routed through the loopback egress proxy with a terminal `(deny file-write* (subpath <worktree>))`).
- Verified via `core/tests/workflow_engine.rs` (11/11 passed), `host/tests/readonly_reviewer.rs` (4/4 fake-child
  contract tests + opt-in real-CLI smoke test), and `pnpm check`.
