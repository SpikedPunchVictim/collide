// Reads the colours the app ships, from `src/index.css` as text, and measures them (ts-0268-wz). The scheme blocks are
// the top-level `:root` rules (the light values and the roles derived from them) and the `.dark` rule over them. A
// value is resolved the way the browser resolves it: `var()` first, then `color-mix(in srgb, ...)`, which is the only
// function the scheme blocks use besides a hex and `transparent`. Channels are rounded to 8 bits once, at the end, as
// the browser draws them.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

export const INDEX_CSS = join(import.meta.dirname, '..', '..', 'src', 'index.css')

export type Mode = 'light' | 'dark'
export type Vars = ReadonlyMap<string, string>

/** Red, green and blue in 0 to 255, and alpha in 0 to 1. */
type Rgba = readonly [number, number, number, number]

/** The text of every top-level rule that has `selector` as one of its selectors (`:root, .dark` has both). */
function topLevelBlocks(css: string, selector: string): string[] {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, '')
  const found: string[] = []
  let depth = 0
  let head = ''
  let start = 0
  for (let i = 0; i < text.length; i++) {
    const c = text[i]
    if (c === '{') {
      if (depth === 0) {
        head = text.slice(start, i).trim()
        start = i + 1
      }
      depth++
    } else if (c === '}') {
      depth--
      if (depth === 0) {
        if (head.split(',').some((part) => part.trim() === selector)) found.push(text.slice(start, i))
        start = i + 1
      }
    } else if (c === ';' && depth === 0) {
      start = i + 1
    }
  }
  return found
}

/** The `--name: value` declarations of a block, split on the semicolons that are not inside parentheses. */
function declarations(block: string): [string, string][] {
  const out: [string, string][] = []
  let depth = 0
  let from = 0
  for (let i = 0; i <= block.length; i++) {
    const c = block[i]
    if (c === '(') depth++
    else if (c === ')') depth--
    else if (i === block.length || (c === ';' && depth === 0)) {
      const part = block.slice(from, i).trim()
      from = i + 1
      const at = part.indexOf(':')
      if (part.startsWith('--') && at > 0) out.push([part.slice(0, at).trim(), part.slice(at + 1).trim()])
    }
  }
  return out
}

/** Every variable in effect in `mode`: the `:root` blocks, and over them for dark the `.dark` blocks. */
export function schemeVars(css: string, mode: Mode): Vars {
  const vars = new Map<string, string>()
  const selectors = mode === 'light' ? [':root'] : [':root', '.dark']
  for (const selector of selectors) {
    for (const block of topLevelBlocks(css, selector)) {
      for (const [name, value] of declarations(block)) vars.set(name, value)
    }
  }
  return vars
}

/** `css` without its scheme blocks (every top-level `:root` and `.dark` rule), for a scan for stray colours. */
export function withoutSchemeBlocks(css: string): string {
  let out = css.replace(/\/\*[\s\S]*?\*\//g, '')
  for (const selector of [':root', '.dark']) {
    for (const block of topLevelBlocks(css, selector)) out = out.replace(block, '')
  }
  return out
}

/** Replaces every `var(--x)` by the value of `--x`, until none is left. A name that is not set is an error. */
function substitute(value: string, vars: Vars, trail: string[]): string {
  return value.replace(/var\(\s*(--[\w-]+)\s*\)/g, (_all, name: string) => {
    if (trail.includes(name)) throw new Error(`${name} refers to itself (${[...trail, name].join(' > ')})`)
    const next = vars.get(name)
    if (next === undefined) throw new Error(`the role ${name} is not set`)
    return substitute(next, vars, [...trail, name])
  })
}

/** Splits on the commas that are not inside parentheses. */
function splitTop(text: string): string[] {
  const parts: string[] = []
  let depth = 0
  let from = 0
  for (let i = 0; i < text.length; i++) {
    if (text[i] === '(') depth++
    else if (text[i] === ')') depth--
    else if (text[i] === ',' && depth === 0) {
      parts.push(text.slice(from, i).trim())
      from = i + 1
    }
  }
  parts.push(text.slice(from).trim())
  return parts
}

function parseColor(text: string): Rgba {
  const t = text.trim()
  if (t === 'transparent') return [0, 0, 0, 0]
  const hex = /^#([0-9a-f]{6})$/i.exec(t)
  if (hex) {
    const n = Number.parseInt(hex[1]!, 16)
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, 1]
  }
  const mix = /^color-mix\((.*)\)$/s.exec(t)
  if (mix) return parseMix(mix[1]!)
  throw new Error(`not a colour this reader knows: ${t}`)
}

/** `in srgb, A p%, B q%`: premultiplied mix, as CSS Color 4 defines it. A missing percentage is the rest. */
function parseMix(args: string): Rgba {
  const [space, ...stops] = splitTop(args)
  if (space !== 'in srgb' || stops.length !== 2) throw new Error(`not a mix this reader knows: ${args}`)
  const parsed = stops.map((stop) => {
    const m = /^(.*?)(?:\s+([\d.]+)%)?$/s.exec(stop)!
    return { color: parseColor(m[1]!), percent: m[2] === undefined ? null : Number(m[2]) }
  })
  const [a, b] = parsed as [(typeof parsed)[number], (typeof parsed)[number]]
  const pa = a.percent ?? (b.percent === null ? 50 : 100 - b.percent)
  const pb = b.percent ?? 100 - pa
  const wa = pa / (pa + pb)
  const wb = pb / (pa + pb)
  const alpha = a.color[3] * wa + b.color[3] * wb
  const channel = (i: 0 | 1 | 2) =>
    alpha === 0 ? 0 : (a.color[i] * a.color[3] * wa + b.color[i] * b.color[3] * wb) / alpha
  return [channel(0), channel(1), channel(2), alpha]
}

