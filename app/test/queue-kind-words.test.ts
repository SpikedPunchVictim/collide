import { describe, expect, test } from 'vitest'
import { QUEUE_KIND_WORDS } from '../src/components/words.ts'

// The words of a Queue item's kind for a source that could not check (ts-0171-ds). The card that shows the item waits
// for its mock note, so only the kind's name is here.

describe('the kind of a source that could not check', () => {
  test('is named', () => {
    expect(QUEUE_KIND_WORDS.source_check).toBe('Source unreachable')
  })

  test('is not named as an unverified item is', () => {
    expect(QUEUE_KIND_WORDS.source_check).not.toBe(QUEUE_KIND_WORDS.unverified)
  })
})
