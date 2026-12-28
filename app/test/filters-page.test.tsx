import { renderToString } from 'react-dom/server'
import { describe, expect, test , vi } from 'vitest'
import { TasksPage } from '../src/tasks/TasksPage.tsx'
import { memoryStore } from '../src/tasks/folds.ts'
import { loadTasks, loadViews } from '../src/tasks/load.ts'
import type { TasksState } from '../src/tasks/useTasks.ts'
import { ViewPickerBody } from '../src/tasks/ViewPicker.tsx'
import { setBarFolded } from '../src/filters/fold.ts'
import { SaveViewBody } from '../src/filters/FilterBar.tsx'
import { type Filters, NO_FILTERS, celOf, saveFromOf, saveOf } from '../src/filters/model.ts'
import type { ViewEntry } from '../src/tasks/types.ts'
import type { ViewInput } from '../src/owner/generated.ts'
import { type TasksWorld, filtersWorld, manyEpicsWorld, onePlanSource, view } from './support/tasks-world.ts'

vi.mock('../src/tasks/FilterEpicsPills.tsx', () => import('./support/open-pills.tsx'))

// The filter bar drawn to text over the scripted worlds (ts-0190-tz). What a click, a key and a reload do is in
// `browser/fake-filters.spec.ts`.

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

interface Over {
  view?: string | null
  filters?: Filters
  /** What the Columns menu says, as `field.groupBy` holds it. */
  groupBy?: string | null
  store?: ReturnType<typeof memoryStore>
}

async function page(world: TasksWorld, over: Over = {}) {
  const view = over.view ?? null
  const filters = over.filters ?? NO_FILTERS
  const views = await loadViews(world.owner, 'b-alpha')
  const data = await loadTasks(world.owner, 'b-alpha', view, null, celOf(filters))
  const tasksPage: TasksState = { ...IDLE, views, view, filters, data, groupBy: over.groupBy ?? null }
  return renderToString(<TasksPage owner={OWNER} boardId="b-alpha" tasksPage={tasksPage} store={over.store ?? memoryStore()} />)
}

describe('the filter bar', () => {
  test('is a region of its own, with its header open', async () => {
    const html = await page(filtersWorld())
    expect(html).toContain('aria-label="Filters"')
    expect(html).toMatch(/aria-expanded="true"[^>]*>(?:(?!<\/button>)[^])*Filters/)
  })

  test('has a chip for each of the six categories, each saying its count in words', async () => {
    const html = await page(filtersWorld())
    for (const [word, count] of [
      ['Backlog', 1],
      ['Ready', 3],
      ['Active', 1],
      ['In review', 1],
      ['Done', 1],
      ['Dropped', 0],
    ] as const) {
      expect(html).toContain(`aria-label="${word}, ${count} task${count === 1 ? '' : 's'}"`)
    }
  })

  test('marks a chip that is chosen as pressed, and no other', async () => {
    const html = await page(filtersWorld(), { filters: { ...NO_FILTERS, categories: ['ready'] } })
    const chips = [...html.matchAll(/<button[^>]*aria-label="([^"]*), \d+ tasks?"[^>]*>/g)]
    const pressed = chips.filter((each) => each[0].includes('aria-pressed="true"')).map((each) => each[1])
    expect(chips.length).toBeGreaterThan(6)
    expect(pressed).toEqual(['Ready'])
  })

  test('has a Comes from group when the tasks come from two sources, and not when from one', async () => {
    expect(await page(filtersWorld())).toContain('aria-label="Comes from"')
    expect(await page(onePlanSource())).not.toContain('aria-label="Comes from"')
  })

  test('has a Labels group when a task carries a label, and not when none does', async () => {
    const html = await page(filtersWorld())
    expect(html).toContain('aria-label="Labels"')
    expect(html).toContain('aria-label="perf, 2 tasks"')
    expect(html).toContain('aria-label="ux, 1 task"')
    expect(await page(onePlanSource())).not.toContain('aria-label="Labels"')
  })

  test('has the Epic box when the tasks are in two epics or more, saying Any, or the epic by its title', async () => {
    expect(await page(filtersWorld())).toContain('aria-label="Epic: Any"')
    const chosen = await page(filtersWorld(), { filters: { ...NO_FILTERS, epics: ['plan:ep-002-bb'] } })
    expect(chosen).toContain('aria-label="Epic: The drawer"')
    expect(await page(onePlanSource())).not.toContain('aria-label="Epic')
  })

  test('has the search box, named, and the expression under Advanced', async () => {
    const html = await page(filtersWorld(), { filters: { ...NO_FILTERS, categories: ['ready'], text: 'parse' } })
    expect(html).toContain('placeholder="Search by name or id"')
    expect(html).toContain('Search tasks')
    expect(html).toContain('Advanced: this view as an expression')
    expect(html).toContain('category in [&quot;ready&quot;]')
  })

  test('says "Showing X of Y" only when a choice is made, over the view and not the board', async () => {
    expect(await page(filtersWorld())).not.toContain('Showing')
    const html = await page(filtersWorld(), { view: 'open-work', filters: { ...NO_FILTERS, categories: ['active'] } })
    expect(html).toContain('Showing 1 of 6 tasks')
  })

  test('counts a view before the choices, so the chips of the view are what it holds', async () => {
    const html = await page(filtersWorld(), { view: 'open-work', filters: { ...NO_FILTERS, categories: ['active'] } })
    expect(html).toContain('aria-label="Ready, 3 tasks"')
    expect(html).toContain('aria-label="Done, 0 tasks"')
  })

  test('says why a filter was refused', async () => {
    const world = filtersWorld()
    world.refuseFilter = 'the expression is too long'
    const html = await page(world, { filters: { ...NO_FILTERS, text: 'x' } })
    expect(html).toContain('The filter could not be applied: ')
    expect(html).toContain('the expression is too long')
  })
})

