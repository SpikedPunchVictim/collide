---
id: ts-0309-ga
kind: task
status: done
title: "App: list states, the shared part, Queue and a column"
owners: []
links:
  - { type: blocked-by, to: ts-0308-rm }
---

## Goal

Note 106 (mock round 16, from round 13's note 88 list), first half: the four list states as one shared part, and the two
lists the mock draws, the Queue and one Tasks column, plus the Tasks page's own read. The rest of the lists are
`ts-0310-dt`.

The note, in its words: "Every list has four states and they never merge. Loading: grey bars shaped like rows, with
hidden text "Loading the queue"; drawn only if the read takes longer than about a second, so a quick read does not
flash. Empty: one bold line saying what is missing, and a small line saying when it fills. Error: a red line with
Collide's own words and the reason, and a Retry button; rows already read stay, marked as of the last read. Denied: a
neutral info line that names who must act (trust the pack, sign in) with the one button that does it; it is not red,
since nothing broke. Drawn for the Queue and for one Tasks column. The rule holds for the Tracks, the drawer's lists,
the Settings lists and every other list; the app item gives each its own words."

The mock's scenarios are `s-states-queue` and `s-states-column`; its `listStateHtml`, `QUEUE_WORDS` and `COLUMN_WORDS`
hold the words. Today each list of the app has its own plain line: "Reading the board…" and "The board could not be
read: <reason>" (`app/src/tasks/TasksPage.tsx`, which also replaces the whole board while it shows the error), "Nothing
here" (a Tasks column), "Loading…" (`app/src/loop/LoopPage.tsx`), "Nothing is waiting on you." (`loop/Queue.tsx`), and
no denied line anywhere. The Queue tab of the frame is a placeholder (`LaterPage`) until Stage 9a; the list that is
drawn today is the `Queue` component ("Needs you") on the Loop page.

## Success criteria

- A shared part, `ListState` (file `app/src/components/list-state.tsx`; name free), with four kinds and the mock's
  shapes:
  - Loading: three grey bars shaped like rows (widths 82, 64 and 72 percent in the mock), `role="status"`,
    `aria-busy="true"`, hidden text "Loading <the list's name>" (for the Queue: "Loading the queue"). It is drawn
    only once the read has taken "about a second" (a constant, with a comment that says it is the note's). A quick read
    draws nothing, so nothing flashes. A hook, `useAfterDelay(active)` or the same in another shape, takes the clock as
    an argument so a test needs no real time (`app/test/support/fake-clock.ts`; `Clock` in `app/src/tasks/live.ts`).
  - Empty: one bold line (what is missing) and a small line (when it fills).
  - Error: a red line (`Callout tone="error"`, `role="alert"`) with "<the list> could not be read." in bold, the
    reason after it, and a "Retry" button. Rows already read stay, drawn under the error and marked "as of <time>"
    (`ts-0305-xn`'s `clockWords`). Retry reads the list again.
  - Denied: a neutral info callout (not red; `app/src/components/callout.tsx` has the tones), a bold title that names
    who
    must act, one line of why, and the one button that does it ("Review and trust…" for a pack that is not trusted; for
    a sign-in the button that opens the sign-in; both from the mock). Not an alert: `role="note"`.
  - The four never merge: a list is in exactly one of them, and the part's props make two at once impossible to write
    (a union type).
- The Queue (`Queue` in `app/src/loop/Queue.tsx` and `LoopPage.tsx`) uses it, with the mock's words: empty "Nothing
  waits
  on you." and the small line "A question, a host or a source check shows here when a run or a source needs you."; error
  "The Queue could not be read." with the reason ("The daemon did not answer. Nothing was changed, and the last cards
  stay
  below, marked as of <time>."); denied title "This board's packs are not trusted yet", why "A pack runs code on this
  Mac,
  so Collide asks nothing of it until you trust it.", button "Review and trust…". The words "Loading…", "Lost contact
  with
  Collide" and "Nothing is waiting on you." of today are replaced or kept as the builder finds they fit (a lost
  connection is the error state with the rows kept).
- A Tasks column (`OpenColumn` in `app/src/tasks/TasksPage.tsx`) uses it: empty "Nothing here." with "A task shows here
  when it is ready to start." (the mock's line is for Ready; the builder writes the line for each category from the
  column's meaning: `CATEGORIES` in `app/src/tasks/model.ts` has the words, and a column of epic, label or source,
  `ts-0303-hd`, gets "A task shows here when it is in this <epic, label or source>"); error "<Source name> did not
  answer. Its tasks stay as of the last read." with Retry; denied "<Source name> is not trusted", "Its tasks are not
  read
  until you trust it.", "Review and trust…". The column head shows the count as "…" while loading and "–" for error and
  denied, as the mock does, and the sub line "loading", "nothing in it", "could not be read", "not trusted".
- The Tasks page's own read (`TasksPage` before `Board`): loading is the `ListState` loading (with the delay), and a
  read that fails after the board was read keeps the board and shows the error line over it, marked as of the last
  read (today `field.problem` replaces the whole board). The first read that fails has no rows, so it shows the error
  alone with Retry. `useTasks` (`app/src/tasks/useTasks.ts`) keeps the last data when a later read fails; the builder
  checks that it does not drop it.
- What counts as denied. The builder reads what the daemon and `useTasks` say today: the board's trust review (the
  `useTrust` and `trust.ts` files in `app/src/firstrun/`) for the Queue and the Tasks page banner; `stale_sources` of
  the list
  result (`StaleSource`: its `source`, `cause` and `quiet`) for a source that cannot be read, with `cause` of auth being
  the sign-in case (`githubSignedOutQuietly` in `app/src/tasks/model.ts`). Where the app has no signal that tells "not
  trusted" from "failed" for one source, that column cannot be drawn denied honestly: the builder builds and tests the
  state in the shared part and the model, wires the cases the data supports, and writes the missing signal in its
  Built section as a gap (not a guess).
- Every button of the part follows `ts-0307-pf`'s rule (Retry is exempt; "Review and trust…" is the mock's).
- No page shows two states at once, and a state that has its own words does not show a second line of the same news.

