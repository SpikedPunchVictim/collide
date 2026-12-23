// The scheme the window is drawn in (ts-0534-dm): the choice kept, and the script that draws it before the app is up.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { runInNewContext } from 'node:vm'
import { describe, expect, test } from 'vitest'
import { isDark, readAppearance } from '../src/lib/appearance.ts'

const early = readFileSync(join(import.meta.dirname, '..', 'public', 'appearance.js'), 'utf8')

/** What the early script draws. */
function drawnEarly(getItem: () => string | null, matches: boolean): boolean | undefined {
  let dark: boolean | undefined
  runInNewContext(early, {
    localStorage: { getItem },
    matchMedia: () => ({ matches }),
    document: { documentElement: { classList: { toggle: (_: string, on: boolean) => void (dark = on) } } },
  })
  return dark
}

describe('the appearance', () => {
  for (const [kept, onLight, onDark] of [
    [null, false, true],
    ['system', false, true],
    ['nonsense', false, true],
    ['light', false, false],
    ['dark', true, true],
  ] as const) {
    test(`kept as ${kept}, is the same before the app is up and after`, () => {
      for (const [systemIsDark, dark] of [[false, onLight], [true, onDark]] as const) {
        expect(isDark(readAppearance({ getItem: () => kept }), systemIsDark)).toBe(dark)
        expect(drawnEarly(() => kept, systemIsDark)).toBe(dark)
      }
    })
  }

  test('follows the system when the storage cannot be read', () => {
    const refused = () => {
      throw new Error('denied')
    }
    expect(drawnEarly(refused, true)).toBe(true)
  })
})
