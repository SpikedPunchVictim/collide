---
id: ts-0307-pf
kind: task
status: ready
title: "App: button words and the Task drawer, Field side"
owners: []
links:
  - { type: blocked-by, to: ts-0306-ea }
---

## Goal

Notes 103 and 104 (mock round 16, from round 13's note 88 list), first half: the button words of the Field side of the
app, and the name "Task drawer". The second half, the Settings, first-run and Queue side, is `ts-0308-rm`. They are
split by folder so that no two builders edit one file.

Note 103, in its words: "Every button names a verb and a noun: "Copy the command", not "Copy". Cancel, Close and Retry
stay as they are, since the dialog or the failed step is the noun." The mock changed the 10 most seen words, 31 buttons:
Copy becomes Copy the result, Copy the command, Copy the token or Copy the snippet. Keep becomes Keep the view or Keep
the follow-up. Clear becomes Clear epics or Clear the epic. Send becomes Send the message. Dismiss becomes Dismiss the
message or Dismiss the card. Undo becomes Undo the view. Stop becomes Stop the research or Stop Autopilot. Pin and Unpin
become Pin the result and Unpin the result. Accept... becomes Accept the plan... or Accept the run.... Replace...
becomes Replace the secret.... The note says about 47 more single-verb buttons in the mock follow "in the app item".
That is a count of the mock. The app's own buttons are a different set, so this item audits the app (below) and does
not use the number.

Note 104, in its words: the side view that opens on a task is called "the panel", "the task panel" and "the run's
panel" in the notes, and "drawer" in the code and in the item titles. "Pick one: "Task drawer"." The mock uses it "in
the aria-labels (the drawer, its width grip, the way back through it), in the Close button's label and in the scenario
names". "Older notes keep their old words as a record. The plan session's proposal panel is another thing and keeps its
name."

What the app has today for 104: `aria-label="Task drawer"` (`app/src/drawer/DrawerView.tsx`, `GoneDrawer.tsx`),
`"Task drawer width"` (`Drawer.tsx`), `"Back through the drawer"` (`Crumbs.tsx`) and `"Epic drawer"`
(`EpicDrawer.tsx`) are already the new words. No visible text says "panel" for the drawer. What is left is the Close
buttons' name, the words in comments, test names and spec names, and any text the builder's search finds.

## Success criteria

- The audit. The builder lists every button the user can press in these folders: `app/src/field/`, `filters/`,
  `epics/`, `ask/`, `drawer/`, `peek/`, `frame/`, `planning/`, `markdown/`. A button is a `Button`, a `<button>`, and
  anything with `role="button"`, a menu item or a link that acts as one. The list (button, file, old words, new words)
  goes in this item's Built section. Cancel, Close and Retry are exempt. Names that end in an ellipsis (`…`) keep it.
- Every button in those folders names a verb and a noun. Known to break the rule today (the builder confirms, adds
  the rest, and drops any that is not a button): "Ask" (`ask/AskBox.tsx`), "Try" (`ask/TryExamples.tsx`), "Keep" and
  "Undo" (`ask/AskChip.tsx`), "Show it" (`ask/DescribeBox.tsx`), "Clear" (`filters/EpicBox.tsx`, `epics/LitLine.tsx`),
  "Back" (`peek/Peek.tsx`), "Plan…" (`planning/PlanningView.tsx`), "Open folder" (`frame/BoardMenu.tsx`), "Save view"
  and "Save snapshot", "Keep it" (`field/ViewPicker.tsx`), "Add to Up next" (`drawer/EpicDrawer.tsx`). The words the
  note gives are used where the same button exists in the app: Keep the view, Keep the follow-up, Clear epics, Clear
  the epic, Dismiss the message, Dismiss the card, Undo the view, Copy the result, Copy the command, Copy the token,
  Copy the snippet. Where the app has a button the note gives no word for, the builder picks a verb and a noun in the
  note's style and lists it for the owner (Decisions in the Built section).
- A button whose visible text changes keeps one accessible name, that text. `aria-label` is used only where the text is
  an icon or where note 104 says so below.
- Note 104: the Close buttons of the drawer (`DrawerView.tsx`, `GoneDrawer.tsx`, and `EpicDrawer.tsx`) keep the visible
  text "Close" and get the accessible name "Close the task drawer" ("Close the epic drawer" on the epic's). The visible
  word is inside the name, so a person who says "Close" is understood. The task drawer's name is spelled "Task drawer"
  in every user-visible string and `aria-label`. A search of `app/src` for "panel", "the run's panel" and "task panel"
  in strings finds none for the drawer.
- Comments, test names and spec names that call the drawer "the panel" (for example the epic's panel in
  `app/browser/fake-epics.spec.ts` and `app/src/epics/model.ts`) say "drawer". The plan session's panel and
  `AgentsPanel` are other things and keep their names.
- No behaviour changes. Keyboard names (`keyWords` in `app/src/frame/actions.ts`) and titles that say the shortcut keep
  working; a `title` that repeats the old word is updated.

## Tests

Write first, and see them fail:

- `app/test/button-words.test.tsx` (new): for the components of these folders that render to text without a browser
  (`app/test/support/mini-dom.ts` is the helper the app uses), every button's accessible name has two words or more, or
  is Cancel, Close or Retry. A test cannot tell a verb from a noun, so it also keeps the list of names the audit
  chose, one for each button, and fails on a name not in it. A name that cannot be drawn without a browser is covered by
  the spec below.
- The tests that find a button by its old name change with it: search `app/test` and `app/browser` for each old name
  (`ask-ui.test.tsx`, `ask-chip-lens.test.tsx`, `view-picker.test.tsx`, `filters-page.test.tsx`, `drawer.test.tsx`,
  `peek` tests, `fake-ask.spec.ts`, `fake-lens.spec.ts`, `fake-filters.spec.ts`, `fake-epics.spec.ts`,
  `fake-drawer.spec.ts`, and the `bridge-*.spec.ts` files). They fail first, then pass.
- `app/test/drawer.test.tsx`: the Close button has the name "Close the task drawer" and shows "Close"; the gone drawer
  and the epic drawer name theirs.
- `app/browser/fake-drawer.spec.ts`: `getByRole('button', { name: 'Close the task drawer' })` closes the drawer; the
  drawer's `aria-label` is "Task drawer", its grip "Task drawer width", the path bar "Back through the drawer".
- A Playwright accessibility pass that reads every button name on the Field, with a task drawer open and an epic
  drawer open, and fails on a name of one word that is not Cancel, Close or Retry: put it
  in `app/browser/fake-field.spec.ts` as one test. The builder keeps it fast.

## Notes

- Plan text this item changes (the coordinator writes it). In 0.11, Interface direction, add: "Every button names a verb
  and a noun ("Copy the command", not "Copy"). Cancel, Close and Retry stay as they are (note 103). The side view that
  opens on a task is the Task drawer (note 104)." Revision 38's "a new name for the run's panel" is history and stays.
- Plan sections: 0.11 (Interface direction), revision 38 (note 88's list). Notes: 103, 104 (and 88). Area: the nine
  folders above.
- Open choices, with the item's pick: the rule is "a verb and a noun", and "Open folder", "Back" and "Plan…" are
  judgement calls (pick: "Open the folder", "Back to <place>" where the place is known, else "Go back"; "Plan the
  work…"). The builder lists each word it chose, so the owner can change one. The mock's "Review and trust…" (in
  `app/src/firstrun/TrustWindow.tsx`, `ts-0308-rm`) is two verbs and no noun; the note says nothing of it.
- Dependencies: none. It can run before or after `ts-0305-xn`; it touches different words.
