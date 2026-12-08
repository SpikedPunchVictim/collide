---
id: ts-0310-dt
kind: task
status: ready
title: "App: list states in Settings, Loop page and first run"
owners: []
links:
  - { type: blocked-by, to: ts-0309-ga }
---

## Goal

Note 106 (mock round 16), second half: every other list of the app gets the four states of `ts-0309-ga`, each with its
own words, as the note says: "The rule holds for the Tracks, the drawer's lists, the Settings lists and every other
list; the app item gives each its own words." `ts-0309-ga` made the shared part (`ListState`) and drew the Queue, a
Field
column and the Field's own read. Read its Goal first: it has the note's four states in its words.

This item is the Settings lists, the Loop page's other lists and the first-run lists. `ts-0311-nv` is the drawer, the
epic
strip, the view picker, the board menu, the planning page, Peek and Tracks.

## Success criteria

- The audit. The builder lists every list the app draws (a list is anything that reads a collection and shows rows,
  cards or lines) and the state each has today. The list goes in this item's Built section, with the words chosen. The
  known ones, to be confirmed and added to:
  - Settings: the page's `Reading` (`app/src/settings/SettingsPage.tsx`: "Reading…" and the failure line), the Packs
    list (`PacksTab.tsx`), the Secrets list ("No pack of this board asks for a secret.", `SecretsTab.tsx`), the General
    list (`GeneralTab.tsx`), the Agents list and its usage rows ("Reading the agents…", "Collide could not read the
    usage
    and the tests", `AgentsPanel.tsx`, `AgentCard.tsx`), the endpoint card and its clients ("Reading the endpoint…",
    "No client has called yet.", `EndpointCard.tsx`), and the lists in the add-a-pack and add-an-agent windows.
  - The Loop page's other lists: the repository list (`app/src/loop/Repository.tsx`), the follow-ups and the diff in
    `loop/Queue.tsx` ("Collide could not read the follow-ups", "No files changed."), the held hosts (`HostCard.tsx`).
  - First run: the boards list (`app/src/App.tsx`, "Reading the boards…"), the empty board ("Reading the sources…",
    `firstrun/EmptyBoard.tsx`), "Reading what would be written…" (`firstrun/Share.tsx`), the defaults banner's list
    (`app/src/defaults/DefaultsBanner.tsx`).
- Each list uses `ListState` for the states it can be in. Not every list has all four: a list that cannot be denied
  (it reads nothing a person may not read) has three, and the builder says so for each in the list. A list that is in
  one state shows only that one; the four never merge.
- Each list's words say what is missing and when it fills (empty), what could not be read and why (error, with
  Retry), and who must act (denied). The words follow the note's pattern. Examples, from the mock's Queue and column
  (the builder writes the rest in the same voice, plain and short): "Nothing here." and "A task shows here when it is
  ready to start."; "<Name> could not be read." and the reason.
- The small reads that show one line ("Reading the plan…") become the loading state, with the delay: a quick read
  shows nothing, so nothing flashes. The builder checks that a spec that waits on such text still waits (they will see
  the bars after about a second, or nothing).
- The lists inside a window or a popover keep their size while the state changes (no jump larger than the list's own).
- No behaviour changes except the states. Existing refusals that the app already shows in their own words (for example
  the endpoint's, the agents' usage error) keep their reason text; they gain the shape of the error state and Retry
  only where a read can be repeated.
- Where a list's data cannot say denied (no signal), the builder follows `ts-0309-ga`: build the state, wire the cases
  the data supports, and write the gap in the Built section.

## Tests

Write first, and see them fail:

- One unit test for each list's words, in the test file that holds the list today (`app/test/settings-page.test.tsx`,
  `agents-page.test.tsx`, `loop-view.test.tsx`, `frame.test.tsx` and the first-run tests): each state it can be in draws
  the state's
  parts; loading draws bars only after the delay (fake clock); error keeps the rows and has Retry.
- `app/browser/fake-settings.spec.ts`, `fake-agents.spec.ts`, `fake-source-check.spec.ts`, `fake-hosts.spec.ts` and
  `fake-first-run.spec.ts`: one world each with a read that fails and one that is empty. The
  assertion is the state's words and, for the failure, that Retry reads again and the rows come back.
- Specs that wait for a "Reading…" line are changed to wait for the content or for the state.
- Real-daemon specs (`bridge-*.spec.ts`): unchanged, and they pass.

## Notes

- Plan text: the same as `ts-0309-ga`'s (it writes the rule once).
- Plan sections: 0.11 (Interface direction). Notes: 106. Area: `app/src/settings/`, `loop/`, `firstrun/`, `defaults/`,
  `App.tsx`.
- Dependencies: blocked by `ts-0309-ga` (the part) and `ts-0305-xn` (the "as of" time), and best after `ts-0307-pf` and
  `ts-0308-rm` (button words). `ts-0311-nv` can run in either order with this one.
