// The colours the app ships read (ts-0268-wz, note 79 of the board mock): the 38 pairs of the mock's contrast table,
// for palette B in light and in dark, measured from `src/index.css` itself. Text needs 4.5:1, a field border and
// disabled text 3:1. The pair list is fixed in `support/scheme.ts`, and a pair whose role is not in the CSS fails.
import { describe, expect, test } from 'vitest'
import { type Mode, type Pair, PAIRS, measure, readIndexCss } from './support/scheme.ts'

const css = readIndexCss()
const MODES: readonly Mode[] = ['light', 'dark']

describe('the contrast of the shipped colours', () => {
  test("the pair list is the mock's 38", () => {
    expect(PAIRS).toHaveLength(38)
    expect(new Set(PAIRS.map((pair) => pair.name)).size).toBe(38)
  })

  test.each(MODES)('every pair reads in %s', (mode) => {
    const failing = measure(css, mode).filter((row) => row.problem !== null)
    expect(failing.map((row) => `${row.name}: ${row.problem}`)).toEqual([])
  })

  test('the tightest light pair is info as text on the band, 4.63', () => {
    const row = measure(css, 'light').find((r) => r.name === 'info as text on band')
    expect(row?.ratio?.toFixed(2)).toBe('4.63')
  })

  test('the tightest dark pair is primary on a selected row, hovered, 4.72', () => {
    const row = measure(css, 'dark').find((r) => r.name === 'Primary on a selected row, hovered')
    expect(row?.ratio?.toFixed(2)).toBe('4.72')
  })
})

describe('the check itself', () => {
  const pair: Pair = { name: 'Text on card', fg: 'var(--foreground)', bg: 'var(--card)', min: 4.5 }

  test('a pair below its minimum fails', () => {
    const pale = ':root { --card: #ffffff; --foreground: #aaaaaa; }'
    const [row] = measure(pale, 'light', [pair])
    expect(row?.problem).toMatch(/below 4\.5/)
  })

  test('a pair whose role is missing fails, and does not pass for want of a value', () => {
    const small = ':root { --card: #ffffff; --foreground: #000000; }'
    const [row] = measure(small, 'light', [{ ...pair, name: 'Text on band', bg: 'var(--no-such-role)' }])
    expect(row?.ratio).toBeNull()
    expect(row?.problem).toMatch(/--no-such-role is not set/)
  })

  test('the real CSS fails when a role of the list is taken out of it', () => {
    const without = css.replace(/--text-disabled:[^;]*;/g, '')
    const failing = measure(without, 'light').filter((row) => row.problem !== null)
    expect(failing.map((row) => row.name)).toContain('Disabled text on card')
  })

  test('a mix is resolved as the browser mixes it, and rounded once at the end', () => {
    const mixed = ':root { --a: #000000; --b: #ffffff; --m: color-mix(in srgb, var(--a) 25%, var(--b)); }'
    const [row] = measure(mixed, 'light', [{ name: 'mix', fg: 'var(--m)', bg: 'var(--a)', min: 1 }])
    // 25% black over white is 191.25 a channel, drawn as 191.
    expect(row?.ratio?.toFixed(2)).toBe('11.42')
  })

  test('a mix with transparent keeps the colour and gives back only its alpha, so it is not a contrast colour', () => {
    const glow = ':root { --a: #102030; --g: color-mix(in srgb, var(--a) 12%, transparent); }'
    const [row] = measure(glow, 'light', [{ name: 'glow', fg: 'var(--g)', bg: 'var(--a)', min: 1 }])
    expect(row?.problem).toMatch(/not opaque/)
  })
})
