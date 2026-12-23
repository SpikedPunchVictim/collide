---
id: ts-0268-wz
kind: task
status: done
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

### Built

No Rust changed, so no `pnpm gen` and no host test. Everything is in the app.

- `app/src/index.css` is rebuilt as the mock's three tiers. The scheme blocks are `:root` (light) and `.dark`:
  palette B, the mock's base block with its `data-scheme="b"` block over it, in each mode. A is not ported, nor
  `--cold`. A third rule, `:root, .dark`, holds the derived roles (no colour value in it): `--popover`, `--secondary`,
  `--muted`, `--accent`, `--primary-foreground`, `--ring`, `--primary-soft`, `--primary-soft-hover`, `--input` (a
  mix), `--chrome`, `--focus-glow`, `--code-bg`, `--code-fg` and the state tones (`--working`, `--waiting`,
  `--failed`, `--destructive`, `--done`, `--blocked`). New scheme roles: band, info, success, warning, error,
  text-disabled, on-fill, overlay, the `--term-*` set and the five mixes (`--soft-mix` and the rest). `@theme inline`
  registers each as a colour utility (`bg-band`, `text-info`, `text-text-disabled`, `bg-chrome`, `bg-overlay`, and
  the rest).
- Type: `@theme inline` gives `--font-sans` (Source Sans 3), `--font-display` (Space Grotesk, set on `h1` to `h3` in
  the base layer) and `--font-mono` (JetBrains Mono). The body is 14 px, `line-height` 1.5, `"tnum"`, no ligatures. The
  three fonts are `@import`ed from the packages' `wght.css` at the top of `index.css`, so every entry (app, bridge,
  fake-owner page) has them.
- Sizes: `--text-*: initial` and then `--text-2xs` to `--text-xl` = 11, 12, 13, 14, 16, 20 px, so `text-sm` is 13 px and
  `text-base` 14 px now. Radii: `--radius-xs/sm/md` 6 px, `--radius-lg/xl` 8 px. `--control-h` 32 px and `--icon-btn` 28
  px; the motion tokens of the mock's non-colour block (`--dur-*`, `--ease-*`) are in as tokens.
- Components: `button.tsx` (default and lg and icon 32, sm and xs 28, one radius, outline and default hover as the
  mock's `.btn`), `input.tsx`, `native-select.tsx`, `textarea.tsx` (32 px, `bg-card`, 14 px: review fix, the mock's
  fields take the body size), `tabs.tsx` (32 px), `badge.tsx` and the pills in `GeneralTab`, `PacksTab`, `SecretsTab`
  (`rounded-md`, no longer pills). Chips: the two in `FilterBar.tsx`, the lit one in `EpicStrip.tsx`, and
  `EmptyBoard.tsx`. Cards: `rounded-[10px]` is `rounded-lg` in `CardButton.tsx`, `Layouts.tsx`, `EpicStrip.tsx`;
  `rounded-[5px]` in `TracksPreview.tsx` is `rounded-md`. The three dialog backdrops (`DiffWindow`, `ExternalLinks`,
  `LocateWindow`) use `bg-overlay` in place of `bg-black/40`. `ExternalLinks.tsx` and `Layouts.tsx` had `text-[13px]`
  and `text-[13.5px]`: both are `text-sm`; `LoopPage.tsx` `text-2xl` is `text-xl`. `.md` code and links take `--code-bg`
  and `--primary`.
- Build: `assetsInlineLimit` in `vite.config.ts`, `vite.fake.config.ts` and `vite.bridge.config.ts` keeps a `.woff2` a
  file. Without it vite inlined the smallest subset as a `data:` font, which `font-src 'self'` refuses (five existing
  CSP specs went red on it: `drawer`, `fake-hostile`, `fake-epics` x2, `fake-graph`). `app/dist` now has no `data:font`
  and no CSS or JS host but the page's own (the one `https://` string is Tailwind's licence comment).
- Tests. New `app/test/support/scheme.ts` (reads `index.css` as text: top-level `:root` and `.dark` blocks, `var()`,
  `color-mix(in srgb, ...)` with premultiplied alpha and `transparent`, WCAG ratio, the 38 `PAIRS` written out in the
  file). New `app/test/contrast.test.ts` (10 tests): the list is 38 unique pairs; every pair reads in light and in dark;
  the tightest are 4.63 (info on band, light) and 4.72 (primary on a hovered selected row, dark), as in the mock;
  a pair below its minimum fails; a pair with a missing role fails and names it; taking `--text-disabled` out of the
  real CSS fails "Disabled text on card"; a mix rounds once at the end; a mix with `transparent` is "not opaque". New
  `app/test/style-scan.test.ts` (9 tests): no hex, no `rgb()`-like function and no palette colour or black or white
  utility in `app/src` outside the scheme blocks; `text-[Npx]` only on the scale, no other unit; every `text-*` name is
  one of the six; the theme defines exactly the six and clears the rest; every `font-size:` in CSS is `var(--text-*)`,
  an `em` (code follows its text, as the mock does) or `inherit`; no off-scale `fontSize:`. No exception was needed.
  Changed: `app/test/category-colours.test.tsx`, "the state colour %s has a token for both themes" is now "is a role of
  the scheme" (the tone is written once, as a `var()` of a scheme role, since the roles block is shared by both
  themes). New browser spec `app/browser/fake-theme.spec.ts` (4 tests): `--primary` and `--background` in light and dark
  (`.dark` on the root); the body and a derived mix follow the switch; the body's first font is "Source Sans 3
  Variable" at 14 px with ligatures off, all three faces load (`document.fonts.load` and `check`), no request leaves
  127.0.0.1, no `@font-face` is a `data:` URL; a small button 28 px, a card 8 px, a chip 6 px (and a field 32 px if
  the page has one).
