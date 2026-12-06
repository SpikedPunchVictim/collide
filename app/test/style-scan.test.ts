// One place for colour and one scale for type (ts-0268-wz, notes 80 and 82 of the board mock). A scan of `src/`: no
// colour value outside the scheme blocks of `index.css`, no Tailwind palette colour, and no font size off the scale.
// A component names a role (`bg-card`, `text-info`); a size is one of `text-2xs` to `text-xl`.
import { readFileSync, readdirSync } from 'node:fs'
import { join, relative } from 'node:path'
import { describe, expect, test } from 'vitest'
import { INDEX_CSS, withoutSchemeBlocks } from './support/scheme.ts'

const SRC = join(import.meta.dirname, '..', 'src')

function sources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) return sources(path)
    return /\.(tsx?|css)$/.test(entry.name) ? [path] : []
  })
}

/** What a file says, with the scheme blocks of `index.css` taken out: that is the one place a colour is written. */
function text(path: string): string {
  const raw = readFileSync(path, 'utf8')
  return path === INDEX_CSS ? withoutSchemeBlocks(raw) : raw
}

/** The places in `files` where `pattern` matches: `file: match`. A match that `allowed` lists is left out. */
function hits(pattern: RegExp, allowed: readonly string[] = []): string[] {
  return sources(SRC).flatMap((path) =>
    [...text(path).matchAll(pattern)]
      .map((m) => `${relative(SRC, path)}: ${m[0]}`)
      .filter((hit) => !allowed.some((ok) => hit.endsWith(ok))),
  )
}

const PALETTE = 'slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo'
  + '|violet|purple|fuchsia|pink|rose|black|white'
const UTILITY = 'bg|text|border|ring|outline|fill|stroke|from|to|via|divide|decoration|accent|caret|shadow|placeholder'

describe('colour is written in one place', () => {
  // No exception is needed today. An exception goes here as `file: match`, with its reason.
  const EXCEPTIONS: readonly string[] = []

  test('no hex colour outside the scheme blocks', () => {
    expect(hits(/#[0-9a-fA-F]{3,8}\b/g, EXCEPTIONS)).toEqual([])
  })

  test('no rgb(), hsl(), oklch() or oklab() colour outside the scheme blocks', () => {
    expect(hits(/\b(?:rgba?|hsla?|oklch|oklab|lab|lch|hwb)\(/g, EXCEPTIONS)).toEqual([])
  })

  test("no Tailwind palette colour, nor black or white: a role is named instead (the backdrop is `bg-overlay`)", () => {
    const palette = new RegExp(`(?<![\\w-])(?:[a-z-]+:)*(?:${UTILITY})-(?:${PALETTE})(?:-\\d{2,3})?(?![\\w-])`, 'g')
    expect(hits(palette, EXCEPTIONS)).toEqual([])
  })
})

describe('type sizes come from one scale', () => {
  const SCALE = [11, 12, 13, 14, 16, 20]
  const NAMES = ['2xs', 'xs', 'sm', 'base', 'lg', 'xl']

  test('every `text-[…px]` is a size of the scale', () => {
    const off = hits(/text-\[[\d.]+px\]/g).filter((hit) => {
      const px = Number(/\[([\d.]+)px\]/.exec(hit)![1])
      return !SCALE.includes(px)
    })
    expect(off).toEqual([])
  })

  test('no `text-[…]` size in rem, em or any other unit: the scale has names', () => {
    expect(hits(/(?<![\w-])text-\[[\d.]+(?:rem|em|pt|vw|vh|%)\]/g)).toEqual([])
  })

  test('every named size is one of the scale: text-2xs, xs, sm, base, lg and xl', () => {
    const named = hits(/(?<![\w-])text-(?:[2-9]?xs|sm|base|lg|[2-9]?xl)(?![\w-])/g).filter((hit) => {
      const name = hit.slice(hit.lastIndexOf('text-') + 5)
      return !NAMES.includes(name)
    })
    expect(named).toEqual([])
  })

  test('the theme defines the scale, and no other size', () => {
    const css = readFileSync(INDEX_CSS, 'utf8')
    const sizes = [...css.matchAll(/^\s*--text-([\w]+):\s*(\d+)px;/gm)].map((m) => [m[1], Number(m[2])])
    expect(Object.fromEntries(sizes)).toEqual({ '2xs': 11, xs: 12, sm: 13, base: 14, lg: 16, xl: 20 })
    expect(css).toMatch(/--text-\*:\s*initial;/)
  })

  test('every font-size in CSS is a size of the scale, a name of it, or relative to the text around it', () => {
    // An `em` size is for code, which follows the size of the text it sits in (the mock does the same).
    const bad = hits(/font-size:\s*[^;}]+/g).filter((hit) => {
      const value = hit.slice(hit.indexOf(':') + 1).replace(/^.*font-size:\s*/, '').trim()
      if (/^var\(--text-(?:2xs|xs|sm|base|lg|xl)\)$/.test(value)) return false
      if (/^[\d.]+em$/.test(value) || value === 'inherit') return false
      const px = /^([\d.]+)px$/.exec(value)
      return px === null || !SCALE.includes(Number(px[1]))
    })
    expect(bad).toEqual([])
  })

  test('no inline fontSize outside the scale', () => {
    const off = hits(/fontSize:\s*[^,}\n]+/g).filter((hit) => {
      const px = /fontSize:\s*['"]?([\d.]+)(?:px)?['"]?$/.exec(hit)
      return px === null || !SCALE.includes(Number(px[1]))
    })
    expect(off).toEqual([])
  })
})

describe('shadows are only on what floats (ts-0269-ak, note 83)', () => {
  // The theme clears Tailwind's own shadows and names three: `shadow-hover` (a card under the pointer), `shadow-pop`
  // (a popover or a menu) and `shadow-modal` (a dialog). A card, a field or a button at rest has none.
  test('no Tailwind shadow size outside the theme: no shadow-xs, sm, md, lg, xl, 2xl or inner', () => {
    expect(hits(/(?<![\w-])(?:[a-z-]+:)*shadow-(?:xs|sm|md|lg|xl|2xl|inner)(?![\w-])/g)).toEqual([])
  })

  test('the theme clears the default shadows and defines the three', () => {
    const css = readFileSync(INDEX_CSS, 'utf8')
    expect(css).toMatch(/--shadow-\*:\s*initial;/)
    for (const name of ['hover', 'pop', 'modal']) {
      expect(css).toMatch(new RegExp(`--shadow-${name}:\\s*var\\(--shadow-`))
    }
  })
})
