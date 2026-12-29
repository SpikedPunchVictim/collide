// Motion tokens and reduced-motion rules for ts-0496-pj: every eased transition/animation uses the motion tokens,
// lasts 300 ms or less, and stays inside `@media (prefers-reduced-motion: no-preference)`.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import { MAX_ANIMATED_CHANGES } from '../src/lib/motion.ts'
import { schemeVars } from './support/scheme.ts'

const INDEX_CSS = join(import.meta.dirname, '..', 'src', 'index.css')
const css = readFileSync(INDEX_CSS, 'utf8')

const CLASSES = [
  '.drawer-in',
  '.page-in',
  '.layout-in',
  '.panel-up',
  '.pop-in',
  '.dialog-in',
  '.fold-in',
  '.card-in',
  '.card-out',
  '.state-in',
] as const

describe('motion tokens and classes (ts-0496-pj)', () => {
  test('duration tokens used by motion classes are 300 ms or less', () => {
    const vars = schemeVars(css, 'light')
    for (const token of ['--dur-fast', '--dur-normal', '--dur-slow']) {
      const value = vars.get(token)
      expect(value, token).toMatch(/^\d+ms$/)
      expect(parseInt(value!, 10), token).toBeLessThanOrEqual(300)
    }
  })

  test('all motion classes are gated behind prefers-reduced-motion: no-preference and use tokens', () => {
    const block = /@media \(prefers-reduced-motion: no-preference\)\s*\{([\s\S]*?)\n\}/.exec(css)?.[1]
    expect(block).toBeDefined()
    for (const cls of CLASSES) {
      expect(block, cls).toContain(cls)
    }
    const durations = [...block!.matchAll(/animation:\s*[^;]+/g)].map((m) => m[0])
    expect(durations.length).toBeGreaterThanOrEqual(CLASSES.length)
    for (const decl of durations) {
      expect(decl, decl).toMatch(/var\(--dur-(?:fast|normal|slow)\)/)
      expect(decl, decl).toMatch(/var\(--ease-(?:out|in|in-out)\)/)
    }
  })

  test('bulk change threshold is positive and bounded', () => {
    expect(MAX_ANIMATED_CHANGES).toBeGreaterThan(0)
    expect(MAX_ANIMATED_CHANGES).toBeLessThanOrEqual(12)
  })
})
