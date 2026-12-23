---
id: ts-0308-rm
kind: task
status: done
title: "App: button words, Settings and Queue side"
owners: []
links:
  - { type: blocked-by, to: ts-0307-pf }
---

## Goal

Note 103 (mock round 16), second half: the button words of the Settings, first-run, board-frame and Queue side of the
app. The rule, the exempt words and the words the mock gives are in `ts-0307-pf`: read its Goal first. The audit method
is the same. This item covers the folders `item 4` does not.

Known single-verb or incomplete buttons (the builder confirms each and finds the rest): "Accept", "Accept, leave them
private", "Deny", "Discard", "Dismiss", "Open", "Allow once" and "Keep it" (`app/src/loop/Queue.tsx`); "Start"
(`loop/PromptBox.tsx`); "Open folder" (`loop/Repository.tsx`); "Dismiss" (`loop/LoopPage.tsx`); "Hide" and "Reveal"
(`settings/EndpointCard.tsx`); "Rotate…" and "Remove…" (`settings/EndpointCard.tsx`, `AgentCard.tsx`); "Add agent"
(`settings/AddAgentWindow.tsx`); "Not now" (`firstrun/Share.tsx`); "Check again" (`firstrun/FirstRunPage.tsx`);
"Review and trust…" (`firstrun/TrustWindow.tsx`); "Reset…" and "Dismiss" (`defaults/DefaultsBanner.tsx`); the copy
button (`firstrun/CopyButton.tsx`); "Start normally" (`App.tsx`). Where a refusal or a window is the noun, the rule's
exempt words apply.

## Success criteria

