---
id: ts-0214-rz
kind: task
status: ready
title: "Owner check: the bundled app's keychain, window close and judgement"
owners: []
links:
  - { type: blocked-by, to: ts-0232-fj }
---

## Goal

The owner's short check of Stage 6b in the bundled app, recorded as owner judgement. It covers what only the bundled
app shows, the endpoint token and a throwaway key in the login keychain and the real window's close during an ask,
and the owner's judgement of the walkthrough `ts-0228-dw` recorded.

Owner's decision (2026-11-29): the walkthrough is split. The coordinating agent walks the asks, Undo, snapshots, the
Agents page, Rotate and an external client through in the dev app (`ts-0228-dw`); this check keeps the rest.

A build agent never runs it. It never runs `tauri build`, never starts the app or a daemon against the owner's data,
and never runs `claude` or `opencode`. It writes the command lines and a short checklist under `### Owner
checklist`, from the code and from the Built sections of `ts-0199-xz` to `ts-0213-as` and the record of
`ts-0228-dw`. The owner runs them and records the result here as owner judgement, with what was awkward.

## Success criteria

- The endpoint token is in the login keychain under Collide's service, and in no file. Owner-run.
- On the Agents page, a throwaway key put in the keychain is in no file; it is removed after. Owner-run.
- Close the window during an ask and read the error. Owner-run.
- The differences `ts-0228-dw` and `ts-0205-qh` recorded are each closed or carried. Owner-run.
- The check records the time, the errors and what was awkward (R5), and the spend, within the cap.
- A line records the date Stage 6b is judged done by the owner.

## Tests

None by a build agent: this check is the owner's. The checklist names the automated tests it relies on, from
`ts-0199-xz` to `ts-0212-km`.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 6b, Success Criteria (Owner walkthrough; the owner's walkthrough also lists what to
  record). R5. Part L.
- What the checklist covers. The build agent fills in the exact commands once `ts-0228-dw` is done.
  - **Set up.** The owner builds the bundled app (`tauri build`) from `<collide checkout>`. S6's fixture board copied
    to `<scratch board>`. Say which steps use the real `HOME` and the login keychain, and how to remove what they
    leave (the throwaway key, the endpoint token if wanted).
  - **Keychain.** The endpoint token under Collide's service; a throwaway key; that neither is in a file.
  - **Close.** Close the window during an ask; the error.
  - **Record.** The time, the errors, what was awkward, the spend, and the date.
- **Owner's choice, recommendation taken (2026-11-24): the bundled app.** The keychain and the window's close are
  real only there.
- **Spend and time.** One ask with haiku for the close, within the $0.50 cap of 2026-11-24; about 15 minutes
  (2026-11-29).
- Area: this item's own text. No code.
- The test rule, for anything automated this check leans on: no test touches the real home, real launchd, a real
  daemon, the keychain or the network. Each test that runs the `collide` binary clears the environment
  (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp root, as `host/tests/common/mod.rs` `TempRoot`
  does. Keychain writes in tests go through `MemorySecretStore`, never the login keychain. The owner's own run here
  uses the bundled app, the real `HOME` and the login keychain by choice, where the checklist says so.
- Stage 6b item (revision 26 scope, split 2026-11-24; split again 2026-11-29). Items of Stage 6b run one at a time,
  in id order.
- Nothing a build agent runs here starts a model. The owner's check does, within the cap.

### Owner checklist

Written by the build agent once `ts-0228-dw` is done.