- Red at runtime: `contrast.test.ts` against the old `index.css` failed 4 (every pair and both tight pairs, "role is not
  set"). `style-scan.test.ts` failed 4 on the old code: `bg-black/40` x3, `text-[13.5px]`, `text-2xl` and no theme
  scale. With `measure` stubbed to never report a problem, 4 tests of "the check itself" failed (below minimum, role
  missing, taking a role out of the real CSS, transparent). `fake-theme.spec.ts` against the old `index.css` failed all
  4 (`--primary` was `oklch(20.5% 0 0)`, the body was `ui-sans-serif`, a small button 22 px).
- Seeing it (Chrome, 1500 px, my own scratch folder): the Tasks page with a drawer open, and the Queue page, in light
  and dark, beside the mock with all non-file requests aborted. Colours, corners, the 32 and 28 px controls and the
  sizes agree. Still different, by design, and for the items named under "Not done": the top bar is plain (no 6% tint,
  `ts-0269-ak`); the selected tab is an underline, not a soft pill; cards and the Filters panel have the old borders,
  not the mock's band and card shadow on hover; Ready and Dropped keep the old category map; the mock's Queue items,
  hub chips and callouts are not drawn. The mock's own text is in a fallback face here (it links Google Fonts, which I
  could not load), so its letter shapes differ from the app's, which are the bundled ones.
- Checks: `cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all
  --check` pass (Rust unchanged, so no nextest). `pnpm typecheck`, `pnpm --filter @collide/app build`, `pnpm
  build:packs --out <scratch>/packs` and `pnpm check` pass. App unit tests: 2129 pass (84 files). Playwright (bridge and
  fake-owner specs): 332 pass, 4 skipped, 0 fail, after the `assetsInlineLimit` fix. Denylist grep over every file I
  wrote or changed: no hit.

### Decisions for the owner

- The Tailwind size names now mean the mock's scale: `text-sm` is 13 px (was 14), `text-base` 14 px (was 16),
  `text-lg` 16 px (was 18). About 100 uses of `text-sm` become 13 px, so some body text is 13 and not the mock's 14.
  Alternative: move prose to `text-base` one screen at a time. Recommend leaving it, and fixing a screen when a look
  at it shows it too small; `ts-0269-ak` touches most of them anyway.
- All subsets of the three fonts are bundled (the packages' `wght.css`: Latin, Latin extended, Cyrillic, Greek,
  Vietnamese). About 300 KB of `.woff2` in `dist`; the webview fetches only the subset a page's text needs. The
  packages have no per-subset CSS, so a Latin-only build would need our own `@font-face` rules. Alternative: Latin
  and Latin extended only (about 200 KB). Recommend keeping all: it cannot drop a user's non-Latin task title into a
  fallback face.
- I kept `--c-ready: var(--primary)` and `--c-dropped: var(--muted-foreground)` (the old category map) and the old
  uses of the tones. The mock's map (Ready grey, Dropped `text-disabled`) is the state colour map, which the item
  leaves to `ts-0269-ak`. With palette B, Ready is now indigo.
- Ported as tokens with no use yet: the `--term-*` colours, `--code-fg`, `--failed`, and the motion tokens. They are in
  the mock's scheme and roles blocks, and `ts-0269-ak` (motion) and the run output need them. Alternative: add each when
  first used. Recommend leaving them.
- Derived roles are on `:root, .dark`, not `:root` alone, so a `.dark` on any element (a nested preview) derives them
  from its own values. The contrast reader treats a selector list as the sum of its selectors.
- `--input` is a mix (the mock's field border). `bg-input/30` in the shadcn fields is gone: fields are `bg-card`, as
  the mock draws them. Alternative: keep the shadcn dark fill. Recommend as built.
- Plan text: none needed. Suggested line for Stage 6a's Verification: "A `data:` font is refused by `font-src 'self'`:
  the builds keep every font a file (`assetsInlineLimit`)."

### Not done, by design

- Shadows, the state colour map, Queue items, hub chips, callouts, the top bar, focus rings and the use of
  motion: `ts-0269-ak`.
- The app has no theme switch yet (no code sets `.dark`); the specs set the class on the root. A switch is not in this
  item or in the mock's list of items.
- `--shadow*` and `--row-h` and `--band-h` of the mock are not ported (shadows are `ts-0269-ak`'s; the other two have
  no user yet).
