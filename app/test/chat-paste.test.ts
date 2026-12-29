// Folding long pastes in the shared chat (ts-0547-lp).
import { describe, expect, test } from 'vitest'
import {
  buildMessage,
  FOLD_LINES,
  type FoldedPaste,
  joinPasteText,
  lineCount,
  normalizeLines,
  pasteLabel,
  shouldFoldPaste,
  unfoldPaste,
} from '../src/chat/paste.ts'

const linesOf = (count: number) => Array.from({ length: count }, (_, index) => `line ${index + 1}`).join('\n')

describe('lineCount and shouldFoldPaste', () => {
  test('counts lines across LF, CRLF and CR endings and drops one trailing newline', () => {
    expect(lineCount('')).toBe(0)
    expect(lineCount('one')).toBe(1)
    expect(lineCount('one\n')).toBe(1)
    expect(lineCount('one\r\ntwo\r\nthree\r\n')).toBe(3)
    expect(lineCount('one\rtwo\rthree')).toBe(3)
    expect(normalizeLines('a\r\nb\rc')).toBe('a\nb\nc')
  })

  test('keeps short pastes plain text and folds long non-blank pastes', () => {
    expect(shouldFoldPaste(linesOf(1))).toBe(false)
    expect(shouldFoldPaste(linesOf(FOLD_LINES - 1))).toBe(false)
    expect(shouldFoldPaste(linesOf(FOLD_LINES))).toBe(true)
    expect(shouldFoldPaste(`${linesOf(240)}\n`)).toBe(true)
    expect(shouldFoldPaste('\n'.repeat(20))).toBe(false)
  })

  test('formats chip labels with comma grouping from 1,000', () => {
    expect(pasteLabel(10)).toBe('Pasted 10 lines')
    expect(pasteLabel(240)).toBe('Pasted 240 lines')
    expect(pasteLabel(1240)).toBe('Pasted 1,240 lines')
  })
})

describe('buildMessage and unfoldPaste', () => {
  const first: FoldedPaste = { id: 'p0', text: linesOf(12), lines: 12 }
  const second: FoldedPaste = { id: 'p1', text: `${linesOf(10)}\n`, lines: 10 }

  test('joins pasted text before surrounding words without losing characters', () => {
    expect(joinPasteText('', 'hi')).toBe('hi')
    expect(joinPasteText('log', '')).toBe('log')
    expect(joinPasteText('log', 'hi')).toBe('log\n\nhi')
    expect(joinPasteText('log\n', 'hi')).toBe('log\n\nhi')
  })

  test('builds plain messages when there are no chips', () => {
    expect(buildMessage('  hello  ', [])).toEqual({ full: 'hello', body: 'hello', pastes: [] })
  })

  test('builds full text for one or more chips with or without typed words', () => {
    expect(buildMessage('', [first])).toEqual({ full: first.text, body: '', pastes: [first] })
    expect(buildMessage('What broke?', [first])).toEqual({
      full: `${first.text}\n\nWhat broke?`,
      body: 'What broke?',
      pastes: [first],
    })
    expect(buildMessage('Compare these', [first, second])).toEqual({
      full: `${first.text}\n\n${second.text}\nCompare these`,
      body: 'Compare these',
      pastes: [first, second],
    })
  })

  test('unfolds a chip back into plain text in the draft', () => {
    expect(unfoldPaste('', first)).toBe(first.text)
    expect(unfoldPaste('What broke?', first)).toBe(`${first.text}\n\nWhat broke?`)
  })
})
