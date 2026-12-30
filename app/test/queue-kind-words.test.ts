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

// The words of a Queue item's kind for a status no one mapped (ts-0299-uk). Its card is ts-0300-rw's.

describe('the kind of a status no one mapped', () => {
  test('is named', () => {
    expect(QUEUE_KIND_WORDS.status_check).toBe('Status not mapped')
  })

  test('is not named as a source that could not check is', () => {
    expect(QUEUE_KIND_WORDS.status_check).not.toBe(QUEUE_KIND_WORDS.source_check)
  })
})

describe('the kind of a questions.keep ask item', () => {
  test('is named', () => {
    expect(QUEUE_KIND_WORDS.questions_keep).toBe('Where to keep questions')
  })
})