describe('the heading', () => {
  const heading = (html: string) => /<h1[^>]*>([^<]*)<\/h1>/.exec(html)?.[1]

  test('is the name of the view with the count of the chips on top of it', async () => {
    const two = { ...NO_FILTERS, categories: ['active' as const], labels: ['perf'] }
    expect(heading(await page(filtersWorld(), { view: 'open-work', filters: two }))).toBe('open-work + 2 filters')
    const one = { ...NO_FILTERS, categories: ['active' as const] }
    expect(heading(await page(filtersWorld(), { view: 'open-work', filters: one }))).toBe('open-work + 1 filter')
  })

  test('is the name alone with no chips on the view, and All tasks over the whole board, chips or none', async () => {
    expect(heading(await page(filtersWorld(), { view: 'open-work' }))).toBe('open-work')
    expect(heading(await page(filtersWorld()))).toBe('All tasks')
    const chips = { ...NO_FILTERS, categories: ['active' as const] }
    expect(heading(await page(filtersWorld(), { filters: chips }))).toBe('All tasks')
  })
})

describe('the folded bar', () => {
  test('is the header and a line of words, with no chips', async () => {
    const store = memoryStore()
    setBarFolded(store, 'b-alpha', true)
    const html = await page(filtersWorld(), { store })
    expect(html).toMatch(/aria-expanded="false"/)
    expect(html).toContain('No filters · 7 tasks')
    expect(html).not.toContain('Ready, 3 tasks')
    expect(html).not.toContain('Search by name or id')
  })

  test('says what is chosen and how much it shows, and has Clear filters', async () => {
    const store = memoryStore()
    setBarFolded(store, 'b-alpha', true)
    const filters = { ...NO_FILTERS, categories: ['ready' as const], epics: ['plan:ep-001-aa'] }
    const html = await page(filtersWorld(), { store, filters })
    expect(html).toContain('Epic: The Tasks page · Where it stands: Ready · showing 2 of 7 tasks')
    expect(html).toContain('Clear filters')
  })

  test('is kept for the board it was folded on, and no other', async () => {
    const store = memoryStore()
    setBarFolded(store, 'b-gamma', true)
    expect(await page(filtersWorld(), { store })).toContain('aria-expanded="true"')
  })
})

describe('Save as a view', () => {
  test('is off with no choice made', async () => {
    expect(await page(filtersWorld())).toMatch(/<button[^>]*disabled=""[^>]*>Save as a view…/)
  })

  test('is on over the whole board, and over every kind of view', async () => {
    const filters = { ...NO_FILTERS, categories: ['ready' as const] }
    const off = /<button[^>]*disabled=""[^>]*>Save as a view…/
    expect(await page(filtersWorld(), { filters })).not.toMatch(off)
    for (const name of ['open-work', 'ready', 'picked', 'drawer-run']) {
      const html = await page(filtersWorld(), { view: name, filters })
      expect(html).not.toMatch(off)
      expect(html).not.toContain('Save is off')
    }
  })
})

