---
id: ts-0559-oc
kind: task
status: done
title: "What needs you sits on ocean blue"
owners: []
links:
  - { type: blocked-by, to: ts-0557-pn }
---

## Goal

A box that waits for the user is ocean blue (owner, 2026-12-23). It was the waiting orange mixed into the card, which
turns olive in dark mode. The mock has it, in both modes.

## Success Criteria

- `index.css` has one `--ocean` for each mode (light `#006a94`, dark `#1690c4`), and `--ask-tint` and `--ask-edge` made
  from it. They replace `--warning-tint` and `--warning-edge`. No fill mixes the waiting orange into a card.
- The dot, label and count that say something waits stay orange. The sentence in the box is in the text colour.
- "Look here first" on a review is such a box, and the Review column has a light ocean wash.
- The Overview's title strip has the page's own background.

## Tests

- `test/contrast.test.ts` measures text, secondary text and the waiting label on `--ask-tint`, and secondary text on
  the Review column, in both modes.
- `fake-theme.spec.ts`: a waiting box is drawn in the role's colour in light and dark.

### Built (2026-12-24)

- As designed, for each box that waits for the user, for a Queue card that asks for an answer, and for the Review column.
- Not built: "Look here first". The app has no such list, since nothing supplies it. It is `ts-0561-lk`.
