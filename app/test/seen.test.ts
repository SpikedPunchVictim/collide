// Table tests for Done since you looked (revision 29; ts-0407-vs).
import { describe, expect, it } from 'vitest'
import { isSessionUnseen, markUnreadTurn, nextSeenWrite } from '../src/runs/seen.ts'

describe('Done since you looked', () => {
  it('marks a session unseen only when turns exceed seenTurn', () => {
    expect(isSessionUnseen(0, 0)).toBe(false)
    expect(isSessionUnseen(1, 0)).toBe(true)
    expect(isSessionUnseen(2, 1)).toBe(true)
    expect(isSessionUnseen(2, 2)).toBe(false)
    expect(isSessionUnseen(2, 3)).toBe(false)
  })

  it.each([
    {
      name: 'stops while on screen in front window -> marks seen',
      input: { windowVisible: true, windowFocused: true, onScreen: true, turns: 1, lastWrittenTurn: 0 },
      expected: 1,
    },
    {
      name: 'same turn already written -> no duplicate write',
      input: { windowVisible: true, windowFocused: true, onScreen: true, turns: 1, lastWrittenTurn: 1 },
      expected: null,
    },
    {
      name: 'window hidden -> does not mark seen',
      input: { windowVisible: false, windowFocused: true, onScreen: true, turns: 2, lastWrittenTurn: 1 },
      expected: null,
    },
    {
      name: 'window behind another app -> does not mark seen',
      input: { windowVisible: true, windowFocused: false, onScreen: true, turns: 2, lastWrittenTurn: 1 },
      expected: null,
    },
    {
      name: 'session not on screen -> does not mark seen',
      input: { windowVisible: true, windowFocused: true, onScreen: false, turns: 2, lastWrittenTurn: 1 },
      expected: null,
    },
    {
      name: 'turn count did not advance -> no write',
      input: { windowVisible: true, windowFocused: true, onScreen: true, turns: 0, lastWrittenTurn: 0 },
      expected: null,
    },
  ])('$name', ({ input, expected }) => {
    expect(nextSeenWrite(input)).toBe(expected)
  })

  it('Mark unread sets seen turn back one turn (floored at 0)', () => {
    expect(markUnreadTurn(0)).toBe(0)
    expect(markUnreadTurn(1)).toBe(0)
    expect(markUnreadTurn(3)).toBe(2)
  })
})
