import { describe, expect, test } from 'vitest'
import { ACTIONS, type NamedAction, actionForKey, keyWords } from '../src/frame/actions.ts'
import {
  PALETTE_ACTION_SPECS,
  type PaletteActionContext,
  type PaletteRun,
  type PaletteTask,
  actionPaletteItems,
  buildPaletteItems,
  missingPaletteActions,
} from '../src/frame/palette.ts'

const OPEN_TASKS_CTX: PaletteActionContext = {
  tab: 'tasks',
  settingsOpen: false,
  hasBoard: true,
  boardMissing: false,
  drawerOpen: false,
  drawerCanBack: false,
  drawerHasEdge: false,
  hasCards: true,
}

const TASKS: readonly PaletteTask[] = [
  { key: 'plan:ts-0431-nc', shortId: 'ts-0431-nc', title: 'Open anything from a command palette', status: 'active' },
  { key: 'plan:ts-0100-ab', shortId: 'ts-0100-ab', title: 'Fix cache invalidation', status: 'ready' },
]

const RUNS: readonly PaletteRun[] = [
  { id: 'r-901', taskKey: 'plan:ts-0431-nc', title: 'Open anything from a command palette', workflow: 'collide/quick', state: 'running' },
  { id: 'r-902', taskKey: 'plan:ts-0100-ab', title: 'Fix cache invalidation', workflow: 'collide/review', state: 'ended' },
]

describe('command palette coverage over Stage 6a named actions', () => {
  test('every named action in ACTIONS is present in the palette with its shortcut', () => {
    expect(missingPaletteActions(ACTIONS, PALETTE_ACTION_SPECS)).toEqual([])

    const items = buildPaletteItems({
      query: '',
      context: OPEN_TASKS_CTX,
      tasks: TASKS,
      runs: RUNS,
      mac: true,
    })
    const actionItems = items.filter((item) => item.kind === 'action')
    expect(actionItems.map((item) => item.name)).toEqual(ACTIONS.map((action) => action.name))
    for (const action of ACTIONS) {
      const entry = actionItems.find((item) => item.name === action.name)
      expect(entry).toBeDefined()
      expect(entry!.shortcut).toBe(keyWords(action.name, true))
    }
  })

  test('the coverage guard fails when a named action is missing from the palette', () => {
    const withExtra: readonly NamedAction[] = [
      ...ACTIONS,
      { name: 'phantom-action', label: 'A new action', key: 'p', scope: 'window' },
    ]
    expect(missingPaletteActions(withExtra, PALETTE_ACTION_SPECS)).toEqual(['phantom-action'])
  })

  test('open-palette is bound to Mod+K regardless of letter case', () => {
    expect(actionForKey('k', 'window', true)).toBe('open-palette')
    expect(actionForKey('K', 'window', true)).toBe('open-palette')
    expect(actionForKey('k', 'window', false)).toBeNull()
    expect(keyWords('open-palette', true)).toBe('⌘k')
    expect(keyWords('open-palette', false)).toBe('Ctrl+k')
  })
})

