import { renderToString } from 'react-dom/server'
import { describe, expect, test , vi } from 'vitest'
import { epicsOf } from '../src/epics/model.ts'
import { TasksPage } from '../src/tasks/TasksPage.tsx'
import { memoryStore } from '../src/tasks/folds.ts'
import { lensBoardOf } from '../src/tasks/lens.ts'
import { loadTasks, loadViews } from '../src/tasks/load.ts'
import type { TasksState } from '../src/tasks/useTasks.ts'
import { type Filters, NO_FILTERS, celOf } from '../src/filters/model.ts'
import { type Lens, type ToolReply, answerToolCall, corpusOf, createUiStore } from '../src/ui/index.ts'
import { TasksWorld } from './support/tasks-world.ts'
import { LARDER_EPIC, LARDER_EPIC_ITEM, LARDER_GROUPS, LARDER_TASKS, larder, larderWorld } from './support/larder.ts'

vi.mock('../src/tasks/FilterEpicsPills.tsx', () => import('./support/open-pills.tsx'))

// An epic is never a task card (ts-0226-ec): the listing gives the epic as an item and as a collection, and the Tasks
// page keeps only the collection. It is left out once, where the listing is read, so every consumer below sees tasks
// only.

const BOARD = 'b-alpha'
const noop = () => {}
const OWNER = new TasksWorld().owner

const IDLE: TasksState = {
  views: [],
  view: null,
  select: noop,
  goal: null,
  chooseGoal: noop,
  filters: NO_FILTERS,
  setFilters: noop,
  shared: false,
  sharedRead: true,
  reload: noop,
  reloadViews: noop,
  saveView: () => Promise.resolve(),
  shareView: () => Promise.resolve(''),
  data: null,
  problem: null,
  flashed: new Set(),
  updatedAt: null,
}

const read = (world: TasksWorld = larderWorld()) => loadTasks(world.owner, BOARD, null)

async function page(filters: Filters = NO_FILTERS) {
  const world = larderWorld()
  const views = await loadViews(world.owner, BOARD)
  const data = await loadTasks(world.owner, BOARD, null, null, celOf(filters))
  const tasksPage: TasksState = { ...IDLE, views, data, filters }
  return renderToString(<TasksPage owner={OWNER} boardId={BOARD} tasksPage={tasksPage} store={memoryStore()} />)
}

