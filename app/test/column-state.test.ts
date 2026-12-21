// A Field column's list state (ts-0309-ga; note 106; the mock's `s-states-column`): empty with a line for what the
// column means, loading while the board settles, an error for its one stale source, and the head's count and sub line.
import { describe, expect, test } from 'vitest'
import { COLUMN_SUB, columnCount, columnStateOf, emptyHint, sourceOfColumn } from '../src/field/column-state.ts'
import type { Column, Lane } from '../src/field/model.ts'

const ready: Column = { key: 'ready', label: 'Ready', category: 'ready', sub: 'can start' }
const lane = (column: Column, cards = 0): Lane =>
  ({ column, cards: Array.from({ length: cards }, (_, i) => ({ id: `c${i}`, slot: `s${i}`, key: `plan:${i}` })) }) as unknown as Lane
const data = (over: Partial<{ sources: { name: string }[]; staleSources: object[]; settling: boolean }> = {}) =>
  ({ sources: [{ name: 'plan' }, { name: 'github' }], staleSources: [], settling: false, ...over }) as never

describe('a column as a list', () => {
  test('empty says what is missing and when it fills, from what the column means', () => {
    expect(columnStateOf(lane(ready), data())).toEqual({
      kind: 'empty',
      hint: 'A task shows here when it is ready to start.',
    })
    expect(emptyHint({ key: 'epic:e1', label: 'Parser', sub: '' })).toBe('A task shows here when it is in this epic.')
    expect(emptyHint({ key: 'label:ux', label: 'ux', sub: '' })).toBe('A task shows here when it has this label.')
    expect(emptyHint({ key: 'source:plan', label: 'plan', sub: '' })).toBe('A task shows here when it is in this source.')
    for (const category of ['backlog', 'active', 'review', 'done', 'dropped'] as const) {
      expect(emptyHint({ key: category, label: category, category, sub: '' })).toMatch(/^A task shows here when /)
    }
  })

  test('loading while the board settles and the column has no card; read once it has one', () => {
    expect(columnStateOf(lane(ready), data({ settling: true }))).toEqual({ kind: 'loading' })
    expect(columnStateOf(lane(ready, 2), data({ settling: true }))).toEqual({ kind: 'read' })
  })

  test("an error for the column's one stale source, never for a column of many sources or a quiet one", () => {
    const stale = [{ source: 'plan', reason: 'timed out', cause: 'network' }]
    const planColumn: Column = { key: 'source:plan', label: 'plan', sub: '' }
    expect(columnStateOf(lane(planColumn, 1), data({ staleSources: stale }))).toEqual({
      kind: 'error',
      source: 'plan',
      reason: 'timed out',
    })
    expect(columnStateOf(lane(ready, 1), data({ staleSources: stale })).kind).toBe('read')
    expect(columnStateOf(lane(ready), data({ sources: [{ name: 'plan' }], staleSources: stale })).kind).toBe('error')
    const quiet = [{ source: 'plan', reason: 'signed out', cause: 'auth', quiet: true }]
    expect(columnStateOf(lane(planColumn, 1), data({ staleSources: quiet })).kind).toBe('read')
  })

  test('the one source of a column', () => {
    expect(sourceOfColumn({ key: 'source:github', label: 'github', sub: '' }, data())).toBe('github')
    expect(sourceOfColumn(ready, data())).toBeNull()
    expect(sourceOfColumn(ready, data({ sources: [{ name: 'plan' }] }))).toBe('plan')
  })

  test('the head says … while loading and – when it could not be read and holds nothing', () => {
    expect(columnCount({ kind: 'loading' }, 0)).toBe('…')
    expect(columnCount({ kind: 'error', source: 'plan', reason: '' }, 0)).toBe('–')
    expect(columnCount({ kind: 'error', source: 'plan', reason: '' }, 3)).toBeNull()
    expect(columnCount({ kind: 'empty', hint: '' }, 0)).toBeNull()
    expect(COLUMN_SUB).toEqual({
      loading: 'loading',
      empty: 'nothing in it',
      error: 'could not be read',
      denied: 'not trusted',
    })
  })
})
