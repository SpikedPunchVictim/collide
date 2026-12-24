// Where the chat's arrows go (ts-0545-ch).
import { describe, expect, test } from 'vitest'
import { hopsOf } from '../src/chat/turns.ts'

const tops = [0, 500, 1000]

describe('hopsOf', () => {
  test('at the end, the last message is in view, up goes to it, and down has nowhere to go', () => {
    expect(hopsOf({ tops, scrollTop: 1400, end: true, at: null })).toEqual({ now: 3, count: 3, up: 2, down: null })
  })

  test('between two messages, the arrows go to the one above and the one below', () => {
    expect(hopsOf({ tops, scrollTop: 700, end: false, at: null })).toEqual({ now: 2, count: 3, up: 1, down: 2 })
  })

  test('on a message an arrow went to, the arrows go to its neighbours', () => {
    expect(hopsOf({ tops, scrollTop: 500, end: false, at: 1 })).toEqual({ now: 2, count: 3, up: 0, down: 2 })
  })

  test('up is off on the first message', () => {
    expect(hopsOf({ tops, scrollTop: 0, end: false, at: 0 }).up).toBeNull()
  })

  test('down from the last message goes to the end', () => {
    expect(hopsOf({ tops, scrollTop: 1000, end: false, at: 2 }).down).toBe(3)
  })

  test('a last message already at the end leaves down off', () => {
    expect(hopsOf({ tops, scrollTop: 1000, end: true, at: 2 }).down).toBeNull()
  })

  test('with no message of the person, both are off at the end', () => {
    expect(hopsOf({ tops: [], scrollTop: 0, end: true, at: null })).toEqual({ now: 1, count: 0, up: null, down: null })
  })
})
