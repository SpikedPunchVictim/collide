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
note): why a call asks, the host card with Allow for this run and Deny, and the run's allowed hosts with Revoke. The
card for a host that serves git offers Allow for this phase and Deny only, with the warning of 0.11. Stage 9a replaces
the card with the Queue and Stage 9b moves the list of hosts to Tracks, so this builds in `app/src/loop/` only.

## Success criteria

- **The host card** (`app/src/loop/Queue.tsx`, beside the permission card and its `QueueActions`): for a host item
  of `ts-0253-et` it names the host, the run's phase and role, and offers two buttons: Allow for this run (with the
  words "this host, for this role, until the run ends") and Deny. There is no Allow once (owner, 2026-12-02: Claude
  keeps an allow until its session ends, `ts-0243-zv`). `QueueActions` gains the actions.
  Buttons only: the Loop page has no keyboard triage (the `r` key of 0.11 belongs to the Queue, Stage 9a).
- **A git host** shows Allow for this phase (with words saying the next step of the run asks again) and Deny, and no
  Allow for this run, with the warning "a script in this run could push with your saved sign-in" (0.11; open
  question 33). `ts-0243-zv` found the keychain readable from the sandboxed Bash, so the warning stands. Which hosts
  count as git hosts comes from the daemon's item, not a list in the page.
- **Why a call asks.** The existing permission card shows the reason `ts-0252-zh` carries: for a host, the host; for
  a Claude ask, `decision_reason_type` and its text (S15 R2). A card with no reason shows none, never an empty line.
- **The run's allowed hosts**: while a run is live, the page lists its held allows, one row per host with its role
  and a Revoke button. After Revoke the row is gone, and the next request, from the next phase on, shows the card
  again; the row's words say the host stays reachable until the current phase ends. After the run ends the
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
  and two buttons; each button calls its action with the item id; a git host shows its two buttons and the warning; a
  held-hosts row shows host and role and calls Revoke; after Revoke the row is removed; a run that ended shows no
  rows; a daemon refusal shows its message.
- Vitest: the permission card shows `decision_reason_type` and text, and nothing when the reason is absent.
- Browser spec through the fake owner (`app/browser/fake-*.spec.ts`, as `loop.spec.ts`): a host request arrives, the
  card shows, Allow for this run clears it and lists the host, a second request for the same host does not show a card,
  Revoke makes the next request show one again, and a git host shows no Allow for this run.
- Bridge spec (`app/browser/bridge-*.spec.ts`) against the real daemon with fake Claude: one host request answered
  with Allow for this phase (a git host), one with Allow for this run, one Revoke. No real `claude` in tests; the
  test rule of `ts-0214-rz`'s Notes holds.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "A host the run wants" and the host-card criterion; Stage 3c's revision 36 note;
  0.11
  (the Queue's host row and the git-host warning); open question 33.
- Collide holds the allow, not the agent (0.3). Claude also keeps an allow until its session ends (`ts-0243-zv`), which
  is why Revoke and a git host's allow take effect from the next phase (`ts-0253-et`'s Revoke note).
- No new dependency. Area: `app/src/loop/`, `app/src/owner/`, the test fakes and the browser specs.
- Carried from `ts-0253-et` (review): `run.record` does not carry the run's held hosts; add them (host and role) so
  the page can show what is held and offer Undo and Revoke. And a card already pending for the same host when Allow
  for this run is given still asks: decide with the card whether that answer also settles it.
- The mock (`docs/mockups/board.html`, round 11, notes 64 to 69 and 74) was approved as drawn (owner, 2026-12-04).
  Its words win where they differ from the criteria above. Under each button sits a line saying what a yes covers:
  Allow for this run, "<host>, for the <role> role, until this run ends. You can revoke it."; Allow for this phase,
  "<host>, for this <phase> phase only. The next phase asks again."; Deny, "Claude is told no, and the run goes on."
  Allow for this run is the filled button and comes first; Allow for this phase is not filled. "Why it asks:" names
  the reason in plain words, then its text. A refusal reads "Collide refused that." and the daemon's message. The
  rows read "Host you allowed", "For" ("<role> role"), "Since" and Revoke, with the caption "Revoke: from the run's
  next phase, you are asked again for the host; the phase running now keeps it. Every one ends when the run ends."
  Note 64's second place (the task's panel) is Stage 9a's; on the Loop page the card sits with the permission cards.
- No Undo: the approved mock has Revoke only.
- The two carries, decided (coordinating agent, 2026-12-04): `run.record` carries the run's held hosts (host, role,
  and since when), read from the daemon's held table, so the rows come from the daemon. When Allow for this run is
  given, any other card still open in the same run for the same host and role is answered `allow` by the daemon
  (as a held host is, a `harness` decision with scope `run`), so no card asks for a host already allowed.

### Built

Daemon (two carries):

- `run.record` carries `held_hosts` (host, role, `since_ms`), read from the daemon's held table. `since_ms` is the
  `wall_ms` of the person's decision event, so a rebuilt table (restart) gives the same time. `HeldHostRecord` is in
  `core/src/owner/run.rs`; `pnpm gen` was run (`RunRecordResult` schemas and SDK types). The field is left out when
  empty.