/** The colour of `expression` in `vars`, as three channels of 8 bits. Throws when a role is missing or not opaque. */
export function resolveColor(expression: string, vars: Vars): [number, number, number] {
  const [r, g, b, alpha] = parseColor(substitute(expression, vars, []))
  if (alpha !== 1) throw new Error(`${expression} is not opaque (alpha ${alpha})`)
  return [Math.round(r), Math.round(g), Math.round(b)]
}

function luminance([r, g, b]: readonly [number, number, number]): number {
  const channel = (v: number) => {
    const c = v / 255
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
  }
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

/** WCAG contrast of two colours: 1 to 21. */
export function contrastRatio(a: readonly [number, number, number], b: readonly [number, number, number]): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number]
  return (hi + 0.05) / (lo + 0.05)
}

/** A pair of colours that has to read: `fg` on `bg`, at `min` or better. */
export interface Pair {
  readonly name: string
  readonly fg: string
  readonly bg: string
  readonly min: number
}

const v = (role: string) => `var(--${role})`
// The fill of a callout is a role of the scheme (`--info-tint` and the rest), so the pair measures what ships.
const tint = (tone: string) => `var(--${tone}-tint)`
const TONES = ['primary', 'info', 'success', 'warning', 'error'] as const

/**
 * The pairs of the board mock's contrast table, and those of the waiting box (`contrastRows` in `docs/mockups/board.html`, note 79). The list is
 * written out here and not read from anywhere, so a pair that fails cannot be taken out by editing the CSS.
 */
export const PAIRS: readonly Pair[] = (() => {
  const pairs: Pair[] = []
  for (const surface of ['card', 'background', 'band']) {
    const on = surface === 'background' ? 'page' : surface
    pairs.push({ name: `Text on ${on}`, fg: v('foreground'), bg: v(surface), min: 4.5 })
    pairs.push({ name: `Secondary text on ${on}`, fg: v('muted-foreground'), bg: v(surface), min: 4.5 })
    pairs.push({ name: `Disabled text on ${on}`, fg: v('text-disabled'), bg: v(surface), min: 3 })
    for (const tone of TONES) pairs.push({ name: `${tone} as text on ${on}`, fg: v(tone), bg: v(surface), min: 4.5 })
  }
  for (const tone of TONES) pairs.push({ name: `Text on a ${tone} fill`, fg: v('on-fill'), bg: v(tone), min: 4.5 })
  pairs.push({ name: 'Field border on card', fg: v('input'), bg: v('card'), min: 3 })
  pairs.push({ name: 'Field border on band', fg: v('input'), bg: v('band'), min: 3 })
  pairs.push({ name: 'Primary on a selected row', fg: v('primary'), bg: v('primary-soft'), min: 4.5 })
  pairs.push({ name: 'Primary on a selected row, hovered', fg: v('primary'), bg: v('primary-soft-hover'), min: 4.5 })
  pairs.push({ name: 'Text on the top bar', fg: v('foreground'), bg: v('chrome'), min: 4.5 })
  pairs.push({ name: 'Secondary text on the top bar', fg: v('muted-foreground'), bg: v('chrome'), min: 4.5 })
  // The box that waits for the person, which the mock turned ocean after its table was made (ts-0559-oc).
  pairs.push({ name: 'Text on a waiting box', fg: v('foreground'), bg: v('ask-tint'), min: 4.5 })
  pairs.push({ name: 'Secondary text on a waiting box', fg: v('muted-foreground'), bg: v('ask-tint'), min: 4.5 })
  pairs.push({ name: 'The waiting label on a waiting box', fg: v('warning'), bg: v('ask-tint'), min: 4.5 })
  pairs.push({ name: 'Secondary text on the Review column', fg: v('muted-foreground'), bg: v('review-column'), min: 4.5 })
  for (const tone of ['info', 'error']) {
    pairs.push({ name: `Text on a ${tone} callout`, fg: v('foreground'), bg: tint(tone), min: 4.5 })
  }
  return pairs
})()

export interface Measured {
  readonly name: string
  readonly min: number
  /** The ratio, or null when a role of the pair is not in the CSS. */
  readonly ratio: number | null
  /** What went wrong, or null when the pair reads. */
  readonly problem: string | null
}

/** Measures every pair in `mode`. A pair whose role is missing is a problem, not a skipped row. */
export function measure(css: string, mode: Mode, pairs: readonly Pair[] = PAIRS): Measured[] {
  const vars = schemeVars(css, mode)
  return pairs.map(({ name, fg, bg, min }) => {
    try {
      const ratio = contrastRatio(resolveColor(fg, vars), resolveColor(bg, vars))
      return { name, min, ratio, problem: ratio >= min ? null : `${ratio.toFixed(2)} is below ${min}` }
    } catch (error) {
      return { name, min, ratio: null, problem: (error as Error).message }
    }
  })
}

export function readIndexCss(): string {
  return readFileSync(INDEX_CSS, 'utf8')
}
