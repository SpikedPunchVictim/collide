import { describe, expect, test } from 'vitest'
import { ACTIONS, actionForKey, keyOf, tabOfAction } from '../src/frame/actions.ts'
import { TABS } from '../src/frame/tabs.ts'

// The named actions of the window (Stage 6a, Named actions): one list, each with its key, and the keys bound from it.

describe('the list of named actions', () => {
  test('every name is its own, and every key is one per scope', () => {
    expect(new Set(ACTIONS.map((action) => action.name)).size).toBe(ACTIONS.length)
    const keys = ACTIONS.map((action) => `${action.scope}:${'mod' in action ? 'mod+' : ''}${action.key}`)
    expect(new Set(keys).size).toBe(keys.length)
  })

  test('each has words for the palette', () => {
    expect(ACTIONS.length).toBeGreaterThan(0)
    for (const action of ACTIONS) expect(action.label.length).toBeGreaterThan(3)
  })

  test('the four tabs are shown by the keys 1, 4, 5 and 6, in the order of the tabs', () => {
    expect(TABS.map((tab) => keyOf(`show-${tab.id}` as never))).toEqual(['1', '4', '5', '6'])
    expect(TABS.map((tab) => tabOfAction(`show-${tab.id}` as never))).toEqual(TABS.map((tab) => tab.id))
  })

  test.each([
    ['0', 'show-overview'],
    ['1', 'show-tasks'],
    ['2', 'show-runs'],
    ['3', 'show-waiting'],
    ['4', 'show-planning'],
    ['5', 'show-comms'],
    ['6', 'show-events'],
  ])('the key %s does %s in the window', (key, name) => {
    expect(actionForKey(key, 'window')).toBe(name)
  })

  test.each(['7', '12', 'a', ''])('the key %j does nothing in the window', (key) => {
    expect(actionForKey(key, 'window')).toBeNull()
  })

  test('the key / goes to the search of the filter bar, from anywhere in the window', () => {
    expect(actionForKey('/', 'window')).toBe('filter-search')
    expect(actionForKey('/', 'tasks')).toBeNull()
    expect(keyOf('filter-search')).toBe('/')
    expect(tabOfAction('filter-search')).toBeNull()
  })

  test('an action that is not a tab shows no tab', () => {
    expect(tabOfAction(null)).toBeNull()
    expect(tabOfAction('card-open')).toBeNull()
  })
})

describe('the Tasks page actions', () => {
  test.each([
    ['ArrowDown', 'card-down'],
    ['ArrowUp', 'card-up'],
    ['ArrowRight', 'card-right'],
    ['ArrowLeft', 'card-left'],
    ['Enter', 'card-open'],
  ])('the key %s does %s on the board', (key, name) => {
    expect(actionForKey(key, 'tasks')).toBe(name)
  })

  test('the board hears none of the tab keys, and the window none of the card keys', () => {
    expect(actionForKey('1', 'tasks')).toBeNull()
    expect(actionForKey('ArrowDown', 'window')).toBeNull()
  })
})

describe('the drawer actions', () => {
  test('Escape closes the drawer, wherever the focus is in the window', () => {
    expect(actionForKey('Escape', 'drawer')).toBe('drawer-close')
  })

  test.each([
    ['ArrowLeft', 'drawer-wider'],
    ['ArrowRight', 'drawer-narrower'],
  ])('the key %s does %s on the drawer edge', (key, name) => {
    expect(actionForKey(key, 'drawer-edge')).toBe(name)
  })

  test('the edge hears no other key, and the board and the window hear none of the drawer keys', () => {
    expect(actionForKey('ArrowUp', 'drawer-edge')).toBeNull()
    expect(actionForKey('Escape', 'tasks')).toBeNull()
    expect(actionForKey('Escape', 'window')).toBeNull()
    expect(actionForKey('ArrowLeft', 'drawer')).toBeNull()
  })

  test('none of them shows a tab', () => {
    expect(tabOfAction('drawer-close')).toBeNull()
    expect(tabOfAction('drawer-wider')).toBeNull()
  })
})