describe('Save as a view with a Columns pick and no filter (ts-0314-ez)', () => {
  const off = /<button[^>]*disabled=""[^>]*>Save as a view…/

  test('is on over the whole board, and over a view, when the pick is a mode', async () => {
    expect(await page(filtersWorld(), { groupBy: 'label' })).not.toMatch(off)
    expect(await page(filtersWorld(), { view: 'open-work', groupBy: 'epic' })).not.toMatch(off)
  })

  test('is on for Auto over a view that names a mode, and off for no pick or the view\'s own mode', async () => {
    expect(await page(filtersWorld(), { view: 'mine', groupBy: 'auto' })).not.toMatch(off)
    expect(await page(filtersWorld(), { view: 'mine' })).toMatch(off)
    expect(await page(filtersWorld(), { view: 'mine', groupBy: 'category' })).toMatch(off)
    expect(await page(filtersWorld(), { view: 'open-work', groupBy: 'auto' })).toMatch(off)
  })

  test('says the columns and the rules, and has no filter step, in the dialog', () => {
    const entry = view('open-work', { type: 'repo' }, { where: 'true' })
    const html = renderToString(<SaveViewBody from={saveFromOf(entry, NO_FILTERS)} replacing={null} columns="epic" />)
    expect(html).toContain('where: &#x27;true&#x27;')
    expect(html).toContain('layout.groupBy: epic')
    expect(html).toContain('Its rules pick the tasks first.')
    expect(html).not.toContain('Then your filter')
  })
})

describe('the Save dialog', () => {
  const filters = { ...NO_FILTERS, labels: ['perf'] }
  const body = (entry: ViewEntry | undefined, replacing: string | null = null) =>
    renderToString(<SaveViewBody from={saveFromOf(entry, filters)} replacing={replacing} />)

  test('over the whole board is the one line, and no steps', () => {
    const html = body(undefined)
    expect(html).toContain('The view is kept for you.')
    expect(html).not.toContain('Its rules')
    expect(html).not.toContain('<ol')
  })

  test('over a view with rules says where it starts, its rules copied in, and then the filter', () => {
    const entry = view('open-work', { type: 'repo' }, { where: 'category in ["ready"]', exclude: ['plan:ts-0009-ii'] })
    const html = body(entry)
    expect(html).toContain("It starts from this board&#x27;s view open-work. Its rules pick the tasks first; then")
    expect(html).toContain('your filter keeps the ones it matches.')
    expect(html).toContain('Its rules</b>, copied in')
    expect(html).toContain('where: &#x27;category in [&quot;ready&quot;]&#x27;\nexclude: [plan:ts-0009-ii]')
    expect(html).toContain('Then your filter')
    expect(html).toContain('filter: &#x27;&quot;perf&quot; in labels&#x27;')
    expect(html).toContain('The view is kept for you. A later change to open-work does not change it.')
  })

  test("over a pack's view names the pack and the view's title, and the rules show the closure", () => {
    const closure = { goal: 'plan:ep-001-aa', follow: 'depends_on' as const }
    const entry = view('collide/plan/run', { type: 'pack', pack: 'collide/plan' }, { closure })
    const html = body(entry)
    expect(html).toContain('the plan pack&#x27;s view Run.')
    expect(html).toContain('closure: { goal: plan:ep-001-aa, follow: depends_on }')
    expect(html).toContain('A later change to Run does not change it.')
  })

  test('says the columns are kept with the view, by the line the file will have, when a mode is chosen', () => {
    const html = renderToString(<SaveViewBody from={null} replacing={null} columns="label" />)
    expect(html).toContain('The columns are kept with it: ')
    expect(html).toContain('layout.groupBy: label')
    const from = saveFromOf(view('open-work', { type: 'repo' }), filters)
    const over = renderToString(<SaveViewBody from={from} replacing={null} columns="epic" />)
    expect(over).toContain('layout.groupBy: epic')
  })

  test('has no line of the columns for Auto, or when none is kept', () => {
    expect(renderToString(<SaveViewBody from={null} replacing={null} columns={null} />)).not.toContain('layout.groupBy')
    expect(renderToString(<SaveViewBody from={null} replacing={null} />)).not.toContain('The columns are kept')
  })

  test("over a view of the person's own says it is theirs", () => {
    expect(body(view('mine', { type: 'personal' }, { where: 'true' }))).toContain('It starts from your view mine.')
  })

  test("over a built-in view shows `over` and says the rule is Collide's own", () => {
    const html = body(view('ready', { type: 'builtin' }))
    expect(html).toContain('It starts from Collide&#x27;s own view ready. Its rule is Collide&#x27;s own')
    expect(html).toContain('over: ready')
    expect(html).toContain('Then your filter')
    expect(html).not.toContain('where: ')
    expect(html).not.toContain('does not change it')
  })

  test('over a view with a filter of its own shows both, the view\'s first', () => {
    const html = body(view('cut', { type: 'personal' }, { where: 'true', filter: 'key != "plan:ts-0002-bb"' }))
    expect(html).toContain(
      'filter: &#x27;(key != &quot;plan:ts-0002-bb&quot;)\n  &amp;&amp; &quot;perf&quot; in labels&#x27;',
    )
  })

  test('over the name of one of the person\'s own views says it would replace it', () => {
    expect(body(undefined, 'mine')).toContain('mine is already your view. Replace it with what the board shows now.')
    expect(body(view('open-work', { type: 'repo' }, { where: 'true' }), 'mine')).toContain(
      'mine is already your view. Replace it with what the board shows now. A later change to open-work',
    )
  })

  test('is sent through `ViewInput`: what a built-in, a walk and a list of tasks write is accepted', async () => {
    const world = filtersWorld()
    const views = await loadViews(world.owner, 'b-alpha')
    const named = (name: string) => views.find((each) => each.view.name === name)
    const bases = ['ready', 'drawer-run', 'picked'].map((name) => saveOf(named(name), filters, `${name} perf`))
    for (const made of bases) {
      expect(made).toHaveProperty('view')
      const input: ViewInput = (made as { view: ViewInput }).view
      await world.owner.rpc('task.save_view', { board: 'b-alpha', view: input, target: 'personal' })
    }
    expect(world.views.filter((each) => each.source.type === 'personal').map((each) => each.view.name)).toEqual([
      'mine',
      'ready perf',
      'drawer-run perf',
      'picked perf',
    ])
  })
})