## Tests

Write first, and see them fail:

- `app/test/list-state.test.tsx` (new): each kind draws its parts (bars and hidden text; bold and small line; red alert,
  reason, Retry; neutral note, title, why, button); loading draws nothing before the delay and the bars after it, with
  a fake clock; a read that ends before the delay never draws the bars; Retry calls its handler once; the denied state
  has no `role="alert"`; the error keeps the rows it was given and marks them "as of 10:12".
- `app/test/loop-view.test.tsx` and `app/test/queue-kind-words.test.ts`: the Queue draws each of the four with the
  mock's words; a lost connection keeps the cards and says it.
- `app/test/field-page.test.tsx`: a column draws empty, error and denied; the count and the sub line follow; a failed
  second read keeps the board; a failed first read shows the error with Retry.
- `app/browser/fake-tasks.spec.ts` and `app/browser/loop.spec.ts` (fake owner): a world whose read is slow, whose read
  fails, whose source is not trusted (add worlds in `app/test/support/worlds.ts` or `field-world.ts`). Retry reads again
  and the rows return. One screenshot each for `s-states-queue` and `s-states-column`, compared by eye to the mock (the
  builder says which it did).
- `app/test/button-words.test.tsx` (from `ts-0307-pf`) covers the part's buttons.

## Notes

- Plan text this item changes (the coordinator writes it). In 0.11, Interface direction, add: "Every list has four
  states, and they never merge (note 106). Loading is grey bars shaped like rows, drawn only if the read takes longer
  than about a second. Empty is one bold line saying what is missing and a small line saying when it fills. Error is a
  red line with Collide's own words and the reason, and Retry; rows already read stay, marked as of the last read.
  Denied
  is a neutral info line that names who must act, with the one button that does it; it is not red, since nothing broke."
- Plan sections: 0.11 (Interface direction), 0.9 (trust, for the denied state), Stage 9a (the Queue; see the decision).
  Notes: 106. Area: `app/src/components/`, `app/src/loop/`, `app/src/tasks/`.
- Open choices, with the item's pick:
  - The delay is "about a second". Pick: one constant, 1000 ms, in one place.
  - The Queue tab is a placeholder; the list the app draws is the Loop page's. Pick: build the states on that list now
    and carry the Queue tab's page to Stage 9a (add a sentence to Stage 9a: "The Queue draws the four list states and a
    title band, as built for the Loop page's list").
  - Denied for a source with no signal in the data (see the criterion): pick a gap, not a guess.

