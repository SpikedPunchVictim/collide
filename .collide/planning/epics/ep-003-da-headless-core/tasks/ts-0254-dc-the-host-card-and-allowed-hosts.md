---
id: ts-0254-dc
kind: task
status: ready
title: "The host card and allowed hosts on the Loop page"
owners: []
links:
  - { type: blocked-by, to: ts-0253-et }
---

## Goal

What the person sees on Stage 3c's Loop page for a guarded run (Stage 3e, "A host the run wants"; Stage 3c's revision 36
note): why a call asks, the host card with Allow for this run, Allow once and Deny, and the run's allowed hosts with
Revoke. The card for a host that serves git offers Allow once and Deny only, with the warning of 0.11. Stage 9a replaces
the card with the Queue and Stage 9b moves the list of hosts to Tracks, so this builds in `app/src/loop/` only.

## Success criteria

- **The host card** (`app/src/loop/Queue.tsx`, beside the permission card and its `QueueActions`): for a host item
  of `ts-0253-et` it names the host, the run's phase and role, and offers three buttons: Allow for this run (with the
  words "this host, for this role, until the run ends"), Allow once and Deny. `QueueActions` gains the actions.
  Buttons only: the Loop page has no keyboard triage (the `r` key of 0.11 belongs to the Queue, Stage 9a).
- **A git host** shows Allow once and Deny and no Allow for this run, with the warning "a script in this run could
  push with your saved sign-in" (0.11; open question 33). If `ts-0243-zv` found the keychain unreachable from the
  sandboxed Bash, the warning's wording is the owner's to change; the card is built with the stage's wording until
  then. Which hosts count as git hosts comes from the daemon's item, not a list in the page.
- **Why a call asks.** The existing permission card shows the reason `ts-0252-zh` carries: for a host, the host; for
  a Claude ask, `decision_reason_type` and its text (S15 R2). A card with no reason shows none, never an empty line.
- **The run's allowed hosts**: while a run is live, the page lists its held allows, one row per host with its role
  and a Revoke button. After Revoke the row is gone and the next request shows the card again. After the run ends the
  list is empty. The rows come from the run's events through the bridge, not from a page-side copy.
- **Words.** All text is plain words: no "egress", "allowlist" or event names. The card says what a yes covers and
  for how long.
- **The refused kinds.** A host the daemon refuses (a git host's Allow for this run, a Revoke after the run ended)
  shows the daemon's message next to the card, as other refusals do.
- The bridge (`app/src/owner/`), the fake owner (`app/test/support/`, `app/browser/` fakes) and the generated types
  take the new kind and the Revoke method.

## Tests

Write these first:

- Vitest, in the style of `app/test/loop-view.test.tsx` and `loop-page.test.ts`: the host card shows the host, role
  and three buttons; each button calls its action with the item id; a git host shows two buttons and the warning; a
  held-hosts row shows host and role and calls Revoke; after Revoke the row is removed; a run that ended shows no
  rows; a daemon refusal shows its message.
- Vitest: the permission card shows `decision_reason_type` and text, and nothing when the reason is absent.
- Browser spec through the fake owner (`app/browser/fake-*.spec.ts`, as `loop.spec.ts`): a host request arrives, the
  card shows, Allow for this run clears it and lists the host, a second request for the same host does not show a card,
  Revoke makes the next request show one again, and a git host shows no Allow for this run.
- Bridge spec (`app/browser/bridge-*.spec.ts`) against the real daemon with fake Claude: one host request answered
  with Allow once, one with Allow for this run, one Revoke. No real `claude` in tests; the test rule of
  `ts-0214-rz`'s Notes holds.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "A host the run wants" and the host-card criterion; Stage 3c's revision 36 note;
  0.11
  (the Queue's host row and the git-host warning); open question 33.
- Collide holds the allow, not the agent (0.3). The page never says Claude "remembers" a host unless `ts-0243-zv` found
  it does (`ts-0253-et`'s Revoke note).
- No new dependency. Area: `app/src/loop/`, `app/src/owner/`, the test fakes and the browser specs.
