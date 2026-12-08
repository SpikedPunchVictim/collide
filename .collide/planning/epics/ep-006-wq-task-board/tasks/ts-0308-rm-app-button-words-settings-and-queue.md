---
id: ts-0308-rm
kind: task
status: ready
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
