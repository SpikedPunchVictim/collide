---
id: ts-0305-xn
kind: task
status: done
title: "App: one format for dates, times and counts"
owners: []
links:
  - { type: blocked-by, to: ts-0304-xv }
---

## Goal

Note 105 (mock round 16, from round 13's note 88 list): one rule for dates, times and counts, in one shared formatter,
used at every place the app prints one. The note, in its words:

"One rule for dates. Today and Yesterday as words. Two to six days ago, the weekday ("Thursday"). Older, the day and
the short month ("1 Dec"). A year only when it is not this year ("1 Dec 2025"). Times stay on a 24-hour clock
("14:05"). One rule for counts. A count of 1,000 or more has a comma, and a count of things has its word: "1,204
tasks", "1 task", "Showing 12 of 1,204 tasks". The data keeps ISO dates; the format is made when it is drawn."

The mock's `fmtDay`, `num` and `countOf` are the reference. The mock changed: the drawer's "Set by" and "By" lines, the
date of each decision, the task count in the view row, "Showing X of Y" in the filters, the counts on column heads and
folded columns, and the Comms older-session date. The app has no Comms page yet (the Comms tab is a placeholder), so
that last one is not in this item.

Today each place formats on its own. The builder finds them all with a search; the ones known are listed below.

## Success criteria

- One module, `app/src/lib/format.ts` (name free; `app/src/lib/utils.ts` is the neighbour), with pure functions that
  take the clock as an argument, as `whenWords(ms, now)` does:
  - `dayWords(iso | ms, now)`: Today, Yesterday, the weekday for two to six days ago, "1 Dec" for older, "1 Dec 2025"
    when the year is not the clock's year. A date in the future is not in the note; the builder picks "the day and the
    short month" for it and lists the choice in the item's decisions.
  - `clockWords(ms)`: "14:05", always 24-hour, whatever the Mac's locale (do not use `toLocaleTimeString`).
  - `whenWords(ms, now)`: the day words, a space, then the time ("Yesterday 15:02", "Today 10:12", "1 Dec 14:05").
  - `countWords(n)`: the number with a comma from 1,000 (fixed `en-US` grouping, so the same text on every Mac), and
    `countOf(n, one, many?)`: "1 task", "0 tasks", "1,204 tasks".
- Day names are made from the local calendar day of the clock, as `whenWords` in `app/src/settings/agents-model.ts` does
  now (it compares local days, not 24-hour spans). A date with no time (ISO `2026-12-04`) is read as that local day.
- Every place that prints a date, a time or a count uses the module. Known places (the builder searches the app for
  more: dates, `toLocale`, `padStart`, `toISOString`, and a `${n} task${...}` or `plural` pattern):
  - `app/src/settings/agents-model.ts` (`whenWords`; used by `endpoint-model.ts` `lastCallWords` and `lastSeenWords`,
    the usage rows and the test lines) and `app/src/settings/agents-controller.ts` (`dateOf`, the ISO day it prints).
  - `app/src/ask/chip.ts` (`timeWords`, locale clock; used by `AskChip.tsx`, `field/lens.ts`, `field/snapshots.ts`).
  - `app/src/loop/words.ts` (`day`, an ISO day in `smokeWords`; `sinceWords`, a locale clock; used by `HostCard.tsx`
    and `SourceCheckCard.tsx`).
  - `app/src/drawer/model.ts` ("Set by", "By ...", the checklist's `by <who>, <date>`) and `app/src/drawer/decisions.ts`
    (the day of `human:<day>`); the date of each decision in the drawer.
  - Counts: `taskCount` in `app/src/filters/FilterBar.tsx` and "showing X of Y"; `app/src/filters/model.ts` ("Only these
    N tasks"); `app/src/ask/AskChipSlot.tsx` ("N of M tasks"); the count in `TasksPage.tsx` (the view row), the counts
    on
    column heads and folded columns, `LensBoard.tsx` ("N tasks of this group are no longer on the board"), `reportLines`
    and `plural` in `app/src/tasks/model.ts`, `SourceCheckCard.tsx`. "Showing 12 of 1,204 tasks" is the form of the
    filter bar's line.
- The data keeps its ISO dates and millisecond stamps: no value sent to the daemon or kept in a task changes; only
  what is drawn.
- Not changed: `agoWords` (the Live stamp's "just now", "5 s ago", "3 min ago") is a span, not a date; durations
  ("1.2 s"), money ("$0.04"), byte sizes and the spelled-out small numbers of the trust prompt ("two views",
  `app/src/firstrun/trust.ts`) are other things. The builder lists each as left alone.
- Text that tests and specs match on is updated with the code (for example "today 10:12" in the agents tests becomes
  "Today 10:12"; the capital letter helper `capital(whenWords(...))` is no longer needed).

## Tests

Write first, and see them fail:

- `app/test/format.test.ts` (new): Today, Yesterday, each weekday for two to six days ago, seven days ago is "1 Dec",
  a date in another year has the year, a date on the first of January of this year, a month boundary, an ISO string and
  a millisecond stamp give the same day, a leap day; `clockWords` for 00:05, 09:07 and 23:59 whatever the locale (set
  `LANG` in the test or pass the time as a number: the function has no locale); `countWords` for 0, 999, 1,000, 1,204
  and 1,000,000; `countOf` for 0, 1 and 2.
- The existing tests that match the old text move to the new, and the new text is the test:
  `app/test/agents-page.test.tsx`
  (the `Today`, `Yesterday` and date forms), `app/test/settings-model.test.ts`, `app/test/filters-model.test.ts`,
  `app/test/filters-page.test.tsx` ("Showing X of Y"), `app/test/field-model.test.ts` (`reportLines`),
  `app/test/field-snapshots.test.ts`, `app/test/drawer.test.tsx` (the "By" and "Set by" lines, a decision's date).
- `app/browser/fake-drawer.spec.ts` and `app/browser/fake-filters.spec.ts`: one assertion each on the words as drawn
  (a decision dated yesterday reads "Yesterday"; the filter line reads "Showing 1 of 12 tasks"). The fake clock
  (`app/test/support/fake-clock.ts`) gives the day.
- No scenario holds 1,000 tasks, as the note says. One unit test of `taskCount` or the view row with 1,204 tasks covers
  the comma.

## Notes

- Plan text this item changes (the coordinator writes it). In 0.11, Interface direction, add: "Dates, times and counts
  have one rule (note 105). A date is Today, Yesterday, the weekday for two to six days ago, then the day and the short
  month ("1 Dec"), with the year only when it is not this year. A time is on a 24-hour clock ("14:05"). A count of 1,000
  or more has a comma, and a count of things has its word ("1,204 tasks", "1 task"). Files and the daemon keep ISO
  dates; the format is made when it is drawn."
- Plan sections: 0.11 (Interface direction), revision 38's list (note 88). Notes: 105 (and 88). Area: `app/src/lib/`,
  and the files in the list above.
- Open choices, with the item's pick: a future date (pick: the day and the short month); whether a count word that
  is spelled out in prose below ten, as in the trust prompt, follows the rule (pick: no, the note is about counts
  drawn as numbers); the comma rule uses a fixed `en-US` grouping so that text is the same on every Mac (the note says
  "a comma").
- The mock's other uses of a time ("as of 10:12" in the list states) come from this formatter in `ts-0309-ga`.

### Built

- `app/src/lib/format.ts`: `dayWords`, `clockWords`, `whenWords`, `datesIn`, `countWords` (fixed `en-US`) and
  `countOf`. All pure; the clock is an argument. `datesIn` turns the ISO days inside free text (a flow line) into
  `dayWords`; a stamp that does not parse comes back as it was.
- Every place that drew a date, time or count now calls it: settings (agents, endpoint, status words), ask (chip, box,
  snapshot form, query rows), loop (cards, words, queue), drawer (decisions, flow, checklist, changes, epic drawer),
  filters (bar, epic box, headings), field (page, lens board, model, walk), epics, planning, frame and the reducer.
  `now` is passed in: required on the drawer input and view, optional on the ask box; `Drawer.tsx` passes `Date.now()`.
- Data stays ISO and millisecond stamps. A preposition is dropped before a date ("acknowledged it Yesterday",
  "passed 14 Nov.").
- `app/test/format.test.ts` (36 tests; 30 seen red against an old-behaviour stub). It holds the 1,204-task comma test
  and a scan that forbids `toLocale*String`, `.getHours(` and `.getMinutes(` in `src` outside `lib/format.ts`.
  Also new: the Yesterday test in `drawer-decisions.test.tsx` and the counts block in `filters-model.test.ts` (seen
  red). `test/support/today.ts` holds the pinned day. Tests that matched old text were changed, none deleted.
- `app/browser/support/day.ts` (`onDay`) pins the page clock. Browser specs: `fake-drawer` reads "Yesterday" for the
  decision of the day before and for the move; `fake-ask` and `fake-planning` read the new words; `fake-filters` reads
  "Showing N of M tasks". The drawer assertions were seen red with the day pinned wrong. `fake-agents`, `fake-diff` and
  `bridge-agents` changed from "today" and "1203" to "Today" and "1,203".

### Decisions for the owner

- A future date prints as the day and short month. Pick kept.
- Spelled-out numbers below ten in prose (trust prompt) are left as words. Pick kept.
- Fixed `en-US` grouping gives the same comma on every Mac. Pick kept.
- The brief's "Showing 1 of 12 tasks" has no browser world with 12 tasks (`field-filters` has 7, its second view 6).
  The browser assertion reads "Showing 1 of 6 tasks"; 12 is asserted in `field-epic.test.tsx`. Recommend keeping.
- Plan text, for the coordinator to put in 0.11 (Interface direction) from the sentence in Notes above.

### Reviewer

- Full gates rerun by the coordinator after the builder's last change (2026-12-09): typecheck and check green;
  vitest and the pack tests green; Playwright 408 passed, 4 skipped, 1 failed. The failure was a 90 s timeout in
  `fake-planning` ("the features are a row each..."); alone it passes in 2.8 s, and 5 repeats pass. The machine's
  load average was 34, so it is load, not this change.
- Red check: with `countWords` as `String(n)` and no Yesterday branch, `format.test.ts` fails (comma, Yesterday,
  month and leap-day spans, day-and-time); restored, 135 pass.
- `datesIn` rewrites ISO days only inside `by` stamps (wait and moved), never a task's own text.

### Not done, by design

- `agoWords`, durations, money and byte sizes keep their own words; the spelled-out numbers in `firstrun/trust.ts`.
- Messages written for the agent (`ui/validate.ts`), the ISO day sent to the daemon (`dateOf` in
  `agents-controller.ts`) and `resolved_by` stamps stay data.
- No Rust changed, so nextest was not run.
