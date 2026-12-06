---
id: ts-0268-wz
kind: task
status: ready
title: "The restyle's system: palette B, contrast, fonts and sizes"
owners: []
links: []
---

## Goal

The app takes the colour system, type and sizes of mock round 13 (`docs/mockups/board.html`, notes 78 to 82; the owner
chose palette B, Graphite and iris, and approved the rest as drawn, 2026-12-04; plan revision 38). The look comes from
the mock, not from this item (Stage 6a). The mock's colours are Collide's own: nothing here names or copies the UI guide
whose rules the round follows.

## Success criteria

- **One scheme block** (note 80). Every colour hex the app's own CSS writes is in one place, `app/src/index.css`'s
  light and dark scheme blocks; components name a role. Palette B's values are the mock's base scheme block with its
  `data-scheme="b"` blocks over it, in each mode. Palette A is not ported. The mock-only colour (`--cold`, for design
  notes) is not ported.
- **Roles.** The shadcn names the app has keep their names (card, background, foreground, primary, border, input,
  ring, and the rest it uses). New roles as the mock names them: band, chrome, info, success, warning, error,
  text-disabled, on-fill, and the derived ones of the mock's roles block (`--primary-soft`, `--primary-soft-hover`,
  `--input` as a mix, `--chrome`, `--focus-glow`, the state tones). Tailwind can use each role as a colour utility.
  Existing uses of literal colours or of Tailwind's palette colours (`bg-orange-100`, `text-red-600` and the like) in
  `app/src` move to roles.
- **Contrast, as a unit test** (note 79). The mock's 38 pairs (`contrastRows` in the mock) are checked for palette B in
  light and in dark: text at 4.5:1, a field border and disabled text at 3:1. The test reads the app's own CSS,
  resolving `var()` and `color-mix(in srgb, …)`, so it checks what ships. The pair list is fixed in the test, and a
  pair whose role is missing from the CSS fails, so a failing pair cannot be deleted to pass.
- **Type** (note 81). Source Sans 3 for the interface at 14 px, Space Grotesk for headings, JetBrains Mono for ids,
  code and output, with ligatures off (`->` and `>=` read as typed) and tabular figures. The three are bundled from
  the owner-approved packages `@fontsource-variable/source-sans-3`, `@fontsource-variable/space-grotesk` and
  `@fontsource-variable/jetbrains-mono` (exact versions pinned, as `app/package.json` pins), so the webview's CSP
  keeps `font-src 'self'`. No font loads from the network.
- **Sizes** (note 82). Font sizes come from one scale, 11, 12, 13, 14, 16 and 20 px, with no other size written.
  Controls are 32 px high; small and icon buttons 28. Buttons, fields and chips have 6 px corners (chips are no longer
  pills); cards 8.
- Both themes still follow the app's own switch (`.dark`), and every screen the browser specs open still renders.

## Tests

Write these first:

- unit (`app/test`): the contrast test above, red first by checking it fails on a pair below its minimum and on a pair
  whose role is missing;
- unit: no hex colour, `rgb()` or Tailwind palette colour utility in `app/src` outside the scheme blocks (a scan, with
  any exception listed in the test with its reason);
- unit: no font size outside the scale in `app/src` (a scan of `text-[…px]` and `font-size` values);
- browser (an existing fake-owner spec, or a new one): the board renders with Source Sans 3 as the body's first font
  and loaded (`document.fonts.check`), and `--primary` is palette B's value in light and in dark.

## Notes

- Mock: the `<style>` blocks at the top of `docs/mockups/board.html` (scheme blocks, roles, the non-colour block),
  `contrastRows` and `contrastRatio`, and notes 78 to 82 in `NOTES`. `pnpm look` shows the running app for a side by
  side check with the mock.
- `app/src/index.css` (Tailwind 4 `@theme inline`, `:root` and `.dark` blocks), `app/src/components/ui/` (shadcn),
  `app/src-tauri/tauri.conf.json` (CSP).
- New dependencies: the three font packages only (owner, 2026-12-04). The fonts are under the SIL Open Font License.
- Shadows, the state colour map, Queue items, hub chips, callouts, the top bar, focus and motion are `ts-0269-ak`'s.
