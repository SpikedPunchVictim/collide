---
id: ts-0233-tq
kind: task
status: done
title: "The Try examples behind a popover"
owners: []
links:
  - { type: blocked-by, to: ts-0232-fj }
---

## Goal

The owner, after `ts-0214-rz` (2026-11-29): the "Try" row under "Describe what to show" takes a lot of height, and
should sit behind a "Try" button that opens a popup of the examples, with a short animation. The Describe box
(`DescribeBox`, `app/src/ask/DescribeBox.tsx`) shows four examples as a wrapping row of buttons under its input; the
Ask box (`AskBox`, `app/src/ask/AskBox.tsx`) has the same row. Both get the button, so the two boxes match.

## Success criteria

- In both boxes the row of examples is gone. One small "Try" button sits at the end of the box's input row, after
  "Show it" or "Ask", so the row's height is saved. It shows when the row shows now (not while an ask runs, and in
  the Describe box not while its own ask is the running one).
- Pressing "Try" opens a popover (`Popover` in `app/src/components/ui/popover.tsx`) under the button, listing the
  examples one to a line. It opens with a fade and a small scale from the button, about 150 ms; with reduced motion
  it fades only. No new dependency: the keyframes go in `app/src/index.css` beside `field-flash` and its
  reduced-motion form.
- Choosing an example closes the popover and does what a clicked example does now: its words go in the input, then
  one ask (`describeExample`, `askExample`).
- Escape and a click outside close the popover with nothing asked, and focus goes back to "Try". The button says
  whether the popover is open (`aria-expanded`).
- The examples keep their words (`DESCRIBE_EXAMPLES`, the Ask box's `EXAMPLES`). One component draws the button and
  the popover for both boxes.

## Tests

- Unit (`app/test/describe-box.test.tsx`, `app/test/ask-ui.test.tsx`): the closed box shows "Try" and none of the
  examples; while an ask runs, neither "Try" nor an example shows.
- Browser, fake owner (`app/browser/fake-describe.spec.ts`, `app/browser/fake-ask.spec.ts`): press "Try", the four
  examples show; choose one, the popover closes, the input shows its words while the ask runs, and one call went out.
  Press "Try", then Escape: the popover closes, nothing was asked, and "Try" has focus.
- Browser, reduced motion emulated: the open popover has no scale animation.

## Notes

- Mock note 47 (the examples are fixed text) still holds: only where they show changes. The mock
  (`docs/mockups/board.html`) keeps its row; the app now differs from it here, by the owner's ask.
- Specs and drive steps that click an example directly now press "Try" first; the builder updates them.

### Built

- `app/src/ask/TryExamples.tsx` (new): the one component for both boxes. A ghost "Try" button (`aria-expanded` from
  Radix) and a `Popover` (`aria-label="Examples to try"`, aligned to the button's end) listing the examples one to a
  line. Choosing one closes the popover, then calls `onChoose`. Escape and an outside click close it through Radix,
  which returns focus to "Try".
- `app/src/ask/DescribeBox.tsx`, `app/src/ask/AskBox.tsx`: the example row is gone; `TryExamples` is the last item of
  the input row, under the same conditions the row had (`busy || mine`, `running`). `describeExample` and `askExample`
  are unchanged and are the `onChoose`. `DESCRIBE_EXAMPLES` and `EXAMPLES` keep their words.
- `app/src/index.css`: `try-pop` keyframes (fade + scale from 0.96, 150 ms, origin at the button) beside `field-flash`,
  with the reduced-motion form that only fades. The animation is on `[data-state='open']` only, so Radix unmounts a
  closing popover at once.
- Unit: `test/describe-box.test.tsx` and `test/ask-ui.test.tsx` now expect ">Try<" and none of the example words when
  closed, and no ">Try<" while an ask runs. Red before: the closed-box tests (the examples were drawn, and the Ask box's
  "Try" label was a span).
- Browser (fake owner): `browser/fake-describe.spec.ts` and `browser/fake-ask.spec.ts` press "Try" first (4 and 5
  examples listed; choosing one closes the popover, the input shows its words, one `ask.start`); new Escape tests
  (nothing asked, "Try" focused, `aria-expanded` false), a click-outside test, and in `fake-describe.spec.ts` a fade and
  scale test and a reduced-motion test that reads the playing animation's keyframes (no `transform`). The animation is
  slowed to 5 s by a constructed style sheet for the read, as the page's CSP refuses a style tag. Red before: they did
  not compile against the old row (no "Try" button, no popover).
