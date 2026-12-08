---
id: ts-0306-ea
kind: task
status: ready
title: "Settings: a title band"
owners: []
links:
  - { type: blocked-by, to: ts-0305-xn }
---

## Goal

Note 107 (mock round 16), title bands, in the app. The note, in the mock's words: "A title band is a full-width strip
at the top of a page. It holds three things: the page's name, a one-line scope, and the page's main action at the right.
It replaces the page heading and the line under it. Drawn on the Queue (Queue; every decision waiting on you, longest
wait first; Answer the oldest) and on Settings (Settings; choices for this board and for you; Back to the board). Only
these two. The band scrolls with the page; it is not sticky."

The app has one of the two pages today. Settings (`app/src/settings/SettingsPage.tsx`) draws an `<h1>Settings</h1>`,
the "for <board>" line and a "Back to the board" button in the first row of its card. The Queue is not a page yet: the
Queue tab is a `LaterPage` (`app/src/frame/LaterPage.tsx`) that says Stage 9a brings it, and the real list of questions
lives in the Loop page's `Queue` component (`app/src/loop/Queue.tsx`), under a heading "Collide". This item builds the
band as one component and puts it on Settings. The Queue's band waits for Stage 9a (see Notes), because there is no
Queue page to put it on and no "oldest" decision to answer from it.

## Success criteria

- A `TitleBand` component (new, `app/src/frame/TitleBand.tsx`) takes `name`, `scope` and `action` (a node, drawn at the
  right). It draws a full-width strip with the name as the page's `<h1>`, the scope after it in the muted colour, a
  spacer, and the action. It runs the width of the page, above the page's own card.
- Its look follows the mock's `.tband` rules in `docs/mockups/board.html`: a flex row that wraps, a gap, the band's
  background and a bottom border, the name in the large size at a heavier weight, the scope in the small muted size. The
  builder takes the numbers from those rules and from the app's existing tokens (the app's stylesheet already has a
  `--band` colour, light and dark); it invents none.
- The band scrolls with the page. It is not sticky and not fixed.
- Settings uses it: name "Settings", scope "choices for this board and for you", action the "Back to the board" button
  (the same `onBack`). The old heading row of the card goes: the `<h1>`, the "for <board>" span and the button are no
  longer drawn in the card. The board's name is not lost: the builder keeps "for <board>" where the mock draws it. The
  mock's scope line for Settings has no board name, so the builder reads the mock's Settings page and says in the Built
  section where the board name went (recommendation: in the scope, as "choices for <board> and for you", if the mock
  shows it so; otherwise as a small muted chip after the name).
- The heading keeps what `ts-0286-mn` gave it: a ref and `tabIndex={-1}`, so the focus lands on it when Settings opens
  from the Agents button. The `<h1>` inside `TitleBand` takes an optional `headingRef` for that, and the Settings test
  and spec for the focus still pass.
- There is one `<h1>` on the page. The page's `aria-label="Settings"` on its card stays.
- The "Open a board to see its settings." state still draws the band (name, scope, Back), so a person can leave.
- `LaterPage` and the Loop page's "Collide" heading are not changed: the note says "Only these two".
- The band has no other way to be sticky or hidden: no props for it.

## Tests

Write first, and see them fail:

- `app/test/title-band.test.tsx` (new): `TitleBand` draws the name as a level-1 heading, the scope after it, and the
  action; draws no action slot when `action` is not given; passes `headingRef` to the heading; draws no `position:
  sticky` or `fixed` class (the test reads the element tree for the classes).
- `app/test/settings-page.test.tsx`: the Settings page draws the band with name "Settings", the scope, and a "Back to
  the board" button that calls `onBack`; there is no second heading; with no board it still draws the band.
- `app/browser/fake-settings.spec.ts`: Settings shows the heading "Settings", the scope, and the button, in that row;
  the button returns to the board; after scrolling the page down the band has moved with it (its top is above the
  viewport top; it is not stuck).
- `app/browser/fake-ask.spec.ts` (the "Agents…" request from `ts-0286-mn`): the focus lands on the heading, as before.
- Existing specs that look for the old heading by role and name still pass without a change, or the builder changes only
  the selector.

## Notes

- Plan text to change (the coordinator writes it). 0.11 (Interface direction), after the list-states sentence from
  `ts-0309-ga`: "A page has a title band, not a heading: the page's name, one line of what it covers, and its main
  action
  at the right. The band runs the width of the page, scrolls with it and is not sticky. Settings has one; the Queue gets
  one when Stage 9a builds it. The other pages keep their headings." Stage 9a, the Queue bullet: "The Queue page opens
  with a title band: "Queue", "Every decision waiting on you, longest wait first", and the main action "Answer the
  oldest", which opens the longest-waiting decision (a button disabled when nothing waits)."
- Plan sections: 0.11 (Interface direction), Stage 9a. Notes: 107. Area: `app/src/frame/`, `app/src/settings/`.
- The Queue's band is left for Stage 9a on purpose. Until then the Queue tab is a `LaterPage` with no list, so a band
  there would have a name and a scope and no action that does anything. The Loop page's `Queue` has the questions, but
  the
  Loop page is the thin loop that Stage 9a replaces, and its heading is the product's name, not a page's. The item for
  Stage 9a takes `TitleBand` as it is.
- Decision for the owner: whether the Loop page should take a band now. Recommendation: no, as the note says "Only
  these two"; the Loop page is replaced in Stage 9a.
- Dependencies: none. It can be built at any point. It shares `SettingsPage.tsx` with `ts-0308-rm` (button words) and
  `ts-0310-dt` (list states in Settings), so build it before them, or rebase on their changes.
