import { describe, expect, test } from 'vitest'
import {
  checkOptimizeAnswer,
  initialOptimizeForm,
  optimizeCapWords,
  optimizeOptionId,
  safeSourceUrl,
} from '../src/runs/optimize.ts'

describe('optimize helpers', () => {
  test('initial form always resets both lift checkboxes off and web search on', () => {
    expect(initialOptimizeForm()).toEqual({
      noSpendCap: false,
      noTimeLimit: false,
      webSearch: true,
    })
  })

  test('checkOptimizeAnswer accepts valid options and rejects bad shapes', () => {
    const valid = checkOptimizeAnswer({
      summary: 'Two ideas found.',
      options: [
        {
          id: 'opt-1',
          title: 'Targeted tests',
          how: 'Pass --test <name> during Build.',
          effort: 'Small',
          saving: 'about 4 min',
          risk: 'Missed test fails later in Review.',
          sources: ['https://doc.rust-lang.org/cargo/commands/cargo-test.html'],
        },
      ],
    })
    expect(valid.ok).toBe(true)

    expect(checkOptimizeAnswer('plain prose').ok).toBe(false)
    expect(checkOptimizeAnswer({ options: [] }).ok).toBe(false)
    expect(checkOptimizeAnswer({ options: [], extra: true }).ok).toBe(false)
    expect(
      checkOptimizeAnswer({
        options: [{ title: 'A', how: 'B', effort: 'S', saving: '1s', risk: 'low' }],
      }).ok,
    ).toBe(false)
    expect(
      checkOptimizeAnswer({
        options: [{ title: 'A', how: 'B', effort: ' ', saving: '1s', risk: 'low', sources: [] }],
      }).ok,
    ).toBe(false)
    expect(
      checkOptimizeAnswer({
        options: [{ title: 'A', how: 'B', effort: 'S', saving: '1s', risk: 'low', sources: [''] }],
      }).ok,
    ).toBe(false)
  })

  test('safeSourceUrl only allows http/https links and blocks javascript:', () => {
    expect(safeSourceUrl('https://nexte.st/')).toBe('https://nexte.st/')
    expect(safeSourceUrl('javascript:alert(1)')).toBeNull()
    expect(safeSourceUrl('host/src/daemon.rs')).toBeNull()
  })

  test('optimizeCapWords notes when the repo budget still applies', () => {
    expect(optimizeCapWords(true, 0.25)).toContain('$0.25')
    expect(optimizeCapWords(true, 0.25)).toContain('still applies')
    expect(optimizeCapWords(true, null)).toBe('No spend cap')
  })

  test('optimizeOptionId preserves explicit id or falls back to opt-N', () => {
    expect(
      optimizeOptionId(
        { id: 'custom', title: 'A', how: 'B', effort: 'S', saving: '1s', risk: 'low', sources: [] },
        0,
      ),
    ).toBe('custom')
    expect(
      optimizeOptionId({ title: 'A', how: 'B', effort: 'S', saving: '1s', risk: 'low', sources: [] }, 1),
    ).toBe('opt-2')
  })
})
