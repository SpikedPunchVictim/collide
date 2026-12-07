import { describe, expect, test } from 'vitest'
import { neighbour } from '../src/field/navigation.ts'
import { actionForKey, hasModifier, keyWords } from '../src/frame/actions.ts'

describe('arrow keys between cards', () => {
  const sizes = [3, 0, 2, 0, 1]

  test('down and up move within the column, and stop at its ends', () => {
    expect(neighbour(sizes, { column: 0, row: 0 }, 'down')).toEqual({ column: 0, row: 1 })
    expect(neighbour(sizes, { column: 0, row: 2 }, 'down')).toEqual({ column: 0, row: 2 })
    expect(neighbour(sizes, { column: 0, row: 2 }, 'up')).toEqual({ column: 0, row: 1 })
    expect(neighbour(sizes, { column: 0, row: 0 }, 'up')).toEqual({ column: 0, row: 0 })
  })

  test('right goes to the next column that has a card, skipping empty and folded ones', () => {
    expect(neighbour(sizes, { column: 0, row: 1 }, 'right')).toEqual({ column: 2, row: 1 })
    expect(neighbour(sizes, { column: 2, row: 0 }, 'right')).toEqual({ column: 4, row: 0 })
  })

  test('left goes to the previous column that has a card', () => {
    expect(neighbour(sizes, { column: 4, row: 0 }, 'left')).toEqual({ column: 2, row: 0 })
    expect(neighbour(sizes, { column: 2, row: 1 }, 'left')).toEqual({ column: 0, row: 1 })
  })

  test('a shorter column takes the focus to its last card', () => {
    expect(neighbour(sizes, { column: 0, row: 2 }, 'right')).toEqual({ column: 2, row: 1 })
    expect(neighbour(sizes, { column: 2, row: 1 }, 'right')).toEqual({ column: 4, row: 0 })
  })

  test('at the last column, right stays; at the first, left stays', () => {
    expect(neighbour(sizes, { column: 4, row: 0 }, 'right')).toEqual({ column: 4, row: 0 })
    expect(neighbour(sizes, { column: 0, row: 0 }, 'left')).toEqual({ column: 0, row: 0 })
  })
})

describe('the key back through the drawer (ts-0284-xk)', () => {
  test('is [ with the modifier, in the drawer scope', () => {
    expect(actionForKey('[', 'drawer', true)).toBe('drawer-back')
  })

  test('is not [ alone, nor the modifier with another key', () => {
    expect(actionForKey('[', 'drawer')).toBeNull()
    expect(actionForKey('[', 'drawer', false)).toBeNull()
    expect(actionForKey(']', 'drawer', true)).toBeNull()
  })

  test('is heard in no other scope', () => {
    for (const scope of ['window', 'field', 'drawer-edge'] as const) expect(actionForKey('[', scope, true)).toBeNull()
  })

  test('leaves the keys with no modifier as they were', () => {
    expect(actionForKey('Escape', 'drawer')).toBe('drawer-close')
    expect(actionForKey('Escape', 'drawer', true)).toBeNull()
    expect(actionForKey('1', 'window')).toBe('show-field')
  })

  test('is written as the command key on a Mac, and Ctrl elsewhere', () => {
    expect(keyWords('drawer-back', true)).toBe('⌘[')
    expect(keyWords('drawer-back', false)).toBe('Ctrl+[')
    expect(keyWords('drawer-close', true)).toBe('Escape')
  })

  test('is done by the command key on a Mac, Ctrl elsewhere, and by neither together or with Alt or Shift', () => {
    const keys = { altKey: false, shiftKey: false }
    expect(hasModifier({ ...keys, metaKey: true, ctrlKey: false }, true)).toBe(true)
    expect(hasModifier({ ...keys, metaKey: false, ctrlKey: true }, true)).toBe(false)
    expect(hasModifier({ ...keys, metaKey: false, ctrlKey: true }, false)).toBe(true)
    expect(hasModifier({ ...keys, metaKey: true, ctrlKey: false }, false)).toBe(false)
    expect(hasModifier({ ...keys, metaKey: true, ctrlKey: true }, true)).toBe(false)
    expect(hasModifier({ altKey: true, shiftKey: false, metaKey: true, ctrlKey: false }, true)).toBe(false)
    expect(hasModifier({ altKey: false, shiftKey: true, metaKey: true, ctrlKey: false }, true)).toBe(false)
  })
})
