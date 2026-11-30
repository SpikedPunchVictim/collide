---
id: ts-0232-fj
kind: task
status: done
title: "Drive: fields that save on blur, and the first call after idle"
owners: []
links:
  - { type: blocked-by, to: ts-0231-gg }
---

## Goal

Two faults of the dev drive (`ts-0225-sz`) that `ts-0228-dw` met. A field that saves on blur, such as an agent
entry's Model, is not saved by a drive edit: the drive moves focus with `focus()`, and a window in the background
fires no blur. And the first call after an idle spell timed out ("did not answer drive.snapshot within 10000 ms");
the next one answered.

## Success criteria

- When the drive moves focus to a node (`app/src/dev/drive/dom.ts`), the element that had it gets `blur` and
  `focusout`, as in a focused window, so a field that commits on blur commits when the drive moves on.
- A call that only reads (snapshot, console, screenshot, wait_for) and times out is sent once more; click, type,
  key, menu, reload and quit are never sent twice.
- A clicked example in the Describe box (`DescribeBox`, `app/src/ask/DescribeBox.tsx`) puts its words in the input,
  then describes once, as the Ask box's examples do since `ts-0231-gg` (`askExample` in `AskBox`).

## Tests

- Typing into a field that saves on blur, then clicking elsewhere, saves it.
- A read call that times out once answers on the second try; a click that times out is not sent again.
- In a fake-owner spec, text typed in the Describe box, then a clicked example: the input shows the example's words
  while it runs, and one describe call went out.

## Notes

- The Describe criterion is folded in from `ts-0231-gg`'s review: its builder found the same stale-text defect
  in `DescribeBox` and left it, as that item named only the Ask box. It is small, so it rides here, not in an item
  of its own.
- Whether macOS App Nap slows the background window is checked and written down; if it does, the drive build may
  keep the app awake instead of the retry.

### Built

- Blur. `app/src/dev/drive/dom.ts`: `moveFocus(node)` replaces the three `node.focus(...)` calls (`click`,
  `setValue`, `key`). It watches the old element for a `blur` while it calls `focus()`. If the browser fired none and
  focus did move, it sends `blur`, then `focusout` (which bubbles), on the old element, with `relatedTarget` set to the
  new one. A window with focus fires its own, so nothing is sent twice. Body and the document element are not blurred.
- Retry. `app/src-tauri/src/drive.rs`: `Drive::page` sends `snapshot`, `console` and `wait_for` once more when the
  first try ends in `PageError::Timeout` (the helper `reads`). `click`, `type`, `key` go through the same path and are
  sent once. `menu`, `reload` and `quit` are window calls and are untouched. `Drive::screenshot` takes the image once
  more when the window failed to give one.
- Describe. `app/src/ask/DescribeBox.tsx`: `describeExample` sets the input to the example, then describes.
- Tests, `app/browser/fake-describe.spec.ts`: "an example puts its words in the input, and the input shows them while
  the ask runs" (red at runtime against the old box: the input held "words typed before").
- Tests, `app/browser/drive.spec.ts` (over the real daemon; the page driver is in the bridge page): "a field that saves
  on blur is saved when the drive moves on, in a window that is in the background" (red at runtime: the Model never
  reached the user file). Chrome under test always has focus, so the test ends every browser-made `blur` and `focusout`
  at the window, as a background window never makes them. "a field loses focus once when the drive moves on, in a
  window that has focus" guards against a double send (it passes before and after).
- Tests, `app/src-tauri/tests/drive.rs`: "a_read_that_times_out_is_sent_once_more_and_answers_on_the_second_try" and
  "a_read_that_times_out_twice_is_a_page_timeout_after_two_sends_and_no_more" (both red at runtime: one send, then a
  timeout), "a_screenshot_that_fails_is_taken_once_more" (red at runtime: one try). Guards that pass before and after:
  "a_call_that_acts_and_times_out_is_never_sent_again" (click, type, key), "a_read_the_page_fails_is_not_sent_again".
  "a_page_that_stays_silent_is_a_page_timeout_error" now uses `click`, since a silent `snapshot` is sent twice.

### Decisions for the owner

- The retry is in the shell (`Drive::page`), not in `scripts/drive-lib.ts`. The shell knows a timeout from a failure,
  keeps the one id counter, and a Rust test can play a lost call with a short wait. Alternative: retry in the client on
  `PAGE_TIMEOUT`; it is the same wait, but a test needs a Node server and the retry is outside the channel. Recommend
  the shell.
- The retry waits the full `PAGE_WAIT` again. A `wait_for` that times out waits its own `timeout_ms` twice. Alternative:
  a shorter second wait. Recommend keeping it: the first call is the slow one, so the second answers fast.
- A `console` call that timed out may have drained errors in the page; its late reply is dropped, so those errors are
  lost. The retry gets only what came after. Alternative: none cheap. Recommend living with it.
- Screenshot is retried on any window failure, as the failure is a string and cannot be told from a timeout. A real
  WebKit timeout (20 s) then costs 40 s. Alternative: no screenshot retry. Recommend keeping it: the call is a read.
- Blur is detected by watching for the browser's own `blur`, not by `document.hasFocus()`. Alternative: send when
  `hasFocus()` is false. Recommend watching: it needs no guess about the window's state.

### Not done, by design

- Whether macOS App Nap slows the background window is not checked: this build cannot launch the app. The check is the
  coordinator's, with `pnpm look`. If App Nap is the cause, keeping the app awake could replace the retry.
- `focus` and `focusin` are not sent to the new element of a background window; the item asks for the old element's
  `blur` and `focusout` only. A field that acts on focus would need it.
- A click on an element that cannot take focus does not blur the field that had it, as `node.focus()` does nothing
  there. The drive's clicks all call `focus()`, so only a click on a plain element is affected.
