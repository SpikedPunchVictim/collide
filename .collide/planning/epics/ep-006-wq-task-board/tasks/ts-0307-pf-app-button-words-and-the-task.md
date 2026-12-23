---
id: ts-0307-pf
kind: task
status: done
title: "App: button words and the Task drawer, Tasks side"
owners: []
links:
  - { type: blocked-by, to: ts-0306-ea }
---

## Goal

Notes 103 and 104 (mock round 16, from round 13's note 88 list), first half: the button words of the Tasks page side of
the app, and the name "Task drawer". The second half, the Settings, first-run and Queue side, is `ts-0308-rm`. They are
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

- The audit. The builder lists every button the user can press in these folders: `app/src/tasks/`, `filters/`,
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
- A Playwright accessibility pass that reads every button name on the Tasks page, with a task drawer open and an epic
  drawer open, and fails on a name of one word that is not Cancel, Close or Retry: put it
  in `app/browser/fake-tasks.spec.ts` as one test. The builder keeps it fast.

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

### Built

Audit of the nine folders. A button named by data (a card, an epic card and what is in it, a path step, a file, an id,
a proposal, a tab, a view or board choice, a filter chip such as "Backlog, 10 tasks", an epic checkbox) is not an app
word and was left. Every other button was read in its file and, for the Tasks page, with a probe in three states (the
page, a task drawer open, an epic drawer open).

| Button | File | Old words | New words |
| --- | --- | --- | --- |
| Ask trigger | `app/src/ask/AskButton.tsx` | Ask | Ask an agent ("Asking…" stays: a pending state) |
| Ask submit | `app/src/ask/AskBox.tsx` | Ask | Ask the agent |
| Agents button in the warning | `app/src/ask/AskBox.tsx` | Agents… | Open the agents… |
| Examples trigger | `app/src/ask/TryExamples.tsx` | Try | Try an example |
| Describe submit | `app/src/ask/DescribeBox.tsx` | Show it | Show the tasks |
| Chip Undo | `app/src/ask/AskChip.tsx` | Undo | Undo the view |
| Chip Keep | `app/src/ask/AskChip.tsx` | Keep | Keep the view |
| Epic box, in the popover | `app/src/filters/EpicBox.tsx` | Clear | Clear epics |
| Lit line | `app/src/epics/LitLine.tsx` | Clear | Clear the epic |
| Snapshot delete confirm | `app/src/tasks/ViewPicker.tsx` | Keep it | Keep the snapshot |
| Peek, back one step | `app/src/peek/Peek.tsx` | Back | Back to <id of the previous task> |
| Planning tab, off | `app/src/planning/PlanningView.tsx` | Plan… | Plan the work… |
| Task drawer Close | `drawer/DrawerView.tsx`, `drawer/GoneDrawer.tsx` | Close | Close; name Close the task drawer |
| Epic drawer Close | `drawer/EpicDrawer.tsx`, `drawer/GoneDrawer.tsx` | Close | Close; name Close the epic drawer |

Kept as they were, each already a verb and a noun, or an exception, or a one-word noun that names a choice or a folding
heading (as `ts-0308-rm` allows for tab-like names): Cancel, Close (peek and the locate window), Retry; Open the epic,
Clear the marks, Close the lens, Save snapshot…, Save as a view…, Save view, Replace <name>, Save snapshot, Clear
filters, Open folder (in `frame/BoardMenu.tsx`), Yes, delete <name>, Delete (see Decisions); the layout choices
Board and Graph, Settings, Filters; the drawer parts Unblocks, Changes, Description, Decisions.

The Delete button of a snapshot row keeps its `aria-label` "Delete the snapshot <name>", which was already a verb and a
noun and contains the visible word. Comments and names that called the drawer "the panel" now say "drawer"
(`app/src/epics/model.ts`, `app/test/epics-page.test.tsx`, `app/test/drawer.test.tsx`, `app/test/drawer-trail.test.ts`,
`app/browser/fake-epics.spec.ts`). The panel of the plan session and `AgentsPanel` keep their names. No `title` repeated
an old word. No behaviour changed: the same `onClick` handlers, `keyWords` and shortcut titles.

Tests.
- New `app/test/button-words.test.tsx` (9 tests): the ask button, the ask box, the Describe box, the three chips, the
  lit line and the snapshot row, each as a list of button names, and a check that no name is one word. Seen red (8 of 9
  failed with "Undo", "Keep", "Clear", "Ask", "Try", "Show it" received) before the source changed.
- New in `app/browser/fake-tasks.spec.ts`: "every button on the Tasks page names a verb and a noun, with a task drawer
  open and with an epic drawer open". Seen red (`["Ask","Try"]`) before the source changed.
- Updated to the new names, and seen red first (29 unit tests failed): `describe-box.test.tsx`, `ask-ui.test.tsx`,
  `ask-chip-lens.test.tsx`, `epics-page.test.tsx`, `planning-page.test.tsx`, and the specs `bridge-ask`,
  `bridge-describe`, `drive`, `look`, `fake-ask`, `fake-columns`, `fake-describe`, `fake-epics`,
  `fake-filters`, `fake-lens`, `fake-peek`, `fake-planning` and `support/real-flow.ts`.
- `app/test/drawer.test.tsx`: the "Close the task drawer" and "Close the epic drawer" names and the visible "Close",
  for the task drawer, the gone task and the gone epic. Seen red.
- `app/browser/fake-drawer.spec.ts` and `fake-epics.spec.ts`: Close by its new name, with text "Close". The peek and
  planning changes were made after a first green run, so they were checked by their own specs afterwards.

Checks, all green: cargo build, clippy `-D warnings`, fmt; `pnpm build:packs` (also with `--out`); `pnpm test` (app
2576 unit tests, 414 Playwright tests including the bridge and fake-owner specs, packs and packages); `pnpm typecheck`;
`pnpm --filter @collide/app build`; `pnpm check`. The denylist grep over every file touched found nothing. Rust did not
change, so nextest was not run.

### Decisions for the owner

- Peek "Back": the item's pick, "Back to <place>", is built with the short id of the previous task ("Back to
  ts-0002-bb"). It has no verb of its own. Recommend keeping it, since it says where
  the click goes. The other choice is "Go back", which names no place.
- "Plan the work…" is the item's pick and is built. It is off until Stage 9d.
- "Open folder" in `BoardMenu.tsx` is left: it is a verb and a noun already. The item's pick was "Open the folder"; the
  same words are in `loop/Repository.tsx`, which is `ts-0308-rm`'s, so changing one alone would split them. Recommend
  leaving both, or changing both there.
- Delete on a snapshot row: the visible word is one word, the accessible name is the full one. Recommend keeping, as
  every row needs its own name. The other choice is the visible text "Delete the snapshot" with no `aria-label`, which
  gives every row the same name.
- The textbox "Ask" in the ask box and the "Ask" heading stay: they are not buttons.
- Proposed plan text is the item's own (0.11, Interface direction). Add to it the list above of kept one-word nouns
  (Board, Graph, Settings, Filters, Unblocks, Changes, Description, Decisions), so the rule and its exceptions are in
  one place.

### Reviewer

- Two words changed to the mock's, as this item's criteria say ("the words the note gives are used where the same
  button exists"): the ask chip's Undo is "Undo the view" (the mock draws it on every chip), and the epic box's Clear
  is "Clear epics". The builder had "Undo the change" and "Clear the epics". Source, unit tests and specs follow.
- Kept: the snapshot row's visible "Delete" in the narrow view menu; its name is "Delete the snapshot <name>", so the
  rule holds for the name. "Open folder" stays here and in `ts-0308-rm`'s `loop/Repository.tsx`: it is a verb and a
  noun. "Back to <short id>" kept.
- Coordinator reran after the change (2026-12-12): `describe-box`, `ask-ui`, `button-words`, `ask-chip-lens` (89
  pass); Playwright `bridge-ask`, `bridge-describe`, `drive`, `fake-ask`, `fake-lens`, `fake-filters`, `fake-tasks`,
  `fake-peek`, `fake-planning` (81 pass, including the Peek and Plan changes the builder made after its full run).

### Not done, by design

- No change to `IMPLEMENTATION_PLAN.md`, to the mock, or to the item's frontmatter and status.
- The loop, settings, first run, defaults and `App.tsx` buttons are `ts-0308-rm`'s and were not touched.
- No unit test for the peek window: `PeekWindow` is not exported, so its Back name is asserted in
  `app/browser/fake-peek.spec.ts` only.
- The planning tab's Plan button and the drawer Close of an epic are asserted in `planning-page.test.tsx`,
  `drawer.test.tsx` and the specs, not in `button-words.test.tsx`.