### Built

- `app/src/components/list-state.tsx`: `ListState`, a union of the four kinds (two at once cannot be written).
  - Loading: three bars (82, 64, 72%), `role="status"`, `aria-busy="true"`, hidden "Loading <list>". Drawn only after
    `LIST_STATE_DELAY_MS` (1000, note 106's "about a second") through `useAfterDelay(active, clock, delayMs)`, which runs
    on `startDelay(clock, ms, show)`, so a test moves `FakeClock` by hand; `delayMs={0}` draws at once.
  - Empty: bold line and small line. Error: `Callout tone="error"` `role="alert"`, the words in bold, the reason, Retry;
    rows given as children stay below, marked "As of hh:mm" (`clockWords`). Denied: `Callout tone="info"`
    `role="note"`, bold title, why, the one button.
- The Queue (`loop/Queue.tsx`, `LoopPage.tsx`): `queueListState` picks error (a failed reload, or a lost connection with
  `QUEUE_LOST_REASON`), then loading (first reload), then denied, then read. The mock's words are `QUEUE_WORDS`.
  Retry is `Loop.refreshBoards` (added to `LoopActions`). The cards of the last reload stay under the error, as of the
  new `LoopState.readAt` (set by `synced`'s `at`). The page's own "Lost contact with Collide" line, the top alert of a
  failed load and "Loading…" are gone, so the news is said once. Denied is the board's trust review (`useTrust`): App
  passes `onTrust`, which goes back to the tabs and opens the trust window there; cards that wait still show, since
  denied is the reason a list is empty, not a cover over cards.
- A Tasks column (`field/column-state.ts`, `OpenColumn`): `columnStateOf` gives error when the column's one source (a
  source column, or any column of a one-source board) is stale and not quiet, loading while the board settles and the
  column has no card, empty with a line per category (`CATEGORY_HINT`) or per epic/label/source column, else read. The
  head shows "…"/"–" and the sub line "loading", "nothing in it", "could not be read". Retry is `field.reload`.
- The Tasks page: loading is the delayed `ListState` ("Loading the board"); a first read that fails is the error alone
  with Retry; a later failure keeps the board under the error, as of `updatedAt`. `FieldFeed` (`live.ts`) used to drop
  a later failure silently; it now publishes it with the board kept, and the next good read clears it.
- **Gap (denied for one source).** `StaleSource.cause` has no "not trusted" word and the app has no button that opens a
  source's sign-in, so no Tasks column is drawn denied. The state is built and tested in the shared part, and its
  column words (`COLUMN_WORDS.denied*`) wait for the signal.
- Tests: `list-state.test.tsx` (each kind, the delay on a fake clock, a read that ends before the delay, Retry once,
  denied not an alert, rows as of 10:12), `column-state.test.ts`, `loop-view.test.tsx` (the Queue's four states and
  words, lost connection keeps the cards, Retry), `field-page.test.tsx` (first and later failures, delayed loading, a
  stale column, a quiet one), `field-live.test.ts` (later failure published with the board kept),
  `button-words.test.tsx`. Browser specs that looked for "Nothing is waiting on you." now look for the mock's words.
- Browser run (2026-12-21; `fake-columns`, `fake-tasks-live`, `fake-tasks`, `fake-first-run`, `fake-status-check`,
  `loop`): 52 passed, 12 failed, none from this item. Eleven wait for "Open the Loop page" on the Queue tab, which
  `ts-0319-wy` replaced with `QueuePage` (the button is now only on `LaterPage`/`TracksPreview`, which App no longer
  shows), and one finds the drawer's one-word "Launch…" button (`ts-0319-wy`) in `fake-tasks`'s button-words check. So
  the three edited specs could not reach their Loop-page line; they need the Stage 9a way to the Loop page first.

### Remaining

- A failing read of the board and of the Queue: `app/browser/fake-list-states.spec.ts` (2026-12-23).
- The browser worlds for a slow read and an untrusted source, and the screenshots of `s-states-queue`
  and `s-states-column` compared by eye to the mock, were not made in this pass.
- Plan text (coordinator): the 0.11 sentence and the Stage 9a sentence in the Notes above.
