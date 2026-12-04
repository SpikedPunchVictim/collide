import { describe, expect, test } from 'vitest'
import { runStateWords } from '../src/components/words.ts'

// What the Loop page says for a run that waits for its board's toolchain cache (ts-0260-rt): the run's state slot,
// which the page already shows, in plain words.

describe('a run paused for its board toolchain cache', () => {
  test('says what it waits for, that it happens once per board, and how long it takes', () => {
    expect(runStateWords({ state: 'paused', cause: 'cache' })).toBe(
      "Making this board's toolchain cache: once per board, a few minutes",
    )
  })

  test('is not said as the disk pause is', () => {
    expect(runStateWords({ state: 'paused', cause: 'cache' })).not.toBe(
      runStateWords({ state: 'paused', cause: 'disk' }),
    )
  })
})
