---
id: ts-0310-dt
kind: task
status: done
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

### Built

`ListState`'s error now takes `onRetry` as optional: a read that cannot be repeated from where it is drawn shows the
error shape with no Retry (the item's rule). The audit, with the states each list can be in and the words chosen:

| List | File | Before | States now (words) | Denied |
| --- | --- | --- | --- | --- |
| Settings reads (General, Packs, Secrets, Power) | `settings/SettingsPage.tsx` (`Reading`) | "Reading…", red line | loading "Loading the settings/packs/secrets"; error "The packs could not be read." + reason + Retry (reads again) | none: the person's own files |
| Secrets | `settings/SecretsTab.tsx` | plain line | empty "No pack of this board asks for a secret." / "A secret shows here when a pack of this board asks for one." | none |
| General | `settings/GeneralTab.tsx` | table | read only: the registry always gives rows | none |
| Packs | `settings/PacksTab.tsx` | list | read (its loading and error are the page's `Reading`) | none |
| Agents | `settings/AgentsPanel.tsx` | "Reading the agents…", red line | loading "Loading the agents"; error "The agents could not be read." + Retry (`controller.load`) | none |
| Agents' usage | `AgentsPanel.tsx` | red line | error "Collide could not read the usage and the tests." + reason + Retry | none |
| Endpoint | `settings/EndpointCard.tsx` | "Reading the endpoint…", red line | loading "Loading the endpoint"; error "Collide could not read the endpoint's status." + reason + Retry (`controller.refresh`) | none |
| Endpoint clients | `EndpointCard.tsx` | plain line | empty "No client has called yet." / "A client shows here once it calls the endpoint with the token." | none |
| Follow-ups | `loop/Queue.tsx` | grey line | error "Collide could not read the follow-ups." + reason, no Retry (the next reload reads them) | none |
| Changed files | `loop/Queue.tsx` | plain line | empty "No files changed." / "The run ended without changing a file." | none |
| Boards (first open) | `App.tsx` | "Reading the boards…" | loading "Loading the boards" | none |
| Sources of an empty board | `firstrun/EmptyBoard.tsx` | "Reading the sources…" | loading "Loading the sources" | none |
| Share's files | `firstrun/Share.tsx` | "Reading what would be written…", red line | loading "Loading what would be written"; error "Collide could not read what would be written." + reason (the window is opened again to retry) | none |

Left as they are, with why: the repository list (`loop/Repository.tsx`) shows the boards the reload already read and a
folder's refusals, which are answers to an Open, not a list read; the held hosts (`HostCard.tsx`) are hidden while
there are none, by design (ts-0254-dc); the defaults banner lists the files the start found, never empty when drawn;
the add-a-pack and add-an-agent windows show a refusal of the person's action, not a list read; the endpoint's
rotate window repeats "No client has called yet." as a sentence of the question.

Denied: none of these reads something a person may not read (the person's own settings, keychain names, agents and
endpoint), so each has three states at most.

Tests: `settings-page.test.tsx` (the `Reading` error with Retry, the secrets' empty state, General's delayed loading),
`agents-page.test.tsx` (delayed loading, the error with and without Retry), `endpoint-card.test.tsx` (empty clients,
status error with and without Retry, delayed loading), `first-run.test.tsx` (no line before the delay),
`loop-view.test.tsx` (the follow-ups' error). No browser spec waited on the old "Reading…" words.

### Remaining

- The browser worlds with a read that fails and one that is empty (`fake-settings`, `fake-agents`, `fake-source-check`,
  `fake-hosts`, `fake-first-run`) were not added in this pass.