- Allow for this run also answers the run's other open cards for the same host and role (`Phases::settle_open_hosts`
  in `host/src/phases.rs`). Each is answered `allow` as a `harness` decision, scope `run`, actor workflow, with its
  `permission.answered`. No second `permission.requested` is written. Allow for this phase and Deny leave other cards
  asking.

Page (`app/src/loop/`):

- `HostCard.tsx` (new): `WhyItAsks`, `HostCard` and `AllowedHosts`. A host that serves git (the item's `host.git`,
  the daemon's word) shows Allow for this phase, Deny and the warning, and no Allow for this run. Any other host shows
  Allow for this run (filled, first) and Deny. Each button has the mock's caption under it, joined with
  `aria-describedby`. "Hosts you allowed" is a table (host, "<role> role", since, Revoke) with the mock's caption. It
  shows only when the run is live and holds something.
- `Queue.tsx`: a `network_host` item with a host shows the card; a permission card shows "Why it asks:" with the
  reason type in words, then the reason as markdown that cannot run. An unknown type reads "Another reason", never the
  raw type; nothing shows when the call gave neither.
- `loop.ts`: `allowHostForRun`, `allowHostForPhase`, `denyHost`, `revokeHost`; `network_host` is a followed kind and
  `guard.decision` reloads the record, so a hold or revoke from another window shows. A refusal of the daemon shows
  a red line in the card (or under the hosts, for Revoke), and the item stays.
- `words.ts`: the mock's words (`gCardHtml`, `gWhyHtml`, `GREASON`).

Tests (names are the tests'):

- Rust: `host_allows.rs` `allow_for_this_run_also_answers_the_other_open_card_for_the_same_host_and_role`,
  `allow_for_the_phase_leaves_the_other_open_card_for_the_same_host_asking`,
  `run_record_carries_the_held_hosts_with_role_and_time_until_revoked_or_the_run_ends`,
  `run_record_has_no_held_hosts_after_the_run_ended`; `held_hosts.rs` `an_allow_is_held_since_the_time_of_its_event`.
- Vitest: `loop-view.test.tsx` (why it asks, the host card, the hosts you allowed: 29 tests) and `loop-page.test.ts`
  (a host the run wants: 16 tests).
- Playwright: `fake-hosts.spec.ts` (5 tests, fake owner, world `host-asks`) and `bridge-hosts.spec.ts` (1 test: the
  real daemon with fake Claude; a git host allowed for the phase, a second host for the run, Revoke, Deny).

Seen red at runtime, by stubbing the new behaviour and restoring it: with `settle_open_hosts` a no-op and the record's
held hosts empty, the first and third Rust tests above failed. With the card, the reason words, the list and the
reload on `guard.decision` stubbed, 17 vitest tests failed. With the card not drawn, all 5 of `fake-hosts.spec.ts`
failed. With `revokeHost` a no-op, `bridge-hosts.spec.ts` failed. After the review (note 74), the refusal tests
were written first and seen red: 8 vitest tests failed before the card and the hosts section held the refusal. The
`since` test of `held_hosts.rs` is a compile check (it does not build without the new argument) and was not run red.

### Decisions for the owner

- A refusal follows mock note 74 (approved as drawn): it is a red line (`role="alert"`) inside the card it came from,
  "Collide refused that." and then the daemon's message, and the card keeps its place and its buttons. A refused
  Revoke shows the same line under the table of "Hosts you allowed", and that section stays while the line shows, even
  when the daemon now reports no rows or the run ended. It is not also in the page's banner. It clears when the
  person answers again, when the card leaves the Queue, and with a change of run. A call that failed (not a refusal)
  and every other refusal still use the page's banner.
- Several host cards for one run show one at a time (the Loop page shows one card, the others under "Also waiting").
  Recommend leaving it; Stage 9a's Queue shows them all.
- The role shows as the daemon gives it ("collide/builder role"). Recommend leaving it until a role has a display
  name.
- "Since" shows the clock time (hh:mm) of the decision, not "12 min ago": an age needs a ticking clock the page has
  no use for yet.
- The list of hosts shows only for a live run; a run that ended shows none even if an old record is on the page.
  Recommend keeping it, as the daemon drops the holds with the run.

### Not done, by design

- No Undo (the approved mock has Revoke only). The card has no "Allow once": the plan dropped it (rev 37).
- The task's panel as a second place for the card is Stage 9a's; the list of hosts moving to Tracks is Stage 9b's.
- No real `claude` run (ts-0259's).

### Review (coordinating agent, 2026-12-04)

- A refusal first showed in the page's banner; the approved mock (note 74) puts it in the card. Fixed: a refused
  host answer shows its red line inside its own card, and a refused Revoke under the hosts table, with the section
  kept while the line shows. Vitest saw both red before the fix.
- Checked: the words match the approved mock; Allow for this run settles the run's other open cards for the same
  host and role only, as the daemon's own decision; `held_hosts` comes from the daemon's held table.
