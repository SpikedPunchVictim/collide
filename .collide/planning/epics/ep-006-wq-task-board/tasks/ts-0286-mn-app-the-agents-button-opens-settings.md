---
id: ts-0286-mn
kind: task
status: ready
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
