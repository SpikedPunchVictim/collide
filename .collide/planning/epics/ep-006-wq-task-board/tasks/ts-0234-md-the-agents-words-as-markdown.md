---
id: ts-0234-md
kind: task
status: done
title: "The agent's words as markdown, on the chip and in the boxes"
owners: []
links:
  - { type: blocked-by, to: ts-0233-tq }
---

## Goal

The chip (`AskChip`, `app/src/ask/AskChip.tsx`) shows the agent's words as plain text, so its markdown shows raw:
`**`, backticks, and "- " list marks run together on one line. Seen in `ts-0214-rz`'s dev-app check (2026-11-29);
the owner asked for an item to show it properly. The cause is twofold: the words are a text node, and `closingWords`
(`app/src/ask/model.ts`) cleans them with `cleanText` (`app/src/ui/validate.ts`), which turns every newline into a
space, so a list or a code block cannot survive. The app already renders agent text safely: `Markdown`
(`app/src/markdown/Markdown.tsx`, `ts-0183-ee`), React elements only, no raw HTML, links behind the link window.

## Success criteria

- The closing words on the chip, and a failed ask's words in the Ask box and the Describe box, render through
  `Markdown`: paragraphs, lists, bold, italic, code spans and code blocks show as such. Raw HTML stays text, links
  ask first, and images are not loaded, as `Markdown` does everywhere.
- The words keep their newlines. Other control characters are still removed, and the cut at `MAX_WORDS` with "…"
  stays.
- The chip's one-line parts the agent writes (its title, its reason, a lens group's name and reason) show inline
  markdown only (bold, italic, code spans) and stay on their line: no paragraph, list or heading breaks the chip's
  layout. Collide's own first line and the "who and when" line stay plain text.
- The badge "The agent's words, unverified" still sits before the words, and the words stay `text-sm`, with no
  margins that make the chip taller than its text needs.
- No new dependency.

## Tests

- Unit: closing words with a list, a code span and bold render as a list, `code` and `strong`; raw `<b>` in the
  words shows as text; a newline survives the cleaning, a control character does not; words over `MAX_WORDS` end in
  "…".
- Unit: a title, a reason and a group name with `**bold**` and a code span render inline, and a `# heading` or
  "- item" in them stays one line of text.
- Browser, fake owner: a fake ask whose closing words hold a list shows a list on the chip.

## Notes

- Built after `ts-0233-tq`: both change `AskBox` and `DescribeBox`.
- One of the conditions on Stage 6b's done (the owner, 2026-11-29, in `ts-0214-rz`).

### Built

- `app/src/ui/validate.ts`: `cleanLines` beside `cleanText` (which is unchanged): line breaks stay (`\r\n` becomes
  `\n`), tabs become a space, other control characters go, and it is cut.
- `app/src/ask/model.ts`: `closingWords` cleans with `cleanLines`, so a list or a code block survives; the cut at
  `MAX_WORDS` with "…" is as before.
- `app/src/markdown/Markdown.tsx`: an `inline` prop. It draws a span, passes react-markdown's `allowedElements`
  (`strong`, `em`, `code`) with `unwrapDisallowed`, so a heading, list or paragraph in the text is only its words.
  `app/src/index.css`: `.md-inline` takes the surrounding line height and has no width of its own.
- `app/src/ask/AskChip.tsx`: the closing words are a `Markdown` block after the badge and title line; the title, the
  reason, and a lens group's name and reason are `Markdown inline`. Collide's line and the who-and-when line stay text.
  `app/src/ask/AskBox.tsx`, `app/src/ask/DescribeBox.tsx`: a failed ask's words are a `Markdown` block after the badge.
- No provider was needed: `ExternalLinks` is at the top of `App`, and the chip and both boxes sit inside `Peek` (the id
  book), as `RunCard` and `DrawerView` do. No margins were added; the `.md` rules keep the last block flush.
- A `- item` or `# heading` in an inline part shows as its words, with the mark dropped (it is unwrapped, not kept).
- Tests, red before the change: `ask-model.test.ts` (a newline survives, a control character does not; a list and a code
  block keep their lines), `ask-ui.test.tsx` (words as list, `strong` and `code` in the Ask box and on the chip; raw
  `<b>` and `<script>` as text; inline bold and code in title, reason and group; `# heading`, `- item`, `1. item` stay
  one line; the title test now expects `**x**` drawn as `strong`), `describe-box.test.tsx` (the Describe box's words),
  `browser/fake-ask.spec.ts` (a list, bold and code on the chip, with the badge present).
