// Unit tests for multi-task selection and group-build preview (ts-0558-ms).
import { describe, expect, test } from 'vitest'
import { buildGroupPreview, rangeSelection, toggleSelection } from '../src/tasks/selection.ts'

describe('task selection helpers', () => {
  test('toggleSelection adds and removes individual tasks', () => {
    const one = toggleSelection(new Set(), 'a')
    expect([...one]).toEqual(['a'])
    expect([...toggleSelection(one, 'b')]).toEqual(['a', 'b'])
    expect([...toggleSelection(one, 'a')]).toEqual([])
  })

  test('rangeSelection takes every task between anchor and target in either direction', () => {
    const keys = ['a', 'b', 'c', 'd']
    expect([...rangeSelection(keys, new Set(), 'b', 'd')]).toEqual(['b', 'c', 'd'])
    expect([...rangeSelection(keys, new Set(), 'd', 'b')]).toEqual(['d', 'c', 'b'].sort((x, y) => keys.indexOf(x) - keys.indexOf(y)))
  })

  test('buildGroupPreview orders ready tasks, leaves out non-ready tasks, and flags unselected blockers', () => {
    const all = [
      { key: 'dep', title: 'Base dep', category: 'ready' as const, blockedBy: [] },
      { key: 't1', title: 'First', category: 'ready' as const, blockedBy: ['dep'] },
      { key: 't2', title: 'Second', category: 'ready' as const, blockedBy: ['t1'] },
      { key: 'done1', title: 'Already done', category: 'done' as const, blockedBy: [] },
    ]
    const preview = buildGroupPreview(new Set(['t2', 't1', 'done1']), all)
    expect(preview.ordered.map((t) => t.key)).toEqual(['t1', 't2'])
    expect(preview.leftOut.map((t) => t.key)).toEqual(['done1'])
    expect(preview.missingBlockers).toEqual(['dep'])
  })
})