const cardsIn = (html: string) => html.match(/data-card="/g)?.length ?? 0
const epicsRegion = (html: string) => /<section[^>]*aria-label="Epics"[^]*?<\/section>/.exec(html)?.[0] ?? ''

describe('the listing the Tasks page reads', () => {
  test('keeps the epic out of the shown tasks, the view and the corpus, and keeps it as a collection', async () => {
    const data = await read()
    const keys = (tasks: readonly { key: string }[]) => tasks.map((each) => each.key)
    expect(keys(data.tasks)).toEqual(keys(LARDER_TASKS))
    expect(keys(data.inView)).toEqual(keys(LARDER_TASKS))
    expect(keys(data.corpus)).toEqual(keys(LARDER_TASKS))
    expect(data.collections.map((each) => each.id)).toEqual([LARDER_EPIC])
  })

  test('leaves the epic out of a filtered read as well', async () => {
    const world = larderWorld()
    const data = await loadTasks(world.owner, BOARD, null, null, '"api" in labels')
    expect(data.tasks.map((each) => each.key)).not.toContain(LARDER_EPIC)
    expect(data.inView.map((each) => each.key)).not.toContain(LARDER_EPIC)
  })

  test('is left alone for a board with no epic item: every task is kept', async () => {
    const world = larderWorld()
    world.listing = [...LARDER_TASKS]
    expect((await read(world)).tasks).toHaveLength(12)
  })
})

describe('the Tasks page over the larder board', () => {
  test('draws twelve cards in Ready, and none of them is the epic', async () => {
    const html = await page()
    const ready = /<section[^>]*aria-label="Ready"[^]*?<\/section>/.exec(html)?.[0] ?? ''
    expect(cardsIn(ready)).toBe(12)
    expect(cardsIn(html)).toBe(12)
    expect(html).not.toContain(`data-card="${LARDER_EPIC}`)
  })

  test('lists the epic in the Epics region and nowhere else', async () => {
    const html = await page()
    expect(epicsRegion(html)).toContain('Larder: kitchen stock tracker')
    expect(html.replace(epicsRegion(html), '')).not.toContain('Larder: kitchen stock tracker')
  })

  test('counts twelve tasks in the heading and says "Showing 3 of 12" under a choice, never 13', async () => {
    const html = await page({ ...NO_FILTERS, labels: ['infra'] })
    expect(html).toContain('Showing 3 of 12 tasks')
    expect(html).not.toContain('of 13')
  })

  test('has the epic as a card of the Epics region still, counted over its twelve tasks', async () => {
    const [card] = epicsOf(await read())
    expect(card?.id).toBe(LARDER_EPIC)
    expect(card?.total).toBe(12)
  })

  test('counts the chip of an ask over twelve tasks: the shown tasks of the board', async () => {
    const data = await read()
    expect(`${data.tasks.length} of ${data.corpus.length} tasks`).toBe('12 of 12 tasks')
  })
})

describe('the lens over the larder board', () => {
  const lens: Lens = {
    title: 'Related code',
    groups: Object.entries(LARDER_GROUPS).map(([name, numbers]) => ({ name, ids: numbers.map(larder), reason: 'r' })),
    rest: 'dim',
    source: { kind: 'agent', agent: 'claude-haiku', model: 'haiku' },
    at: '2026-11-29T10:00:00Z',
  }

  test('"Not grouped" holds the two tasks no group names, and never the epic', async () => {
    const board = lensBoardOf(lens, await read())
    expect(board.rest?.cards.map((card) => card.key)).toEqual([larder(3), larder(7)])
  })
})

describe('the tools\' corpus over the larder board', () => {
  const AT = '2026-11-29T10:00:00Z'

  async function window() {
    const data = await read()
    const store = createUiStore()
    store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(data.corpus) })
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b-larder\nnull' })
    const call = (name: string, args: unknown): ToolReply => {
      const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }
      return answerToolCall(store, { caller: 'external', message }, { tasks: data.corpus, at: AT })
    }
    return { store, call }
  }
  const text = (reply: ToolReply) => reply.content[0]?.text ?? ''

  test('refuses the epic in show_groups as an unknown task', async () => {
    const { call } = await window()
    const reply = call('show_groups', {
      surface: 'tasks',
      title: 'x',
      groups: [{ name: 'a', ids: [larder(1), LARDER_EPIC], reason: 'r' }],
    })
    expect(reply.isError).toBe(true)
    expect(text(reply)).toContain(`unknown task id ${LARDER_EPIC}`)
  })

  test('refuses the epic in highlight and in a filter\'s ids', async () => {
    const { call } = await window()
    expect(text(call('highlight', { surface: 'tasks', ids: [LARDER_EPIC] }))).toContain('unknown task id')
    const view = { surface: 'tasks', title: 't', filter: { ids: [LARDER_EPIC] } }
    expect(text(call('set_view', view))).toContain('unknown task id')
  })

  test('gives only tasks to query, and still knows the epic as a filter value', async () => {
    const { call, store } = await window()
    const reply = call('query', { subject: 'tasks', filter: {} })
    expect(reply.isError).not.toBe(true)
    expect(text(reply)).not.toContain(LARDER_EPIC_ITEM.title)
    const view = call('set_view', { surface: 'tasks', title: 'Larder', filter: { epic: [LARDER_EPIC] } })
    expect(view.isError).not.toBe(true)
    expect(store.get().screen.tasks.filter.epics).toEqual([LARDER_EPIC])
  })
})
