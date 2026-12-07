---
id: ts-0286-mn
kind: task
status: done
title: "App: the Agents button opens Settings on Agents"
owners: []
links:
  - { type: blocked-by, to: ts-0285-jp }
---

## Goal

Stage 6d, "Left by Stage 6b": the Agents… button on the not-confined refusal, which opens Settings on its Agents tab
(`ts-0210-mz`, which is done and carried it). The Ask box shows `confinedWords` or `unacknowledgedWords`
(`app/src/ask/AskBox.tsx`) when the ask's agent is not confined. The latter says "Acknowledge it in Agents before you
ask", with nothing to click.

Since `ts-0210-mz`, the Settings-open state is held by `App` (`settingsOpen`, `setSettingsOpen` in `app/src/App.tsx`,
passed to `Frame` as `settingsOpen` and `onSettingsOpen`). What is still missing is the box's way to ask for it, and an
initial tab for `SettingsPage` (`<Tabs defaultValue="general">`, which has no prop; the tabs are `general`, `packs`,
`secrets` and `agents`).

## Success criteria

- An "Agents…" button sits beside the warning of the Ask box, in both its forms (a refusal before the ask, and the
  standing warning while a withheld ask runs). It is drawn only when the warning is. It does not appear beside "Collide
  could not check whether <agent> is confined" (`unknownWords`), since the Agents page cannot fix that. (Inferred: the
  carry names "the not-confined refusal"; the builder says if the unknown case should have it.)
- Clicking it closes the Ask box (its popover) and opens Settings on the Agents tab, for the board that is open.
  Settings opens on General as before from the gear.
- `SettingsPage` takes an optional `initialTab` prop (one of the four tab ids) and uses it as the tabs' starting value.
  Opening from the button again after the person moved to another tab shows Agents again (the page is keyed by the
  request, or the tab is controlled). Closing Settings returns to the board as it does.
- `AskButton` and `AskBox` take an `onOpenAgents` callback; `App` implements it with its `settingsOpen` state and a tab
  request held beside it. No new route, no new store.
- The button is a real button with an accessible name "Agents…", reachable by keyboard, and the focus lands in the
  Settings page.
- The Describe box (`describe`, the filter bar's) shows the same warning words today or none: the builder checks and
  keeps the behaviour as is.

## Tests

Write first:

- `app/test/ask-ui.test.tsx`: the button is drawn with the refusal and with the standing warning, not with a confined or
  unchecked agent, not with the unknown words; clicking calls `onOpenAgents` once.
- `app/test/settings-page.test.tsx`: `initialTab="agents"` shows the Agents tab; no prop shows General; a second request
  after switching tabs shows Agents again.
- `app/browser/fake-ask.spec.ts` or `fake-agents.spec.ts` (fake owner, the world with a red agent): the Ask box refusal
  has "Agents…", and one click shows the Settings page on its Agents tab.
- `app/test/ask-chip-lens.test.tsx` is unchanged and passes.

## Notes

- Plan: Stage 6d bullet "Left by Stage 6b" and criterion 8. Area: `app/src/ask/AskBox.tsx`, `AskButton.tsx`,
  `app/src/App.tsx` (`settingsOpen`), `app/src/frame/Frame.tsx`, `app/src/settings/SettingsPage.tsx`.
- Status of the two named items: `ts-0210-mz` is done and left this button; `ts-0190-tz` is done and left the view-level
  filter (`ts-0278-ae`). The button is not in the app today (checked: no "Agents…" text or `onOpenAgents` anywhere in
  `app/src`).
- This item has nothing to do with the task flow and can be built first or last. It is last in the order so that the
  chain of the board items is not split.

### Built

- `app/src/ask/AskBox.tsx`: new `onOpenAgents` prop; new `ConfinementWarning` (the error callout with the words and an
  "Agents…" button; no hook, so a test calls it and clicks the button in the tree it returns). `warningOf` now returns
  `{ words, agents }`: `agents` is true for the refusal (`unacknowledgedWords`), the standing warning (`confinedWords`)
  and the withheld run, and false for `unknownWords`, which keeps its plain callout with no button.
- `app/src/ask/AskButton.tsx`: new `onOpenAgents` prop. The box's click shuts the popover (`onClose`) and then calls it;
  `onCloseAutoFocus` of the popover is prevented for that close, so the focus is not given back to the Ask button.
- `app/src/settings/SettingsPage.tsx`: new `SettingsTabId` type and optional `initialTab` prop, the tabs' starting
  value. When it is given, the page's heading (`tabIndex={-1}`) takes the focus once. The tabs stay uncontrolled: a
  new request is a new page, by `key`.
- `app/src/App.tsx`: `settingsRequest` (`{ tab, n }`) beside `settingsOpen`; `openAgents` counts it up and opens
  Settings; `openSettings` (for the frame's gear, tabs and Back) clears it. The page's `key` is the board id and `n`.
  No `Frame` change, no route, no store.
- The Describe box (`DescribeBox.tsx`) shows no confinement warning today, only the Describe failure; checked and
  left as it is.
- Fake world `field-ask-unacknowledged` (`app/test/support/ask-world.ts`, `worlds.ts`): the ask world with a red
  agent nobody acknowledged.
- Tests. `app/test/ask-ui.test.tsx` ("the Agents… button beside the warning"): drawn with the refusal, the standing
  warning and the withheld run; not drawn for confined, unchecked, not read, unknown words, or an ended run; inside the
  warning's note; one `onOpenAgents` per click. `app/test/settings-page.test.tsx` ("the tab the page opens on"):
  General with no request, the named tab with one, only that tab's page shows. `app/browser/fake-ask.spec.ts`: the
  refusal's "Agents…" shuts the box, shows Settings on Agents, with the heading focused; a second request after
  moving to General shows Agents again, and the gear opens General; no button for an agent not red.
  `ask-chip-lens.test.tsx` is unchanged and passes.
- Red at runtime: with the button removed from `ConfinementWarning`, the three "is drawn" tests, "inside the
  warning" and the click test failed. With `initialTab` ignored, "is the tab a request names" and "shows the page of
  that tab" failed. With the button removed, two of the three new browser tests failed (the third, no button, passes
  by design). The "is not drawn" tests and "General with no request" pass before the change by design.
- The app has no DOM library, so the click is tested on the element tree of `ConfinementWarning`, and the real click
  and the focus in Chrome by the spec. UI check: the fake-owner spec (no real board's agent was changed); a
  screenshot of the refusal showed the warning with "Agents…" to its right, in the outline small button.

### Decisions for the owner

- The unknown case ("Collide could not check whether <agent> is confined") has no button. The Agents page reads the
  same usage and cannot fix a read that failed; a button there would lead to nothing to do. Alternative: add it so the
  person can look at Test. Recommendation: as built.
- Focus lands on the Settings heading, not on the Agents tab: the heading names the page, and a tab would announce
  only a tab. Alternative: focus the selected tab. Recommendation: as built.
- A second request while Settings is open remounts the page (key), so it reads its data again. Alternative: a
  controlled tab. Recommendation: as built; the read is short and the page is simple.

### Not done, by design

- Nothing left over. No plan text is needed.