- The audit. The builder lists every button in `app/src/loop/`, `settings/`, `firstrun/`, `defaults/`, `App.tsx` and the
  files of `app/src/` that `item 4` does not list (the builder greps `app/src` for `<Button`, `<button` and
  `role="button"` and subtracts `item 4`'s folders). The list goes in this item's Built section: old words, new
  words, file. Cancel, Close and Retry are exempt. An ellipsis stays.
- Every button there names a verb and a noun. The words the note gives apply where the same button exists:
  "Replace ..." becomes "Replace the secret..." (the Secrets tab's button and `SecretWindow.tsx`),
  "Copy" becomes "Copy the command", "Copy the token" or "Copy the snippet" for the endpoint card and the first-run
  command (`settings/EndpointCard.tsx`, `endpoint-snippets.ts`, `firstrun/CopyButton.tsx`), "Dismiss" becomes "Dismiss
  the
  message" or "Dismiss the card" (a card is `SourceCheckCard` and the Queue's cards; a message is a refusal or a
  notice), "Stop" becomes "Stop the research" or "Stop Autopilot" where the app has them (it may not yet; the
  builder says so), "Accept..." becomes "Accept the plan..." or "Accept the run..." (the Queue's Accept is the run's).
  The `{confirm}` text of `settings/ConfirmWindow.tsx` is given by its callers, so each caller's word follows the rule.
  A button with no word from the note gets a verb and a noun in the note's style and is listed for the owner.
- A button whose text changes keeps one accessible name, the text. A pending state ("Asking…", "Checking…") keeps its
  words and the rule of the button it belongs to.
- No behaviour changes: no handler, disabled state or focus moves.
- A search of the whole of `app/src` finds no `Button` whose text is one word other than Cancel, Close and Retry (a
  one-word name that is also a noun phrase, such as a tab name, is not a button of this rule: the builder lists any
  it keeps).

## Tests

Write first, and see them fail:

- `app/test/button-words.test.tsx` (made by `ts-0307-pf`; extend it): the same check over these folders, with the
  expected names listed. If `item 4` has not landed, create the file with this folder's part.
- The tests and specs that find a button by its old name change with it: `app/test/loop-view.test.tsx`,
  `settings-page.test.tsx`, `agents-page.test.tsx`, `frame.test.tsx`, the first-run tests, `app/test/ask-ui.test.tsx`
  (for `AskBox`'s Agents… if touched), and the specs `app/browser/loop.spec.ts`, `fake-hosts.spec.ts`,
  `fake-source-check.spec.ts`, `fake-settings.spec.ts`, `settings.spec.ts`, `fake-first-run.spec.ts`,
  `first-run.spec.ts`, `fake-defaults.spec.ts`, `fake-agents.spec.ts`, `fake-review-moved.spec.ts`,
  `fake-follow-ups.spec.ts`, `fake-guard.spec.ts`, `fake-presence.spec.ts`, `fake-budget.spec.ts` and the `bridge-*`
  and `real-*` specs that press a changed button. Search `app/browser` and `app/test` for each old name.
- `app/browser/fake-settings.spec.ts`: one accessibility pass over each of the four Settings tabs and the three Settings
  windows (add a pack, add an agent, set a secret): every button name has two words or more, or is Cancel, Close or
  Retry.
- `app/browser/fake-first-run.spec.ts`: the same for the first-run page and the trust window.
- The real-agent specs run only with their opt-in, as today. Change their selectors with the rest, and say in the Built
  section that they were not run if the opt-in was off.

## Notes

- Plan text: the same sentence as `ts-0307-pf` (one of the two items adds it; the coordinator writes it once).
- Plan sections: 0.11 (Interface direction), revision 38 (note 88's list). Notes: 103 (and 88). Area: `app/src/loop/`,
  `settings/`, `firstrun/`, `defaults/`, `App.tsx`, `frame/` files that `item 4` leaves.
- The mock's "Review and trust…" breaks the note's own rule (two verbs, no noun). The builder keeps it as the mock draws
  it unless the coordinator says otherwise; the Decisions list in the Built section names it.
- Dependencies: none; it is last of the two so that the shared test file exists. Run it before `ts-0309-ga`, which adds
  buttons (Retry, and the denied state's one button) that follow the same rule.

### Built

Audit of `app/src` outside the Tasks page-side folders. A button named by data (a changed file, a version chip, a pack,
a host, a row's name) is not an app word and was left. Every other button was read in its file and checked in the
unit tests by the words it shows and the name it keeps.

| Button | File | Old words | New words |
| --- | --- | --- | --- |
| Confirmation, accept | `loop/Queue.tsx` | Accept | Accept the request |
| Confirmation, dismiss | `loop/Queue.tsx` | Dismiss | Dismiss the card |
| Row with a run | `loop/Queue.tsx` | Open | Open the run |
| Permission, allow | `loop/Queue.tsx` | Allow once | Allow the request once |
| Permission, deny | `loop/Queue.tsx` | Deny | Deny the request |
| Review, accept | `loop/Queue.tsx` | Accept | Accept the run |
| Review, discard | `loop/Queue.tsx` | Discard | Discard the run |
| Discard question, keep | `loop/Queue.tsx` | Keep | Keep the work |
| Follow-up question, keep | `loop/Queue.tsx` | Keep and accept | Keep the follow-ups and accept the run |
| Follow-up question, private | `loop/Queue.tsx` | Accept, keep private | Accept the run, leave the follow-ups private |
| Host card, deny | `loop/HostCard.tsx` | Deny | Deny the host |
| Host card, revoke | `loop/HostCard.tsx` | Revoke | Revoke the host (name stays Revoke <host>) |
| Source check, dismiss | `loop/SourceCheckCard.tsx` | Dismiss | Dismiss the card |
| Source check, copy | `loop/SourceCheckCard.tsx` | Copy | Copy the command |
| Prompt box, start | `loop/PromptBox.tsx` | Start | Start the run |
| Refusal, dismiss | `loop/LoopPage.tsx` | Dismiss | Dismiss the message |
| Copy button | `firstrun/CopyButton.tsx` | Copy | Copy the command (default; a `words` prop) |
| Token, show/hide | `settings/EndpointCard.tsx` | Reveal / Hide | Reveal the token / Hide the token |
| Token, copy | `settings/EndpointCard.tsx` | Copy | Copy the token |
| Token, rotate | `settings/EndpointCard.tsx` | Rotate… | Rotate the token… (window confirm: Rotate the token) |
| Snippet, copy | `settings/EndpointCard.tsx` | Copy | Copy the snippet (name: Copy the snippet, with the token in it) |
| Agent card, acknowledge | `settings/AgentCard.tsx` | Acknowledge… | Acknowledge the warning… (confirm the same) |
| Agent card, remove | `settings/AgentCard.tsx` | Remove… | Remove the agent… (confirm: Remove the agent) |
| Add an agent window | `settings/AddAgentWindow.tsx` | Add | Add the agent |
| Secret rows | `settings/SecretsTab.tsx` | Set… / Replace… | Set the secret… / Replace the secret… |
| Defaults banner, start | `defaults/DefaultsBanner.tsx` | Start normally | Start with my settings |
| Defaults banner, reset | `defaults/DefaultsBanner.tsx` | Reset… | Reset my settings… |
| Reset window | `defaults/DefaultsBanner.tsx` | Move them aside | Move the files aside |
| Reset notice | `defaults/DefaultsBanner.tsx` | Dismiss | Dismiss the message |
| Defaults error page | `App.tsx` | Start normally | Start with my settings |

Kept as they were, each already a verb and a noun, an exception, or named by data: Cancel, Close, Retry; Accept the
plan words do not exist in the app yet (the confirmation row is the generic one, see Decisions); Keep in the plan,
Send back, Make it one…, Check again, Not now, Open without it, Trust and open, Review and trust…, Open folder (in
`loop/Repository.tsx`), Yes, delete this work, Run git init, Check this folder, Open the board, Test this agent,
Save to keychain, Review the pack, Add the pack, Add a pack…, Add an agent…, Fetch from <host>.

One-word buttons left, with the reason:
- `JSON` and `opencode` on the endpoint card: the two kinds of snippet, named by the file format and the client.
  The other two kinds are two words (Claude Code, Address only).
- `Settings` and `Boards` in `frame/Frame.tsx` and `frame/BoardMenu.tsx`: they name a place, like a tab, and sit
  in the header outside every page the two Playwright passes cover. Item 4 left them.
- `Delete` on a snapshot row in `field/ViewPicker.tsx`: item 4 kept it (accessible name "Delete the snapshot <name>").

A search of `app/src` for a `Button` whose text is one word finds only those, Cancel, Close and Retry. The app has no
Stop the research or Stop Autopilot button: a search of `app/src` for "Stop" and "Autopilot" finds only the
Up-next sentence in `drawer/EpicDrawer.tsx`.

Row buttons keep their `aria-label` (Revoke <host>, Remove <id>, Acknowledge <id>, Test <id>, Replace <name>, Set
<name>), so a name stays one name while the visible words changed. A pending or done state keeps its words: the copy
buttons show Copied under the name they had before (a button's name is its `aria-label`), and Testing… stays. No
handler, disabled state or focus move changed.

Tests.
- `app/test/button-words.test.tsx` extended to 38 tests: the Loop page (the run box, confirmations, permission, review,
  the discard and follow-up questions, the refusal, the host cards, the source-check card), Settings (the endpoint
  card, the secret rows, the secret and add-agent windows, the Agents panel), the first run (the page, Copy the command,
  the git window, the empty board, the Share banner and window, the trust banner and window) and the defaults banner.
  Seen red before the source changed: 23 of the 38 failed with the old words received.
- Updated to the new names, with no loosened pattern: `loop-view.test.tsx`, `endpoint-card.test.tsx`,
  `first-run.test.tsx`, `defaults.test.tsx`, and the specs `first-run`, `fake-first-run`, `fake-source-check`,
  `fake-status-check`, `fake-guard`, `fake-presence`, `bridge-hosts`, `fake-hosts`, `fake-budget`, `loop`,
  `fake-review-moved`, `fake-follow-ups`, `fake-agents`, `bridge-endpoint`, `bridge-agents`, `fake-defaults`,
  `defaults`, `settings`, `fake-settings` and `support/real-flow.ts`. After the copy name became steady, the Copied
  checks read the button by its steady name and check its text.
- New in `app/browser/fake-settings.spec.ts`: one pass over General, Packs, Secrets and Agents and the three windows
  (add a pack, add an agent, set a secret). New in `app/browser/fake-first-run.spec.ts`: one pass over the first-run
  page and the trust window. Both use `app/browser/support/button-words.ts`. Their first runs were red (they named
  `Settings`, `Boards`, the tab names, `JSON` and `opencode`); I then scoped them to the main part, left tabs out, and
  allowed the two snippet kinds. They were written after the source change, so they were not seen red on an old word;
  the unit tests carry that.
- The Playwright run after the first full `pnpm test` showed four failures of my own making (a `Settings` match that
  also matched "Start with my settings", and three `Copied` or `Replace…` names); all four were fixed in the specs.
- Real-agent specs (`bridge-*`, `drive`, `look` and the ones using `support/real-agent.ts` and `real-flow.ts`) have
  their selectors changed. They run only with their opt-in, and I did not run `collide run` or `claude`: the ones that
  need a real agent did not run.

Checks: cargo build, clippy `-D warnings` and fmt green; `pnpm build:packs` (also with `--out` a temp folder);
`pnpm typecheck`; `pnpm --filter @collide/app build`; `pnpm check`. See below for the last full `pnpm test`.

### Decisions for the owner

- Confirmation row "Accept the request": one row serves a CLI request for a proposal and one for a question, so the
  generic noun is built. The note's "Accept the plan…" does not fit those. Recommend keeping it. The other choice is
  to say "Accept the plan" only when the confirmation is for a plan.
- "Review and trust…" stays as the mock draws it (two verbs, no noun), by the coordinator's pick. The other choice is
  "Review the pack…".
- "Open folder" in `loop/Repository.tsx` stays (coordinator). It matches the same words in `frame/BoardMenu.tsx`.
- Kept as the mock draws them: Check again, Not now, Open without it, Trust and open, Make it one…, Send back, Keep
  in the plan. They are a verb and a noun, or a choice.
- Row buttons keep their `aria-label`, so the visible text differs from the name ("Replace the secret…" shows, the
  name is "Replace apiKey"). Both start with the verb; this matches `ts-0307-pf`. The other choice is the name "Replace
  the secret apiKey", which changes every spec that finds a row button by name.
- Hide/Reveal the token is one toggle button whose words change with its state; its name changes with it.
- The daemon's refusal in `host/src/daemon.rs` (`refused_in_defaults`) still says "Start normally to change them".
  Rust is outside this item. Recommend rewording it to "Start with my settings to change them".
- One-word buttons kept: `JSON` and `opencode` (kinds of snippet), `Settings` and `Boards` (frame places, item 4's
  area), `Delete` on a snapshot row (item 4). Recommend adding them to the plan's list of kept nouns.
- The plan text is the same sentence as `ts-0307-pf` (the coordinator writes it once). `IMPLEMENTATION_PLAN.md` also
  names "Start normally" and "Reset…" for the defaults banner; those should read "Start with my settings" and "Reset
  my settings…".

### Reviewer

- Words checked against the mock. Where the mock gives a button's words they match (Copy the command, Copy the token,
  Copy the snippet, Dismiss the card, Dismiss the message). The mock's bare words that remain (Rotate, Acknowledge,
  Set, Revoke, Open, Start, Add, Discard…) are the buttons note 103 left for this item; the rule applies. The mock's
  "Keep the follow-up" is a planning session row, not the Queue's accept question, so the Queue's own words stand.
- Done by the reviewer, as the builder recommended: the daemon's defaults refusal (`refused_in_defaults` in
  `host/src/daemon.rs`) now says "Start with my settings to change them", to match the renamed button; three test
  titles in `defaults.spec.ts` and `fake-defaults.spec.ts` follow. Two lines over 121 characters wrapped
  (`fake-agents.spec.ts`, `settings/SecretsTab.tsx`).
- Coordinator reran (2026-12-12): `cargo fmt --check`, build, `cargo nextest` on the 56 defaults tests; `pnpm
  typecheck`; `button-words` (38 pass); Playwright `fake-agents`, `fake-defaults`, `fake-settings`, `fake-first-run`,
  `fake-remove` (73 pass, including the builder's one flake). Red: with Start the run put back to Start, the prompt
  box test fails.
- Plan text (rev 44): IMPLEMENTATION_PLAN.md still names "Start normally" and "Reset…".

### Not done, by design

- No Stop the research or Stop Autopilot button was changed: the app has none.
- The mock (`docs/mockups/board.html`) and `IMPLEMENTATION_PLAN.md` were not edited.
- The Rust daemon string above was not changed.
- No change to the Tasks page-side folders, to any handler, disabled state or focus move.
