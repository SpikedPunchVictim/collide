---
id: ts-0301-qy
kind: task
status: ready
title: "Board: mark an untrusted task"
owners: []
links:
  - { type: blocked-by, to: ts-0300-rw }
---

## Goal

The app marks an untrusted task, so that a draft item (and any issue whose author is not trusted) shows as untrusted.
BLOCKED until the owner has approved the mock note for it.

What exists. Core counts a task with no association, or an unknown one, as untrusted, and only OWNER, MEMBER and
COLLABORATOR as trusted (`core/src/domain.rs` `trust_of`; plan 0.9). `app/src/ui/call.ts` `trustedOf` applies the same
rule for the app's query variable. `ts-0295-yc` gives a draft no association. The app shows no per-task trust mark
today. The mock `docs/mockups/board.html` shows the launch lock for an untrusted author (`GSRC.trust`, "The task's
author is not trusted: every command asks"; scenario `g-launch-trust`) and the untrusted pack banner, but no mark on a
card or in the drawer and no draft item.

What this adds (plan: Stage 6c fifth criterion, "A draft item shows as untrusted"; 0.9).
- First, a mock note in `docs/mockups/board.html`: a draft item on a Projects board, on a card and in the drawer, with
  the mark and its words ("Untrusted: the author is not a collaborator" or the owner's), and the same mark on an issue
  by an outside author. The owner approves it before the app is built.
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

- Area: `app/src/ui/call.ts` (`trustedOf`), the card and drawer components, `docs/mockups/board.html`.
- Needs a mock note: yes (the split's Mock notes, B).
- Owner decisions: the note's wording; whether Stage 5 issues get the mark too (the split recommends yes, one rule).
