import { describe, expect, test } from 'vitest'
import { sortedTasks } from '../src/tasks/model.ts'
import { NO_FILTERS, celOf, filterCount, isFiltering, summaryOf } from '../src/filters/model.ts'
import { createUiStore } from '../src/ui/index.ts'
import { task } from './support/tasks-world.ts'

// The parts of the filter bar and the Tasks page that an agent's `set_view` writes (ts-0202-ab): a status and the named
// tasks as choices with a CEL term each, a sort of the cards, and the Tasks page's scope in the UI state.

describe('the status and the named tasks, as choices of the bar', () => {
  test('write their CEL terms, after the epic and before the search, and count as choices', () => {
    const statuses = ['ready', 'in_review']
    const filters = { ...NO_FILTERS, epics: ['plan:ep-001-aa'], statuses, ids: ['plan:ts-0001-aa'] }
    expect(celOf(filters)).toBe(
      '"plan:ep-001-aa" in collections\n  && status in ["ready", "in_review"]\n  && key in ["plan:ts-0001-aa"]',
    )
    expect(filterCount(filters)).toBe(4)
    expect(isFiltering({ ...NO_FILTERS, statuses: ['ready'] })).toBe(true)
  })

  test('say what they keep in the folded bar', () => {
    const lines = summaryOf({ ...NO_FILTERS, statuses: ['ready', 'in review'], ids: ['a', 'b', 'c'] }, [])
    expect(lines).toEqual(['Status: ready, in review', 'Only these 3 tasks'])
  })

  test('are empty in no filters, which write no expression', () => {
    expect(celOf(NO_FILTERS)).toBeNull()
    expect(filterCount(NO_FILTERS)).toBe(0)
  })
})

describe('the sort of the cards', () => {
  const tasks = [
    task('plan:ts-0010-aa', 'Beta', 'ready', 'ready', { labels: ['b'] }),
    task('plan:ts-0002-bb', 'alpha', 'active', 'active', { labels: ['a'] }),
    task('plan:ts-0001-cc', 'Gamma', 'ready', 'ready', { labels: ['a'] }),
  ]
  const keys = (sorted: readonly { key: string }[]) => sorted.map((each) => each.key.slice(8, 12))

  test('by id puts numbers in their order, ts-2 before ts-10', () => {
    expect(keys(sortedTasks(tasks, { by: 'id', dir: 'asc' }))).toEqual(['0001', '0002', '0010'])
    expect(keys(sortedTasks(tasks, { by: 'id', dir: 'desc' }))).toEqual(['0010', '0002', '0001'])
  })

  test('by title ignores case, and by status groups the same status together', () => {
    expect(keys(sortedTasks(tasks, { by: 'title', dir: 'asc' }))).toEqual(['0002', '0010', '0001'])
    expect(keys(sortedTasks(tasks, { by: 'status', dir: 'asc' }))).toEqual(['0002', '0010', '0001'])
  })

  test('keeps the listed order of tasks that compare equal', () => {
    expect(keys(sortedTasks(tasks, { by: 'labels', dir: 'asc' }))).toEqual(['0002', '0001', '0010'])
  })

  test('leaves the order alone for no sort or a key the Tasks page does not sort on, and the list as it was', () => {
    expect(sortedTasks(tasks, null)).toBe(tasks)
    expect(sortedTasks(tasks, { by: 'spend', dir: 'asc' })).toBe(tasks)
    expect(keys(tasks)).toEqual(['0010', '0002', '0001'])
  })
})

describe('the Tasks scope in the UI state', () => {
  const filter = { ...NO_FILTERS, labels: ['perf'] }

  test('starts the filter, sort and grouping again when the board or view changes', () => {
    const store = createUiStore()
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b\nnull' })
    store.dispatch({ type: 'user/filter_set', surface: 'tasks', filter })
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b\nready' })
    expect(store.get().screen.tasks).toEqual({ filter: NO_FILTERS, sort: null, groupBy: null })
    expect(store.get().tasksScope).toBe('b\nready')
  })

  test('leaves the state as it was when the scope is the same', () => {
    const store = createUiStore()
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b\nnull' })
    store.dispatch({ type: 'user/filter_set', surface: 'tasks', filter })
    const before = store.get()
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b\nnull' })
    expect(store.get()).toBe(before)
  })

  test('ends the Undo of a change made in the scope it leaves', () => {
    const store = createUiStore()
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b\nnull' })
    store.dispatch({ type: 'user/corpus_loaded', corpus: { ...store.get().corpus, tasks: ['plan:ts-0001-aa'] } })
    store.dispatch({
      type: 'agent/highlight',
      source: { kind: 'external' },
      at: '2026-11-15T10:00:00Z',
      input: { surface: 'tasks', ids: ['plan:ts-0001-aa'] },
    })
    expect(store.get().undo).not.toBeNull()
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b\nready' })
    expect(store.get().undo).toBeNull()
  })

  test('tells the listeners of a change only when the state changed', () => {
    const store = createUiStore()
    let heard = 0
    const stop = store.subscribe(() => (heard += 1))
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b\nnull' })
    store.dispatch({ type: 'user/tasks_scoped', scope: 'b\nnull' })
    expect(heard).toBe(1)
    stop()
    store.dispatch({ type: 'user/tasks_scoped', scope: 'c\nnull' })
    expect(heard).toBe(1)
  })
})
