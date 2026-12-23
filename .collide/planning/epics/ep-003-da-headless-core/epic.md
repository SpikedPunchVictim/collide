---
id: ep-003-da
alias: stage-3
kind: epic
status: active
title: "Stage 3: Headless core"
owners: []
links: []
---

## Goal

`collide run` starts one Claude phase on a task file in a new worktree, and records it (3a and 3b). The thin loop puts that run behind a prompt box in the app, against scratch tasks (3c). The ACP engine keeps the `AgentSession` trait honest (3d).

## Success criteria

- Stage 3a: Process owner, with python children. IMPLEMENTATION_PLAN.md, Stage 3a, Success Criteria.
- Stage 3b: Claude adapter and the first run. IMPLEMENTATION_PLAN.md, Stage 3b, Success Criteria.
- Stage 3c: The thin loop, in the app (prompt, `collide/quick` run, review, accept). IMPLEMENTATION_PLAN.md, Stage 3c, Success Criteria. It runs after 3b.
- Stage 3d: ACP engine, over a scripted fake ACP child. IMPLEMENTATION_PLAN.md, Stage 3d, Success Criteria. It follows 3c.
- Stage 3e: Contained Claude runs. IMPLEMENTATION_PLAN.md, Stage 3e, Success Criteria. It follows the fix items `ts-0240-fu` to `ts-0242-dl` and comes before Stage 6d.
- Stage 3f: Whole-process containment (Seatbelt + egress proxy for hooks, gates, and non-sandboxed agents). Moved immediately before Stage 7 (plan revision 41); its prioritized vertical slice is tracked as `ts-0316-hb` in `ep-007-mr`.

## Notes

Stage 3a is split (2026-11-15): `ts-0050-xc` to `ts-0059-xs`, built one at a time in id order, because they share `host` and the generated files. Stage 3b is split (2026-11-15): `ts-0060-mm` to `ts-0071-fd`, built the same way. Fake-Claude work comes first. The real-`claude` steps are in `ts-0070-mk`, and each needs the owner's OK. The owner's own checks (the Orchard run, the restart, the sleep test) are in `ts-0071-fd`. Stage 3c is split (2026-11-15): `ts-0075-hj` to `ts-0083-uf`, built the same way. The daemon work comes first (scratch tasks and a board, the event stream, the shell's connection, the quick run, accept, re-prompt and discard), then the page over `FakeOwner`, then the loop in a browser against fake Claude. No item runs the real `claude`. The owner's real prompt through the app is `ts-0083-uf`. Stage 3d is split (2026-11-15): `ts-0086-tm` to `ts-0092-tw`, built the same way. A fake ACP child comes first, then the session (handshake and turn, profile, permission and cancel, model, outcomes and usage), then the daemon with the real shim. No item runs a real ACP agent. Wiring an ACP agent into file runs, and the first real profile, wait for Stage 6b. The protocol is written by hand, with no ACP crate. Each stage's Status line in the plan names the revision its items must come from. Stage 3e is split (2026-12-02): `ts-0243-zv` to `ts-0259-tq`, built the same way. The first item's measurements and the last item's real runs are the coordinating agent's, opt-in and ledgered; the owner makes and removes their temporary keychain. `ts-0258-ue` is built only if `ts-0243-zv` finds the refs cannot be narrowed. `ts-0245-bz` waits for `ts-0243-zv`'s results, so `ts-0246-ft` to `ts-0248-nz`, which read none, are built before it (2026-12-02); `ts-0249-zx` waits for both. The host card and the asks surface (`ts-0254-dc`, `ts-0255-jc`) are mocked in `docs/mockups/` for the owner before they are built. `ts-0257-gs`, which reads nothing of `ts-0254-dc` to `ts-0256-jw`, is built while that mock waits (2026-12-02); `ts-0258-ue` still waits for `ts-0256-jw`.

The rest of Stage 3f is split (2026-12-23): `ts-0342-dg` to `ts-0349-dz`. Stage 3g is split the same day: `ts-0451-xe`
to `ts-0455-wg`, built after Stage 10.