describe('command palette search and availability gating', () => {
  test('finds tasks by short id, full key, and title', () => {
    for (const q of ['ts-0100-ab', 'plan:ts-0100', 'CACHE invalidation']) {
      const results = buildPaletteItems({ query: q, context: OPEN_TASKS_CTX, tasks: TASKS, runs: RUNS })
      expect(results.some((item) => item.kind === 'task' && item.key === 'plan:ts-0100-ab')).toBe(true)
    }
  })

  test('finds runs by run id, task key, task title, and workflow', () => {
    for (const q of ['r-902', 'ts-0100-ab', 'cache invalidation', 'collide/review']) {
      const results = buildPaletteItems({ query: q, context: OPEN_TASKS_CTX, tasks: TASKS, runs: RUNS })
      expect(results.some((item) => item.kind === 'run' && item.runId === 'r-902')).toBe(true)
    }
  })

  test('disables drawer and board actions when the page would refuse them', () => {
    const noDrawer = actionPaletteItems(OPEN_TASKS_CTX, true)
    expect(noDrawer.find((a) => a.name === 'drawer-close')?.enabled).toBe(false)
    expect(noDrawer.find((a) => a.name === 'drawer-back')?.enabled).toBe(false)
    expect(noDrawer.find((a) => a.name === 'drawer-wider')?.enabled).toBe(false)
    expect(noDrawer.find((a) => a.name === 'drawer-narrower')?.enabled).toBe(false)
    expect(noDrawer.find((a) => a.name === 'card-down')?.enabled).toBe(true)

    const withDrawerNoBack = actionPaletteItems(
      { ...OPEN_TASKS_CTX, drawerOpen: true, drawerCanBack: false, drawerHasEdge: true },
      true,
    )
    expect(withDrawerNoBack.find((a) => a.name === 'drawer-close')?.enabled).toBe(true)
    expect(withDrawerNoBack.find((a) => a.name === 'drawer-back')?.enabled).toBe(false)
    expect(withDrawerNoBack.find((a) => a.name === 'drawer-back')?.disabledReason).toBe('No earlier task in the drawer')
    expect(withDrawerNoBack.find((a) => a.name === 'drawer-wider')?.enabled).toBe(true)

    const noBoard = actionPaletteItems({ ...OPEN_TASKS_CTX, hasBoard: false, hasCards: false }, true)
    expect(noBoard.find((a) => a.name === 'filter-search')?.enabled).toBe(false)
    expect(noBoard.find((a) => a.name === 'card-open')?.enabled).toBe(false)
    expect(noBoard.find((a) => a.name === 'show-overview')?.enabled).toBe(true)
    expect(buildPaletteItems({ query: 'ts-0100', context: { ...OPEN_TASKS_CTX, hasBoard: false }, tasks: TASKS, runs: RUNS })
      .find((item) => item.kind === 'task')?.enabled).toBe(false)

    const nonBoardLayout = actionPaletteItems({ ...OPEN_TASKS_CTX, boardLayout: false, hasCards: false }, true)
    for (const cardAction of ['card-down', 'card-up', 'card-right', 'card-left', 'card-open']) {
      const entry = nonBoardLayout.find((a) => a.name === cardAction)
      expect(entry?.enabled).toBe(false)
      expect(entry?.disabledReason).toBe('Switch to the Board layout to move between cards')
    }

    const firstRunCtx: PaletteActionContext = { ...OPEN_TASKS_CTX, firstRunOpen: true, hasCards: false }
    const firstRunActions = actionPaletteItems(firstRunCtx, true)
    expect(firstRunActions.find((a) => a.name === 'filter-search')?.enabled).toBe(false)
    expect(firstRunActions.find((a) => a.name === 'filter-search')?.disabledReason).toBe(
      'Finish opening this folder or choose a board first',
    )
    expect(firstRunActions.find((a) => a.name === 'card-open')?.enabled).toBe(false)
    expect(firstRunActions.find((a) => a.name === 'show-overview')?.enabled).toBe(true)
    const firstRunTask = buildPaletteItems({ query: 'ts-0100', context: firstRunCtx, tasks: TASKS, runs: RUNS }).find(
      (item) => item.kind === 'task',
    )
    expect(firstRunTask?.enabled).toBe(false)
    expect(firstRunTask?.disabledReason).toBe('Finish opening this folder or choose a board first')

    const unloadedBoard = actionPaletteItems({ ...OPEN_TASKS_CTX, boardLoaded: false, hasCards: false }, true)
    expect(unloadedBoard.find((a) => a.name === 'filter-search')?.enabled).toBe(false)
    expect(unloadedBoard.find((a) => a.name === 'filter-search')?.disabledReason).toBe('The board is not loaded yet')

    const emptyBoard = actionPaletteItems({ ...OPEN_TASKS_CTX, boardLoaded: true, boardEmpty: true, hasCards: false }, true)
    expect(emptyBoard.find((a) => a.name === 'filter-search')?.enabled).toBe(false)
    expect(emptyBoard.find((a) => a.name === 'filter-search')?.disabledReason).toBe('No tasks on this board yet')

    const settlingBoard = actionPaletteItems({ ...OPEN_TASKS_CTX, boardLoaded: true, boardEmpty: false, hasCards: false }, true)
    expect(settlingBoard.find((a) => a.name === 'filter-search')?.enabled).toBe(true)
  })
})
