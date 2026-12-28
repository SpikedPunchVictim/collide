// View tests for FocusChips (ts-0498-hb).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { FocusChips } from '../src/desk/FocusChips.tsx'
import { WHOLE_BOARD, applyFocus, clearFocus } from '../src/desk/focus.ts'

describe('FocusChips', () => {
  test('renders nothing on whole board with no undo history', () => {
    const html = renderToString(
      <FocusChips focus={WHOLE_BOARD} onRemove={() => {}} onClear={() => {}} onUndo={() => {}} />,
    )
    expect(html).toBe('')
  })

  test('renders focus label, reason-annotated task chips, Whole board, and Undo', () => {
    const focused = applyFocus(WHOLE_BOARD, 'Search ranking', [
      { key: 'plan:ts-1', reason: 'updates BM25 scoring' },
      { key: 'plan:ts-2', reason: 'adds ranking tests' },
    ])
    const html = renderToString(
      <FocusChips focus={focused} onRemove={() => {}} onClear={() => {}} onUndo={() => {}} />,
    )
    expect(html).toContain('Focus: Search ranking')
    expect(html).toContain('plan:ts-1')
    expect(html).toContain('updates BM25 scoring')
    expect(html).toContain('Whole board')
    expect(html).toContain('Undo')

    const cleared = clearFocus(focused)
    const undoOnly = renderToString(
      <FocusChips focus={cleared} onRemove={() => {}} onClear={() => {}} onUndo={() => {}} />,
    )
    expect(undoOnly).not.toContain('Whole board')
    expect(undoOnly).toContain('Undo')
  })

  test('offers the tasks left out of the focus to be added', () => {
    const focused = applyFocus(WHOLE_BOARD, 'Desk', [{ key: 'plan:ts-1', reason: 'why' }])
    const html = renderToString(
      <FocusChips
        focus={focused}
        candidates={[{ key: 'plan:ts-9', title: 'Left out' }]}
        onAdd={() => {}}
        onRemove={() => {}}
        onClear={() => {}}
        onUndo={() => {}}
      />,
    )
    expect(html).toContain('Add a task to the focus')
    expect(html).toContain('plan:ts-9 Left out')
  })
})
