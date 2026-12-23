import { describe, expect, test } from 'vitest'
import type { OutputEntry } from '../src/components/types.ts'
import {
  MAX_SHOWN,
  type OutputAction,
  atEnd,
  emptyOutput,
  grouped,
  hasOlder,
  isBookkeeping,
  reduceOutput,
  shownText,
} from '../src/runs/output.ts'

// The output pane's window of a log (ts-0402-zz): pages in both directions, and live notices joined to them.

const entry = (index: number): OutputEntry => ({ index, wall_ms: index, event: { type: 'message', text: `${index}` } })
const range = (from: number, to: number) => Array.from({ length: to - from }, (_, at) => entry(from + at))
const page = (from: number, to: number): OutputAction => ({ type: 'page', entries: range(from, to) })
const live = (index: number): OutputAction => ({ type: 'live', entry: entry(index) })
const run = (...actions: OutputAction[]) => actions.reduce(reduceOutput, emptyOutput)
const span = (state: ReturnType<typeof run>) => [state.entries?.[0]?.index, state.entries?.at(-1)?.index]

describe('paging', () => {
  test('an older page goes before the window, once', () => {
    const state = run(page(200, 400), page(0, 200), page(0, 200))
    expect(state.entries).toHaveLength(400)
    expect([span(state), hasOlder(state), atEnd(state)]).toEqual([[0, 399], false, true])
  })

  test('the window is bounded, and drops from the far end', () => {
    const newest = run(page(1000, 1000 + MAX_SHOWN), page(800, 1000))
    expect(span(newest)).toEqual([800, 799 + MAX_SHOWN])
    expect(atEnd(newest)).toBe(false)
    const forward = reduceOutput(newest, page(800 + MAX_SHOWN, 1000 + MAX_SHOWN))
    expect(forward.entries).toHaveLength(MAX_SHOWN)
    expect([span(forward), atEnd(forward)]).toEqual([[1000, 999 + MAX_SHOWN], true])
  })
})

describe('live joins', () => {
  test('the next entry is appended, and a repeat is not', () => {
    const state = run(page(0, 2), live(2), live(2), live(1))
    expect(span(state)).toEqual([0, 2])
    expect(state.entries).toHaveLength(3)
  })

  test('an entry past a gap is counted and not shown until the gap is loaded', () => {
    const gap = run(page(0, 2), live(4))
    expect([span(gap), atEnd(gap)]).toEqual([[0, 1], false])
    const filled = reduceOutput(gap, page(2, 5))
    expect([span(filled), atEnd(filled)]).toEqual([[0, 4], true])
  })

  test('an entry before the first page is counted, so the page is known to be short', () => {
    const state = run(live(3), page(0, 3))
    expect([span(state), atEnd(state)]).toEqual([[0, 2], false])
  })

  test('an empty page ends the log at the window, so it is not asked for again', () => {
    expect(atEnd(run(page(0, 2), live(4), page(2, 2)))).toBe(true)
  })

  test('index 0 again starts the log over', () => {
    expect(span(run(page(0, 5), live(0)))).toEqual([0, 0])
  })
})

test('control and direction characters are written out, and nothing else changes', () => {
  expect(shownText('\u001b[31mred\u001b[0m\r\u202e\tok\n<b>')).toBe('\\u001b[31mred\\u001b[0m\\u000d\\u202e\tok\n<b>')
})

describe('bookkeeping', () => {
  const hook = (more: object) =>
    ({ type: 'hook_call', name: 'n', event: 'PreToolUse', outcome: 'success', ...more }) as OutputEntry['event']
  const other: OutputEntry['event'] = { type: 'other', raw_type: 'system/thinking_tokens' }

  test('a hook that let a call through is bookkeeping, and one that failed or refused is not', () => {
    expect([hook({}), hook({ decision: 'allow' })].map(isBookkeeping)).toEqual([true, true])
    expect([hook({ outcome: 'error' }), hook({ decision: 'deny' })].map(isBookkeeping)).toEqual([false, false])
  })

  test('each unbroken run of it is one group, and no entry is lost', () => {
    const entries = [entry(0), { ...entry(1), event: other }, { ...entry(2), event: other }, entry(3), entry(4)]
    const groups = grouped(entries)
    expect(groups.map((group) => group.entries.length)).toEqual([1, 2, 1, 1])
    expect(groups.flatMap((group) => group.entries)).toEqual(entries)
  })
})
