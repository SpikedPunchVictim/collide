import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { TasksPage } from '../src/tasks/TasksPage.tsx'
import { memoryStore } from '../src/tasks/folds.ts'
import { loadTasks, loadViews } from '../src/tasks/load.ts'
import type { TasksState } from '../src/tasks/useTasks.ts'
import { NO_FILTERS } from '../src/filters/model.ts'
import { TasksWorld, columnsWorld } from './support/tasks-world.ts'

// The Tasks page's columns by epic, label or source, drawn to text over the columns world (ts-0303-hd; mock note 102).
// What a click on a copy does is in `browser/fake-columns.spec.ts`.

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

async function page(view: string | null, over: Partial<TasksState> = {}, filter: string | null = null) {
  const world = columnsWorld()
  const views = await loadViews(world.owner, 'b-alpha')
  const data = await loadTasks(world.owner, 'b-alpha', view, null, filter)
  const tasksPage: TasksState = { ...IDLE, views, view, data, ...over }
  return renderToString(<TasksPage owner={OWNER} boardId="b-alpha" tasksPage={tasksPage} store={memoryStore()} />)
}

const labels = (html: string) =>
  [...html.matchAll(/<section[^>]*data-column[^>]*aria-label="([^"]*)"/g)].map((each) => each[1])
const card = (html: string, title: string) =>
  html.match(new RegExp(`<button[^>]*data-card[^>]*>(?:(?!</button>)[^])*${title}[^]*?</button>`, 'g'))

describe('the Tasks page by epic, label or source', () => {
  test('a saved view that groups by epic draws a column for each epic, then No epic, with a sub line', async () => {
    const html = await page('by-epic')
    expect(labels(html)).toEqual(['The drawer', 'The Tasks page', 'No epic'])
    for (const sub of ['0 of 2 done', '1 of 3 done', 'in no epic']) expect(html).toContain(sub)
  })

  test('a saved view that groups by label draws the labels sorted, then No label', async () => {
    const html = await page('by-label')
    expect(labels(html)).toEqual(['a11y', 'perf', 'ux', 'No label'])
    expect(html).toContain('carry no label')
  })

  test('a saved view that groups by source names each source as the board does', async () => {
    const html = await page('by-source')
    expect(labels(html)).toEqual(['plan', 'eight'])
    expect(html).toContain('4 open')
  })

  test('the grouping the agent set wins over the one the view saved', async () => {
    const html = await page('by-epic', { groupBy: 'label' })
    expect(labels(html)).toEqual(['a11y', 'perf', 'ux', 'No label'])
  })

  test('a saved view that names a mode its tasks cannot fill is drawn as Auto, with no message', async () => {
    const html = await page('one-epic')
    expect(labels(html)).toEqual(['Ready', 'Active', 'Review'])
    expect(html).not.toMatch(/not drawn|cannot|could not/)
  })

  test('a column the filter bar empties stays, and says Nothing here', async () => {
    const html = await page('by-epic', {}, '"a11y" in labels')
    expect(labels(html)).toEqual(['The drawer', 'The Tasks page', 'No epic'])
    expect(html.match(/Nothing here/g)).toHaveLength(2)
    expect(html).toContain('Parse the old notes')
  })

  test('a card shows its own status, coloured by its stage, in these columns', async () => {
    const html = await page('by-epic')
    const found = card(html, 'Build the Tasks page')!
    expect(found).toHaveLength(1)
    expect(found[0]).toMatch(/data-tone="info"[^>]*>(?:<span class="[^"]*bg-c-active[^"]*"><\/span>)active</)
  })

  test('a task with two labels is drawn in both columns, the copy dashed and the home not', async () => {
    const html = await page('by-label')
    const both = card(html, 'Design the board')!
    expect(both).toHaveLength(2)
    const [home, copy] = both as [string, string]
    expect(home).toContain('Also: ux')
    expect(home).not.toContain('data-copy')
    expect(home).not.toContain('border-dashed')
    expect(copy).toContain('Also under perf')
    expect(copy).toContain('data-copy="true"')
    expect(copy).toContain('border-dashed')
  })

  test('both copies are the one card: they share the id a selection is made by', async () => {
    const html = await page('by-label')
    const both = card(html, 'Design the board')!
    expect(both.map((each) => each.match(/data-card="([^"]*)"/)![1])).toEqual(['plan:ts-0002-bb|', 'plan:ts-0002-bb|'])
  })

  test('a task with one label has neither chip', async () => {
    const html = await page('by-label')
    const [only] = card(html, 'Write the parser')!
    expect(only).not.toContain('Also')
  })
})
