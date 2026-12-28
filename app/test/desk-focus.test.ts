// Unit tests for Desk focus-on-feature state and undo (ts-0498-hb).
import { describe, expect, test } from 'vitest'
import {
  applyDeskFocus,
  WHOLE_BOARD,
  addFocusTask,
  applyFocus,
  clearFocus,
  removeFocusTask,
  undoFocus,
} from '../src/desk/focus.ts'

describe('applyDeskFocus', () => {
  test('the Desk naming no task ends the focus, and can be undone', () => {
    const focused = applyDeskFocus(WHOLE_BOARD, { label: 'Desk', entries: [{ key: 'plan:a', reason: 'why' }] })
    const ended = applyDeskFocus(focused, { label: '', entries: [] })
    expect(ended.entries).toEqual([])
    expect(undoFocus(ended).entries).toEqual(focused.entries)
  })
})

describe('Desk focus state', () => {
  test('applies focus, adds/removes tasks, clears to whole board, and supports undo', () => {
    const focused = applyFocus(WHOLE_BOARD, 'Search feature', [
      { key: 'plan:ts-1', reason: 'mentions search index' },
      { key: 'plan:ts-2', reason: 'adds query bar' },
    ])
    expect(focused.label).toBe('Search feature')
    expect(focused.entries).toHaveLength(2)

    const removed = removeFocusTask(focused, 'plan:ts-1')
    expect(removed.entries.map((e) => e.key)).toEqual(['plan:ts-2'])

    const undone = undoFocus(removed)
    expect(undone.entries.map((e) => e.key)).toEqual(['plan:ts-1', 'plan:ts-2'])

    const added = addFocusTask(removed, { key: 'plan:ts-3', reason: 'ranking tests' })
    expect(added.entries).toHaveLength(2)

    const cleared = clearFocus(added)
    expect(cleared.label).toBeNull()
    expect(cleared.entries).toHaveLength(0)

    const restored = undoFocus(cleared)
    expect(restored.label).toBe('Search feature')
    expect(restored.entries).toHaveLength(2)
  })
})
