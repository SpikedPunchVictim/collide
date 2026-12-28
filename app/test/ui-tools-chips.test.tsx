import { renderToString } from 'react-dom/server'
import { describe, expect, test , vi } from 'vitest'
import { TasksPage } from '../src/tasks/TasksPage.tsx'
import { memoryStore } from '../src/tasks/folds.ts'
import { loadTasks, loadViews } from '../src/tasks/load.ts'
import { lanesOf } from '../src/tasks/model.ts'
import type { TasksState } from '../src/tasks/useTasks.ts'
import { NO_FILTERS, celOf, summaryOf } from '../src/filters/model.ts'
import { answerToolCall, corpusOf, createUiStore } from '../src/ui/index.ts'
import { filtersWorld, onePlanSource } from './support/tasks-world.ts'

vi.mock('../src/tasks/FilterEpicsPills.tsx', () => import('./support/open-pills.tsx'))

// A `set_view` call of an agent shows in the filter bar as chips, and the expression is the bar's own (ts-0202-ab;
// 0.11, Chips). The page here is the one of `filters-page.test.tsx`, drawn over the same scripted board.

const noop = () => {}
const OWNER = onePlanSource().owner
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

/** The agent's call applied to the board's own tasks, and the page drawn with the filter it left on the Tasks page. */
async function afterCall(name: string, args: unknown) {
  const world = filtersWorld()
  const all = await loadTasks(world.owner, 'b-alpha', null, null, null)
  const tasks = all.corpus.length > 0 ? all.corpus : all.tasks
  const store = createUiStore()
  store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(tasks) })
  const message = { method: 'tools/call', params: { name, arguments: args } }
  const reply = answerToolCall(store, { caller: 'external', message }, { tasks, at: '2026-11-15T10:00:00Z' })
  const { filter, groupBy, sort } = store.get().screen.tasks
  const views = await loadViews(world.owner, 'b-alpha')
  const data = await loadTasks(world.owner, 'b-alpha', null, null, celOf(filter))
  const tasksPage: TasksState = { ...IDLE, views, filters: filter, groupBy, sort, data }
  const html = renderToString(<TasksPage owner={OWNER} boardId="b-alpha" tasksPage={tasksPage} store={memoryStore()} />)
  return { reply, filter, html, data, tasksPage }
}

describe('a set_view call on the filter bar', () => {
  test('shows its epic and label as chips pressed, as if a person had chosen them', async () => {
    const { html, filter } = await afterCall('set_view', {
      surface: 'tasks',
      title: 'The Tasks page, perf',
      filter: { epic: ['plan:ep-001-aa'], label: ['perf'] },
    })
    expect(filter.labels).toEqual(['perf'])
    const chips = [...html.matchAll(/<button[^>]*aria-label="([^"]*), \d+ tasks?"[^>]*>/g)]
    const pressed = chips.filter((each) => each[0].includes('aria-pressed="true"')).map((each) => each[1])
    expect(pressed).toContain('perf')
  })

  test('shows a status as a "Status: ..." chip that takes itself away, and its CEL term', async () => {
    const { html, filter, reply } = await afterCall('set_view', {
      surface: 'tasks',
      title: 'In review',
      filter: { status: ['review', 'done'] },
    })
    expect(reply.isError).toBe(false)
    expect(html).toContain('aria-label="Status: review, done. Remove this filter"')
    expect(celOf(filter)).toBe('status in ["review", "done"]')
  })

  test('shows named tasks as an "Only these N tasks" chip and the key term', async () => {
    const { html, filter } = await afterCall('set_view', {
      surface: 'tasks',
      title: 'Two',
      filter: { ids: ['plan:ts-0001-aa', 'plan:ts-0002-bb'] },
    })
    expect(html).toContain('aria-label="Only these 2 tasks. Remove this filter"')
    expect(celOf(filter)).toBe('key in ["plan:ts-0001-aa", "plan:ts-0002-bb"]')
  })

  test('has the expression of the bar: the daemon is asked the same text as the chip says', async () => {
    const { filter, data } = await afterCall('set_view', {
      surface: 'tasks',
      title: 'Ready perf',
      filter: { status: ['ready'], label: ['perf'], text: 'parser' },
    })
    const expression = celOf(filter)
    expect(expression).toContain('status in ["ready"]')
    expect(expression).toContain('"perf" in labels')
    expect(data.filterProblem).toBeNull()
    expect(data.tasks.map((task) => task.key)).toEqual(['plan:ts-0001-aa'])
    expect(summaryOf(filter, data.collections).join(' ')).toContain('Status: ready')
  })

  test('counts the status and the named tasks as choices of the bar', async () => {
    const { html } = await afterCall('set_view', {
      surface: 'tasks',
      title: 'Both',
      filter: { status: ['ready'], ids: ['plan:ts-0001-aa'] },
    })
    expect(html).toContain('Status: ready')
    expect(html).toContain('Only these 1 task')
  })

  test('lays the columns out by the sort and the grouping the agent set', async () => {
    const { tasksPage, data } = await afterCall('set_view', {
      surface: 'tasks',
      title: 'By stage, newest first',
      sort: { by: 'id', dir: 'desc' },
      group_by: 'category',
    })
    expect(tasksPage.groupBy).toBe('category')
    const { mode, lanes } = lanesOf(data, tasksPage.groupBy, tasksPage.sort)
    expect(mode).toBe('category')
    const ready = lanes.find((lane) => lane.column.key === 'ready')
    const keys = (ready?.cards ?? []).map((card) => card.id)
    expect(keys.length).toBeGreaterThan(1)
    expect(keys).toEqual([...keys].sort().reverse())
  })
})
