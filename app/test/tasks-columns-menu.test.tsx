import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { ColumnsMenuBody } from '../src/tasks/ColumnsMenu.tsx'
import { TasksPage } from '../src/tasks/TasksPage.tsx'
import { memoryStore } from '../src/tasks/folds.ts'
import { writeLayout } from '../src/tasks/layout.ts'
import { loadTasks, loadViews } from '../src/tasks/load.ts'
import { GROUP_MODES, GROUP_WORDS, autoMode, chosenColumns } from '../src/tasks/model.ts'
import type { TasksState } from '../src/tasks/useTasks.ts'
import { NO_FILTERS } from '../src/filters/model.ts'
import { TasksWorld, columnsWorld } from './support/tasks-world.ts'

// The Columns menu (ts-0304-xv; mock round 16, note 102): the words, the menu's rows, and the view row's count line,
// drawn to text over the columns world. What a click does is in `browser/fake-columns.spec.ts`.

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

async function dataOf(view: string | null) {
  return loadTasks(columnsWorld().owner, 'b-alpha', view, null, null)
}

async function page(view: string | null, over: Partial<TasksState> = {}, store = memoryStore()) {
  const world = columnsWorld()
  const views = await loadViews(world.owner, 'b-alpha')
  const data = await loadTasks(world.owner, 'b-alpha', view, null, null)
  const tasksPage: TasksState = { ...IDLE, views, view, data, ...over }
  return renderToString(<TasksPage owner={OWNER} boardId="b-alpha" tasksPage={tasksPage} store={store} />)
}

const BUTTON = /<button[^>]*aria-haspopup="menu"[^>]*>(?:(?!<\/button>)[^])*<\/button>/
const button = (html: string) => html.match(BUTTON)?.[0]

const body = async (view: string | null, groupBy: string | null = null) =>
  renderToString(<ColumnsMenuBody data={(await dataOf(view))!} groupBy={groupBy} onPick={noop} />)

const ROW = /<button[^>]*role="menuitemradio"[^>]*aria-checked="(true|false)"[^>]*>((?:(?!<\/button>)[^])*)<\/button>/g
const rows = (html: string) =>
  [...html.matchAll(ROW)].map((each) => ({
    checked: each[1] === 'true',
    text: each[2]!.replace(/<[^>]*>/g, '|').replace(/\|+/g, '|'),
  }))

describe('the words of the five modes', () => {
  test('are kept in one place, in the order of the note', () => {
    expect(GROUP_MODES.map((mode) => [GROUP_WORDS[mode].word, GROUP_WORDS[mode].sub])).toEqual([
      ['Status', "the source's own states"],
      ['Stage of work', 'Backlog to Done'],
      ['Epic', 'one column for each epic'],
      ['Label', 'one column for each label'],
      ['Source', 'one column for each place tasks come from'],
    ])
  })

  test('Auto is status for one source and stage of work for more', async () => {
    expect(autoMode((await dataOf(null))!)).toBe('category')
    expect(autoMode((await dataOf('one-epic'))!)).toBe('status')
  })

  test('what is drawn as the choice: a mode the view can fill, else Auto', async () => {
    const all = (await dataOf(null))!
    expect(chosenColumns(all, 'label')).toBe('label')
    expect(chosenColumns(all, null)).toBe('auto')
    expect(chosenColumns(all, 'auto')).toBe('auto')
    expect(chosenColumns(all, 'colour')).toBe('auto')
    expect(chosenColumns((await dataOf('one-epic'))!, 'epic')).toBe('auto')
  })
})

describe('the Columns button on the view row', () => {
  test('reads "Columns: Auto: Stage of work" while Auto holds over more than one source', async () => {
    const found = button(await page(null))!
    expect(found).toContain('Columns: Auto: Stage of work')
    expect(found).toContain('aria-haspopup="menu"')
  })

  test('reads "Columns: Auto: Status" over one source', async () => {
    expect(button(await page('one-epic'))).toContain('Columns: Auto: Status')
  })

  test("reads the mode's word when a view or a pick says one the tasks can fill", async () => {
    expect(button(await page('by-label'))).toContain('Columns: Label')
    expect(button(await page('by-label', { groupBy: 'epic' }))).toContain('Columns: Epic')
  })

  test('says Auto when the mode asked for is one the tasks cannot fill', async () => {
    expect(button(await page('one-epic', { groupBy: 'source' }))).toContain('Columns: Auto: Status')
  })

  test('is not drawn for the run order or the graph', async () => {
    for (const layout of ['run-order', 'graph'] as const) {
      const store = memoryStore()
      writeLayout(store, 'b-alpha', null, layout)
      expect(await page(null, {}, store)).not.toContain('Columns: ')
    }
  })
})

describe('the Columns menu', () => {
  test('is a menu named Columns of radio items, the Auto row first', async () => {
    const html = await body(null)
    expect(html).toMatch(/role="menu"[^>]*aria-label="Columns"|aria-label="Columns"[^>]*role="menu"/)
    expect(rows(html).map((each) => each.text.split('|').filter(Boolean)[0])).toEqual([
      'Auto: Stage of work',
      'Status',
      'Stage of work',
      'Epic',
      'Label',
      'Source',
    ])
  })

  test('says why Auto is what it is, by the sources the view holds', async () => {
    expect(await body(null)).toContain('More than one source here, so stage of work')
    expect(await body('one-epic')).toContain('One source here, so its own states')
  })

  test('checks the row that is drawn: Auto, or the mode', async () => {
    const checked = (html: string) => rows(html).filter((each) => each.checked).map((each) => each.text)
    expect(checked(await body(null))).toHaveLength(1)
    expect(checked(await body(null))[0]).toContain('Auto: Stage of work')
    expect(checked(await body('by-label', 'label'))[0]).toContain('Label')
    // A saved mode that is not offered is drawn as Auto, so the Auto row is the checked one.
    expect(checked(await body('one-epic', 'epic'))[0]).toContain('Auto: Status')
  })

  test('lists only the modes the view can fill, and says which it left out', async () => {
    const html = await body('one-epic')
    expect(rows(html).map((each) => each.text.split('|').filter(Boolean)[0])).toEqual([
      'Auto: Status',
      'Status',
      'Stage of work',
      'Label',
    ])
    expect(html).toContain('Save as a view keeps this choice.')
    expect(html).toContain('Not offered here, since it would be one column: epic, source.')
  })

  test('has no line of what it left out when it left nothing out', async () => {
    const html = await body('by-label')
    expect(html).toContain('Save as a view keeps this choice.')
    expect(html).not.toContain('Not offered here')
  })
})

describe('the count on the view row', () => {
  test('says how many cards are shown twice, by labels, and only then', async () => {
    expect(await page('by-label')).toContain('7 tasks · 2 shown twice')
  })

  test('has no such words by epic, by source, or by status', async () => {
    for (const view of ['by-epic', 'by-source', null]) expect(await page(view)).not.toContain('shown twice')
  })
})
