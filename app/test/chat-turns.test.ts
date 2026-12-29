// Where the chat's arrows go (ts-0545-ch), and the order earlier messages come back in (ts-0550-eb).
import { describe, expect, test } from 'vitest'
import { type ChatTurn, hopsOf, myMessagesOf, recallOf } from '../src/chat/turns.ts'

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

describe('recallOf', () => {
  const messages = ['first', 'second', 'third']

  test('myMessagesOf keeps only the person messages in sent order', () => {
    const turns: ChatTurn[] = [
      { id: '1', mine: null, reply: 'hi' },
      { id: '2', mine: 'first', reply: 'a' },
      { id: '3', mine: null, reply: 'note' },
      { id: '4', mine: 'second', reply: null },
    ]
    expect(myMessagesOf(turns)).toEqual(['first', 'second'])
  })

  test('up walks back from the last message and stops at the first', () => {
    const a = recallOf({ messages, at: null, key: 'up' })
    expect(a).toEqual({ at: 2, text: 'third' })
    const b = recallOf({ messages, at: a!.at, key: 'up' })
    expect(b).toEqual({ at: 1, text: 'second' })
    const c = recallOf({ messages, at: b!.at, key: 'up' })
    expect(c).toEqual({ at: 0, text: 'first' })
    expect(recallOf({ messages, at: c!.at, key: 'up' })).toBeNull()
  })

  test('down walks forward to the empty box, and does nothing from it', () => {
    const a = recallOf({ messages, at: 0, key: 'down' })
    expect(a).toEqual({ at: 1, text: 'second' })
    const b = recallOf({ messages, at: a!.at, key: 'down' })
    expect(b).toEqual({ at: 2, text: 'third' })
    const c = recallOf({ messages, at: b!.at, key: 'down' })
    expect(c).toEqual({ at: null, text: '' })
    expect(recallOf({ messages, at: c!.at, key: 'down' })).toBeNull()
  })

  test('with no messages, up and down do nothing', () => {
    expect(recallOf({ messages: [], at: null, key: 'up' })).toBeNull()
    expect(recallOf({ messages: [], at: null, key: 'down' })).toBeNull()
  })

  test('duplicate messages step by position', () => {
    const dupes = ['same', 'other', 'same']
    expect(recallOf({ messages: dupes, at: null, key: 'up' })).toEqual({ at: 2, text: 'same' })
    expect(recallOf({ messages: dupes, at: 2, key: 'up' })).toEqual({ at: 1, text: 'other' })
    expect(recallOf({ messages: dupes, at: 1, key: 'up' })).toEqual({ at: 0, text: 'same' })
  })
})
