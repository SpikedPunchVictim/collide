---
id: ts-0269-ak
kind: task
status: done
title: "The restyle's parts: state colours, shadows, callouts and focus"
owners: []
links:
  - { type: blocked-by, to: ts-0268-wz }
---

## Goal

The app takes the parts of mock round 13 that use the colour system `ts-0268-wz` builds: shadows, the state colour map,
Queue items, hub chips, callouts, the top bar, focus and motion (`docs/mockups/board.html`, notes 83 to 87; owner
approved as drawn, 2026-12-04; plan revision 38).

## Success criteria

- **Shadows only on what floats** (note 83). Popovers, menus, dialogs and a card under the pointer have a shadow; a
  card at rest has a border only.
- **State colours from one map** (note 84). Running is info, waiting on you is warning, red is for faults only, blocked
  is neutral, done is success. The board's categories follow it: Ready is neutral (a queued item is normal), Active and
  Review carry the colour. Every state is still written in words beside its colour (0.11).
- **Queue items are plain cards** (note 85). No item is tinted; the "Wants to reach a host" chip carries the warning
  colour.
- **Hub chips are grey** (note 86). "Unblocks N" is a fact, not a state.
- **Callouts, the top bar, focus and motion** (note 87). A callout has a border and a pale fill in its tone, and its
  text stays the body colour. The top bar takes 6% of the primary (12% in dark). Buttons show a 2 px focus ring,
  fields a 3 px glow. Hover and focus change in 150 ms; `prefers-reduced-motion` turns transitions and animations off.
- No new colour hex: every colour is a role from `ts-0268-wz`'s scheme blocks, and its scans and contrast test stay
  green.

## Tests

Write these first:

- unit: the category-to-tone map (Ready neutral; Active and Review coloured; each state's word present);
- unit (the views that render them): a Queue item has no tint class and the host chip has the warning tone; a hub
  chip has the neutral tone; a callout of each tone keeps the body text colour;
- browser: a card at rest has no shadow and one under the pointer has; a focused button shows its ring; with reduced
  motion emulated, a card's transition duration is near zero.

## Notes

- Mock: notes 83 to 87 in `NOTES`; the rules for `.card`, `.chip`, `.callout`, `.topbar` and `:focus-visible`, and
  the state and category tokens, in `docs/mockups/board.html`.
- Not in this item (note 88): the writing rules, a new name for "the run's panel", date and count formats, list states
  and title bands. They wait for a later mock round.

### Built

No Rust changed, so no `pnpm gen` and no host test. Everything is in the app.

- `app/src/index.css`. Shadows are colours: `--shadow-float` and `--shadow-dialog` (with `rgb()` values, dark ones
  stronger) and `--shadow-ink` are in the scheme blocks, `:root` and `.dark`. The derived `--shadow-card` (two
  `color-mix` layers of the ink) and `--shadow-lg` (the float) sit beside the roles, with no colour value. The theme
  clears Tailwind's own shadows and names three: `shadow-hover`, `shadow-pop`, `shadow-modal`. New derived roles for
  callouts: `--info-tint`, `--info-edge` and the same for warning and error (`--tint-mix` of the tone over the card, and
  55% of it for the edge), each a colour utility (`bg-warning-tint`, `border-warning-edge`). The category map is the
  mock's: `--c-ready` is `--muted-foreground` and `--c-dropped` is `--text-disabled` (the others were already as the
  mock has them). Reduced motion is one rule for the page: `transition-duration` and `animation-iteration-count` on
  every element, and `animation-duration` on every element but `.field-flash` and `.try-pop`, so those two keep their
  own reduced keyframes as before (a card that changed still lights, a popover still fades in).
- Shadows only on what floats. A card at rest has a border only: `shadow-sm` is gone from `CardButton`, the graph node
  in `Layouts`, `EpicStrip`'s card, both drawers, and the shadcn `Card` (a border in place of `shadow-xs` and a ring);
  `shadow-xs` is gone from fields, selects and the outline button. The new `LIFT` in `lib/utils.ts` (200 ms
  border and shadow, `hover:shadow-hover`) is on the Field card, the graph node and the epic card. `popover.tsx` and
  `Peek` use `shadow-pop`; the three dialogs (`DiffWindow`, `ExternalLinks`, `LocateWindow`) use `shadow-modal`; a
  drawer under 900 px uses `shadow-pop`.
- State colours. `field/colours.ts` has `Tone`, `CATEGORY_TONE` (backlog and ready neutral, active info, review warning,
  done success, dropped disabled) and `chipTone` (a status takes its category's, a difference is warning, a collision
  is error, waits and unblocks are neutral). `CardButton`'s chips carry `data-tone` and are written in words beside it.
  The classes `border-destructive/40 text-destructive` on the collision chip are now `border-error/40 text-error`.
- Hub chips. "Unblocks N" is `text-foreground font-medium` as the mock's `.chip.hub`, with no hue: it was already
  grey in the app, so this item makes it a plain fact beside the muted "Waits on N".
- Queue. No item is tinted (none was; the test now guards it). `Badge` has a `warning` variant (`warning-tint` fill,
  `warning-edge` border, warning text, weight 600), and `HostCard` shows "Wants to reach a host" as that chip in its
  title in place of plain title text.
- Callouts. New `components/callout.tsx`: `Callout tone="info" | "warning" | "error"` is a div with `rounded-lg border`,
  `border-{tone}-edge bg-{tone}-tint` and `data-tone`; it sets no text colour. It replaces the ten tinted boxes
  (`AgentCard`, `TrustWindow`, `DescribeBox`, `AskBox` x2, `AskChip`, `TracksPreview`, `FieldPage`, `Layouts`,
  `DefaultsBanner`) and the red-bordered ones (`Queue` ref findings and the discard confirmation, `HostCard`'s refusal,
  `LoopPage`'s problem and refusal, `AgentCard`'s acknowledge). Those red ones had red text; the text is now the body
  colour (note 87). `Share.tsx`'s plain grey banner is an info callout, as the mock's `.banner`.
