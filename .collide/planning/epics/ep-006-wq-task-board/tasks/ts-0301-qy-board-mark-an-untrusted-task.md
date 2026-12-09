---
id: ts-0301-qy
kind: task
status: done
title: "Board: mark an untrusted task"
owners: []
links:
  - { type: blocked-by, to: ts-0300-rw }
---

## Goal

The app marks an untrusted task, so that a draft item (and any issue whose author is not trusted) shows as untrusted.
The mock is approved: note 109 of `docs/mockups/board.html` (owner, 2026-12-08, mock round 16).

What exists. Core counts a task with no association, or an unknown one, as untrusted, and only OWNER, MEMBER and
COLLABORATOR as trusted (`core/src/domain.rs` `trust_of`; plan 0.9). `app/src/ui/call.ts` `trustedOf` applies the same
rule for the app's query variable. `ts-0295-yc` gives a draft no association. The app shows no per-task trust mark
today. The mock `docs/mockups/board.html` shows the launch lock for an untrusted author (`GSRC.trust`, "The task's
author is not trusted: every command asks"; scenario `g-launch-trust`) and the untrusted pack banner, but no mark on a
card or in the drawer and no draft item.

What this adds (plan: Stage 6c fifth criterion, "A draft item shows as untrusted"; 0.9).
- The mock: note 109, scenario `s-untrusted`. Build to it, words included: a shield and "Untrusted" on the card
  and in the drawer's header, and one line saying why ("A draft item in a project has no author on record." or
  "Opened by someone outside acme/shop.", with the board's repo) and that the text reaches an agent only fenced as
  untrusted and a run on it asks before every command. The drawer's header row wraps (the mock's `.dh .row`).
- Then the app: one mark component, used on the card and in the drawer's header, fed by `trustedOf(task)`. The
  words say why in one line (a draft has no author association; an association other than the three trusted ones).
- The existing launch-lock words are unchanged.

## Success criteria

- A draft item shows the mark on its card and in its drawer. An issue by a COLLABORATOR shows none; one by a
  CONTRIBUTOR, or with no association, shows it.
- The mark's words are the same wherever it appears and do not name a person.
- Playwright cases on the fake daemon; a unit test of the words for each association value.

## Tests

Write these first. See each fail on today's app.

## Notes

- Area: `app/src/ui/call.ts` (`trustedOf`), the card and drawer components; `docs/mockups/board.html` (note 109, read
  only).
- Mock note: 109, approved as drawn (owner, 2026-12-08). Stage 5 issues get the mark too: one rule, as drawn.

### Built

- `app/src/field/trust.ts` (new): `trustedOf` moved here from `ui/call.ts` (which imports it; the `query` rule is
  unchanged), and `untrustWhy(task)`, the one place that makes the words. It gives null for a trusted task, and for a
  task with no provenance that is not a draft (the plan's files). A draft (`kind: draft`) gets "A draft item in a
  project has no author on record."; any other untrusted task gets "Opened by someone outside <owner/repo>." Both
  end with "Its text reaches an agent only fenced as untrusted, and a run on it asks before every command." The repo
  is read from the issue's key (`github:acme/shop#7`), or "this repo" when the key names none. No login is used.
- `app/src/components/untrusted-mark.tsx` (new): `UntrustedMark`, a warning-toned outline `Badge` with an inline shield
  (the mock's path) and "Untrusted". Its title is "Untrusted: " and the words. The app has no icon dependency.
- `field/model.ts`: a chip `untrusted` (text "Untrusted", title the words), last on the card. `CardButton.tsx` draws it
  with `UntrustedMark`; `colours.ts` gives it the warning tone.
- `drawer/DrawerView.tsx`: the header row wraps (`flex-wrap`, the category words do not break), `UntrustedMark` follows
  the category words, and an info `Callout` under the title reads "Untrusted." and the words, as the mock's `flag info`.
- Tests: `test/trust-words.test.ts` (the words for OWNER, MEMBER, COLLABORATOR, nine other values, none, null, a draft,
  a key with no repo, no provenance, no login, and agreement with `trustedOf`), `test/trust-mark.test.tsx` (the chip,
  the card on the page, the drawer's mark, line, order and wrap, no login), `browser/fake-untrusted.spec.ts` (8
  Playwright cases). The world `untrusted` (`test/support/worlds.ts`, `untrustedWorld`) has a draft, three issues and
  a plan task.
- Red at runtime, with `untrustWhy` stubbed to return null: 15 of 19 in `trust-words`, 6 of 9 in `trust-mark` (no chip,
  no mark on the page, no mark or line in the drawer, no wrap class), and 6 of 8 Playwright cases (the mark not found
  on the three cards and in the drawers, the tooltip). The two that pass by nature are the "no mark" cases. The wrap
  case also failed with `flex-wrap` taken out (two elements past the header's edge).

### Decisions for the owner

1. The repo in the words is the issue's own, read from its key, not the board's `github_origin`. It is what GitHub's
   association is measured against, it is right on a board of several repos, and the card needs no board plumbing.
   Alternative: the board's origin, passed to every card. The two are the same for a one-repo board. Recommend the key.
2. A task whose source reports no provenance (the plan's files) shows no mark, as in the mock (`'assoc' in t`). Core's
   view variable `trust` calls such a task untrusted, and `query`'s `trusted` is false for it. The mark follows the
   mock. If the plan's tasks should count, the mark would show on every plan card. Recommend as built.
3. The pack gives a draft its creator's login when GitHub names one, so "has no author on record" is about the
   association, not the login. It is the approved wording. A truer line would be "has no author association".
4. The card's tooltip is the mark's only why on a card, as drawn. The chip is last on the card.

- Reviewer (2026-12-08): took Decisions 1-4 as recommended. Checked the mark's promise against the daemon: core's
  `resolve_guard_mode` gives `ask everything` to an untrusted author, and today's board launch (`quick_run.rs`)
  takes only scratch tasks, so no GitHub task can be launched yet; plan 0.9 and Stages 3e, 8 and 9a require Stage
  9a's launch to pass a task's trust. Corrected that file's stale comment, which said Stage 6c would bring it.
  Re-ran the trust and Field tests (67), the whole app suite and the new Playwright spec (8). With issues never
  marked, 16 were red; restored.

### Not done, by design

- The launch lock's words are unchanged. Wiring a run's `ask everything` to a task's trust is the daemon's, and not
  in this item.