describe('the Epic box over many epics', () => {
  test('says Any, and has no more than the box itself drawn until it is opened', async () => {
    const html = await page(manyEpicsWorld())
    expect(html).toContain('aria-label="Epic: Any"')
    // The strip has a find box of its own, named otherwise (`epics-page.test.tsx`); the box's is drawn when it opens.
    expect(html).not.toContain('id="epic-find"')
    expect(html).not.toContain('Epics to show')
  })

  test('says how many are chosen', async () => {
    const epics = ['plan:ep-001-aa', 'plan:ep-002-aa', 'plan:ep-003-aa']
    expect(await page(manyEpicsWorld(), { filters: { ...NO_FILTERS, epics } })).toContain('aria-label="Epic: 3 epics"')
  })
})

describe('Share with team in the picker', () => {
  const views = [
    view('ready', { type: 'builtin' }),
    view('mine', { type: 'personal' }, { where: 'true' }),
    view('team', { type: 'repo' }),
  ]
  const draw = (shared: boolean) =>
    renderToString(
      <ViewPickerBody
        boardName="alpha"
        views={views}
        view={null}
        onChoose={noop}
        shared={shared}
        onShare={() => Promise.resolve('')}
      />,
    )

  test('is on the row of a personal view once the line has a Collide folder, and on no other row', () => {
    const html = draw(true)
    expect(html.match(/>Share with team</g)).toHaveLength(1)
    expect(html).toContain('aria-label="Share mine with team"')
    expect(html).not.toContain('Share ready with team')
    expect(html).not.toContain('Share team with team')
  })

  test('is not there while the line has no Collide folder', () => {
    expect(draw(false)).not.toContain('Share with team')
  })

  test('is gone from a personal view once the repo has the same view, which is then one row', () => {
    const same = [...views, view('mine', { type: 'repo' }, { where: 'true' })]
    const html = renderToString(
      <ViewPickerBody
        boardName="alpha"
        views={same}
        view={null}
        onChoose={noop}
        shared
        onShare={() => Promise.resolve('')}
      />,
    )
    expect(html).not.toContain('Share with team')
    expect(html.match(/in this repo/g)).toHaveLength(2)
  })
})