- Top bar. `Frame`'s header is `bg-chrome` (it was `bg-card`): 6% of the primary over the page in light, 12% in dark;
  the roles were already in from `ts-0268-wz`.
- Focus and motion. `button.tsx` and `badge.tsx` and `tabs.tsx` show `focus-visible:outline-2 outline-offset-2
  outline-ring` (no `outline-none`, no 3 px ring). `input.tsx`, `textarea.tsx` and `native-select.tsx` show
  `focus-visible:border-primary` and `ring-3 ring-focus-glow`. Hover and focus on these change over `--dur-fast`
  (150 ms) with named properties, in place of `transition-all`.
- Text size, moved to `text-base` (the mock's 14 px body): `HostCard`'s card content, and in `Queue.tsx` the "Also
  waiting" rows and the three card contents (review, permission, the fallback). Secondary text stays `text-sm`.
- Tests. New `test/restyle-parts.test.tsx` (34), `browser/fake-parts.spec.ts` (4); `test/style-scan.test.ts` +2;
  `test/support/scheme.ts` takes the callout fill from the `--{tone}-tint` role (so the contrast test measures what
  ships). Changed: `test/ask-ui.test.tsx` (the flag's `border-waiting` is now `data-tone="warning"` and
  `border-warning-edge`) and two regexes in `test/loop-view.test.tsx` (the refusal's `<div role="alert"` is
  `<div [^>]*role="alert"`, since `Callout` puts its own attributes first). `test/category-colours.test.tsx` has the
  mock's map (six role tests).
- Red at runtime, against stubs with the old behaviour (`Callout` with `border-warning/35 bg-warning/10`,
  `CATEGORY_TONE` with Ready primary, `chipTone` always primary, the old `CardButton` and CSS): the map tests (tone
  map, `--c-ready` and `--c-dropped`, six "writes its state in words", hub, divergence and collision), the host chip,
  the three callout class tests and three role tests, the shadow role, derived and card tests, reduced-motion rule,
  the field glow, the two shadow scans, the contrast test (no `--{tone}-tint` role), and all four browser tests (a
  card had a shadow at rest, the ring was not 2 px, the top bar was the card colour, a card had no transition). Not
  red on the old code: the queue "no item is tinted" test, since no Queue item was tinted; the test has a check that
  its pattern does catch `bg-warning/10` and a tinted role.
- Seeing it. Playwright screenshots of the fake-owner board (Field with a card hovered, a drawer, a callout on Tracks,
  the Queue with a host ask) in light and dark, beside the mock, taken with every request to a host aborted. Compared:
  card border and lift, ready chips grey, active blue, the tinted top bar, the info callout fill and edge, the warning
  chip. They match in colour, shadow, border and size. They still differ in layout the mock draws and the app does not
  yet have (a second row of top-right buttons, a Desk button, the epics strip, a ring on the selected run), and in the
  letter shapes: the mock links Google Fonts, which I could not load.
- Checks: `cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all
  --check` pass (Rust unchanged, so no nextest). `pnpm typecheck`, `pnpm --filter @collide/app build`, `pnpm build:packs
  --out <scratch>/packs` and `pnpm check` pass.
  App unit tests: 2171 pass (85 files). Full `pnpm test`: all packages pass, Playwright (bridge and fake-owner
  specs) 336 pass, 4 skipped, 0 fail. Denylist grep over every file I wrote or changed: no hit.

### Decisions for the owner

- Dialogs use `--shadow-dialog` (`shadow-modal`), popovers and menus `--shadow-float` through `--shadow-lg`. The mock
  gives its modal `--shadow-lg` and never uses `--shadow-dialog`. Recommend as built: the token exists for dialogs.
- A card lifts over 200 ms (the mock's `--dur-normal` for `.tc`), while buttons, fields and chips change in 150 ms. The
  item says 150 ms for hover and focus. Alternative: 150 ms for cards too. Recommend as the mock draws it.
- The red-bordered boxes (refusal, ref findings, discard confirmation, problem) are error callouts now, so their text
  is the body colour and not red (note 87). Alternative: keep red text in a callout. Recommend as built; the words
  ("Collide refused that.") carry the state.
- Only the host card's kind is a warning chip. The permission card ("Asks to run a command" in the mock) and other Queue
  kinds still show their kind as plain title text. Alternative: the same chip on every Queue kind. Recommend doing it in
  the item that touches the Queue list next, with the list states of note 88.
- Plain notices (`Lost contact with Collide`, `state.notice`) stay bordered boxes without a tint: the mock has no
  callout tone for "neutral". Alternative: an info callout. Recommend leaving them.
- Selected-state tints on filter chips and layout pickers (`bg-primary/10`) are untouched: they are selection, not a
  callout, and the mock's `--primary-soft` is a separate item if wanted.
- Plan text: none needed.

### Not done, by design

- The writing rules, the new name for "the run's panel", date and count formats, list states and title bands (note
  88): a later mock round.
- A theme switch (no code sets `.dark`; the specs set the class on the root): not in this item or the mock's list.
- Drawing the mock's second row of top-right buttons and the epics strip in the top bar: layout, not colour.
- Seen at review, not in notes 83 to 87: the top tabs mark the selected tab with an underline, where the mock draws a
  soft pill (`--primary-soft`, the primary text). It waits for the mock round of note 88's list.
