---
id: ts-0232-fj
kind: task
status: ready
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

## Tests

- Typing into a field that saves on blur, then clicking elsewhere, saves it.
- A read call that times out once answers on the second try; a click that times out is not sent again.

## Notes

- Whether macOS App Nap slows the background window is checked and written down; if it does, the drive build may
  keep the app awake instead of the retry.
