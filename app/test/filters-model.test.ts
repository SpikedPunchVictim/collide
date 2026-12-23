import { describe, expect, test } from 'vitest'
import * as model from '../src/filters/model.ts'
import {
  type Filters,
  NO_FILTERS,
  canSaveOf,
  celOf,
  defaultNameOf,
  epicWords,
  filterCount,
  groupsOf,
  headingOf,
  isFiltering,
  keptColumnsOf,
  saveBoxOf,
  saveFromOf,
  saveOf,
  showingWords,
  summaryOf,
  taskCountWords,
  toggle,
} from '../src/filters/model.ts'
import { readBarFolded, setBarFolded } from '../src/filters/fold.ts'
import { memoryStore } from '../src/tasks/folds.ts'
import { rowsOf } from '../src/tasks/ViewPicker.tsx'
import { task, view } from './support/tasks-world.ts'

// The filter bar's rules, with no page (ts-0190-tz; Stage 6a, Filter bar; 0.11, Filter bar to view): the CEL each
// set of choices writes, what a search text may hold, which groups show and with what counts, what a saved view is
// made of, and which rows the picker lists.

const on = (over: Partial<Filters>): Filters => ({ ...NO_FILTERS, ...over })

/** What joins the terms of an expression: a line each. */
const AND = '\n  && '

describe('the expression the chips write', () => {
  test('is nothing when no choice is made', () => {
    expect(isFiltering(NO_FILTERS)).toBe(false)
    expect(celOf(NO_FILTERS)).toBeNull()
  })

  test('is one term for a group with one choice, and the choices of a group are or-ed', () => {
    expect(celOf(on({ categories: ['ready'] }))).toBe('category in ["ready"]')
    expect(celOf(on({ categories: ['ready', 'active'] }))).toBe('category in ["ready", "active"]')
    expect(celOf(on({ sources: ['plan', 'eight'] }))).toBe('source in ["plan", "eight"]')
    expect(celOf(on({ epics: ['plan:ep-001-aa'] }))).toBe('"plan:ep-001-aa" in collections')
    expect(celOf(on({ epics: ['plan:ep-001-aa', 'plan:ep-002-bb'] }))).toBe(
      '("plan:ep-001-aa" in collections || "plan:ep-002-bb" in collections)',
    )
    expect(celOf(on({ labels: ['perf'] }))).toBe('"perf" in labels')
    expect(celOf(on({ labels: ['perf', 'ux'] }))).toBe('("perf" in labels || "ux" in labels)')
  })

  test('and-s the groups, one to a line, in the order of the bar', () => {
    const filters = on({ epics: ['plan:ep-001-aa'], categories: ['active'], sources: ['plan'], labels: ['perf'] })
    expect(celOf(filters)).toBe(
      [
        '"plan:ep-001-aa" in collections',
        'category in ["active"]',
        'source in ["plan"]',
        '"perf" in labels',
      ].join('\n  && '),
    )
  })

  test("puts the view's own `where` first, in brackets, when one is given", () => {
    expect(celOf(on({ categories: ['ready'] }), "status == 'todo' || status == 'doing'")).toBe(
      ['(status == \'todo\' || status == \'doing\')', 'category in ["ready"]'].join('\n  && '),
    )
    expect(celOf(NO_FILTERS, "status == 'todo'")).toBe("(status == 'todo')")
  })

  test('searches the title and the key, in any case', () => {
    expect(celOf(on({ text: 'Parser' }))).toBe('(title.matches("(?i)Parser") || key.matches("(?i)Parser"))')
  })

  test('takes the white space off a search, and a search of only white space is no choice', () => {
    expect(celOf(on({ text: '  parser ' }))).toBe(celOf(on({ text: 'parser' })))
    expect(isFiltering(on({ text: '   ' }))).toBe(false)
    expect(celOf(on({ text: '   ' }))).toBeNull()
  })

  test('keeps a search text with a quote or a backslash in one string', () => {
    expect(celOf(on({ text: 'say "hi"' }))).toBe(
      '(title.matches("(?i)say \\"hi\\"") || key.matches("(?i)say \\"hi\\""))',
    )
    expect(celOf(on({ text: 'a\\b' }))).toBe('(title.matches("(?i)a\\\\\\\\b") || key.matches("(?i)a\\\\\\\\b"))')
  })

  test('keeps a search text with a pattern in it a plain text', () => {
    // `.` and `(` would be a pattern in a regex: the bar escapes them, so they are the characters typed.
    expect(celOf(on({ text: 'v1.2 (beta)' }))).toContain('(?i)v1\\\\.2 \\\\(beta\\\\)')
  })

  test('quotes a label or an epic that holds a quote', () => {
    expect(celOf(on({ labels: ['the "big" one'] }))).toBe('"the \\"big\\" one" in labels')
  })
})

describe('what the choices are made with', () => {
  test('toggles a value in and out of a group, keeping the order they were chosen in', () => {
    expect(toggle(['a'], 'b')).toEqual(['a', 'b'])
    expect(toggle(['a', 'b'], 'a')).toEqual(['b'])
    expect(toggle([], 'a')).toEqual(['a'])
  })
})

const EPIC_A = 'plan:ep-001-aa'
const EPIC_B = 'plan:ep-002-bb'
const COLLECTIONS = [
  { id: EPIC_A, title: 'The Tasks page', groups: [] },
  { id: EPIC_B, title: 'The drawer', groups: [] },
  { id: 'plan:ep-003-cc', title: 'Nothing in it', groups: [] },
]

const TASKS = [
  task('plan:ts-0001-aa', 'One', 'ready', 'ready', { collections: [EPIC_A], labels: ['perf'] }),
  task('plan:ts-0002-bb', 'Two', 'active', 'active', { collections: [EPIC_A], labels: ['perf', 'ux'] }),
  task('plan:ts-0003-cc', 'Three', 'active', 'active', { collections: [EPIC_B] }),
  task('eight:4', 'Four', 'done', 'done'),
]

describe('which groups show, and their counts', () => {
  test('counts the tasks of each category, all six, even where there are none', () => {
    const { categories } = groupsOf(TASKS, COLLECTIONS)
    expect(categories.map((each) => [each.id, each.count])).toEqual([
      ['backlog', 0],
      ['ready', 1],
      ['active', 2],
      ['review', 0],
      ['done', 1],
      ['dropped', 0],
    ])
    expect(categories.map((each) => each.word)).toEqual([
      'Backlog',
      'Ready',
      'Active',
      'In review',
      'Done',
      'Dropped',
    ])
  })

  test('lists the epics the tasks are in, with their titles and counts, and leaves out an epic with no task', () => {
    const { epics } = groupsOf(TASKS, COLLECTIONS)
    expect(epics).toEqual([
      { id: EPIC_A, title: 'The Tasks page', count: 2 },
      { id: EPIC_B, title: 'The drawer', count: 1 },
    ])
  })

  test('has no epics to choose between when the tasks are in one epic or none', () => {
    expect(groupsOf(TASKS.slice(0, 2), COLLECTIONS).epics).toEqual([])
    expect(groupsOf(TASKS.slice(3), COLLECTIONS).epics).toEqual([])
  })

  test('lists the sources when there is more than one, with counts', () => {
    expect(groupsOf(TASKS, COLLECTIONS).sources).toEqual([
      { name: 'plan', count: 3 },
      { name: 'eight', count: 1 },
    ])
    expect(groupsOf(TASKS.slice(0, 3), COLLECTIONS).sources).toEqual([])
  })

  test('lists the labels the tasks carry, with counts, and none when no task carries one', () => {
    expect(groupsOf(TASKS, COLLECTIONS).labels).toEqual([
      { label: 'perf', count: 2 },
      { label: 'ux', count: 1 },
    ])
    expect(groupsOf(TASKS.slice(2), COLLECTIONS).labels).toEqual([])
  })

  test('counts the tasks the view holds, whatever the other choices are', () => {
    // The counts are made over the view's tasks and not over what the bar shows, so a count never shrinks as you click.
    const all = groupsOf(TASKS, COLLECTIONS)
    expect(all.categories.find((each) => each.id === 'active')?.count).toBe(2)
  })
})

describe('the words of the Epic box and of the folded bar', () => {
  test('say Any, the epic chosen by its title, or how many', () => {
    expect(epicWords(NO_FILTERS, COLLECTIONS)).toBe('Any')
    expect(epicWords(on({ epics: [EPIC_A] }), COLLECTIONS)).toBe('The Tasks page')
    expect(epicWords(on({ epics: [EPIC_A, EPIC_B] }), COLLECTIONS)).toBe('2 epics')
    expect(epicWords(on({ epics: ['plan:ep-gone'] }), COLLECTIONS)).toBe('plan:ep-gone')
  })

  test('name each group in force, in plain words', () => {
    const filters = on({
      epics: [EPIC_A],
      categories: ['ready', 'active'],
      sources: ['plan'],
      labels: ['perf'],
      text: 'parser',
    })
    expect(summaryOf(filters, COLLECTIONS)).toEqual([
      'Epic: The Tasks page',
      'Where it stands: Ready, Active',
      'Comes from: plan',
      'Labels: perf',
      'Search: "parser"',
    ])
    expect(summaryOf(NO_FILTERS, COLLECTIONS)).toEqual([])
  })
})

describe('Save as a view', () => {
  const chips = on({ categories: ['active'] })
  const CHOICES = 'category in ["active"]'

  test('over the whole board is the chips as a `where`', () => {
    expect(saveOf(undefined, chips, 'Active ones')).toEqual({
      view: { name: 'Active ones', where: CHOICES },
    })
  })

  test('over a view with a `where` copies the rules in and writes the chips as the `filter`', () => {
    const base = view(
      'open',
      { type: 'repo' },
      { where: "status != 'done'", exclude: ['plan:ts-0009-ii'], layout: { default: 'graph', groupBy: 'category' } },
    )
    expect(saveOf(base, chips, 'Open and active')).toEqual({
      view: {
        name: 'Open and active',
        where: "status != 'done'",
        exclude: ['plan:ts-0009-ii'],
        layout: { default: 'graph', groupBy: 'category' },
        filter: CHOICES,
      },
    })
  })

  test('over a view that names tasks or walks to a goal copies `include` and `closure` in', () => {
    const closure = { goal: 'plan:ts-0004-dd', follow: 'depends_on' as const }
    expect(saveOf(view('picked', { type: 'repo' }, { include: ['plan:ts-0001-aa'] }), chips, 'x')).toEqual({
      view: { name: 'x', include: ['plan:ts-0001-aa'], filter: CHOICES },
    })
    expect(saveOf(view('to-the-wire', { type: 'repo' }, { closure }), chips, 'x')).toEqual({
      view: { name: 'x', closure, filter: CHOICES },
    })
  })

  test('over a view that has a `filter` of its own writes (its filter) and the chips', () => {
    const base = view('cut', { type: 'personal' }, { where: 'true', filter: 'key != "plan:ts-0002-bb"' })
    expect(saveOf(base, chips, 'Cut and active')).toEqual({
      view: { name: 'Cut and active', where: 'true', filter: ['(key != "plan:ts-0002-bb")', CHOICES].join(AND) },
    })
  })

  test('over a view saved over a built-in keeps its `over`', () => {
    const base = view('mine-ready', { type: 'personal' }, { over: 'ready', filter: 'key != "plan:ts-0002-bb"' })
    expect(saveOf(base, chips, 'x')).toEqual({
      view: { name: 'x', over: 'ready', filter: ['(key != "plan:ts-0002-bb")', CHOICES].join(AND) },
    })
  })

  test('over a built-in view is `over` its name and the chips as the `filter`', () => {
    for (const name of ['ready', 'bottlenecks']) {
      expect(saveOf(view(name, { type: 'builtin' }), chips, 'x')).toEqual({
        view: { name: 'x', over: name, filter: CHOICES },
      })
    }
  })

  test("over a pack's view copies its rules, and the saved view names no pack", () => {
    const base = view(
      'collide/plan/spikes',
      { type: 'pack', pack: 'collide/plan' },
      { where: 'kind == "spike"', description: 'The spikes.', queue: true },
    )
    const saved = saveOf(base, chips, 'Active spikes')
    expect(saved).toEqual({ view: { name: 'Active spikes', where: 'kind == "spike"', filter: CHOICES } })
    expect(JSON.stringify(saved)).not.toContain('collide/plan')
  })

  test('copies every key of the base but `name`, `queue` and `description`', () => {
    const base = view(
      'full',
      { type: 'repo' },
      {
        where: 'true',
        include: ['plan:ts-0001-aa'],
        exclude: ['plan:ts-0002-bb'],
        layout: { default: 'board' },
        workflow: 'collide/plan/build',
        profile: 'careful',
        queue: true,
        description: 'Everything.',
      },
    )
    const saved = (saveOf(base, chips, 'Copy') as unknown as { view: Record<string, unknown> }).view
    expect(Object.keys(saved).sort()).toEqual(
      ['exclude', 'filter', 'include', 'layout', 'name', 'profile', 'where', 'workflow'].sort(),
    )
    expect(saved.name).toBe('Copy')
    expect(saved.workflow).toBe('collide/plan/build')
    expect(saved.profile).toBe('careful')
  })

  test('leaves out a key the base has empty or null', () => {
    const base = view(
      'bare',
      { type: 'repo' },
      { where: 'true', include: [], exclude: [], layout: null, profile: null },
    )
    expect(saveOf(base, chips, 'x')).toEqual({ view: { name: 'x', where: 'true', filter: CHOICES } })
  })

  test('over a base with no key that picks tasks writes `where: true`, as the dialog says', () => {
    expect(saveOf(view('bare', { type: 'repo' }), chips, 'x')).toEqual({
      view: { name: 'x', where: 'true', filter: CHOICES },
    })
  })

  test('is refused over a built-in view with no choice made, in the words it has always used', () => {
    expect(saveOf(view('ready', { type: 'builtin' }), NO_FILTERS, 'x')).toEqual({
      why: 'Choose something to filter by first.',
    })
  })

  test('refuses no base: a built-in view, tasks named and a goal walked all save, and no `cannotSave` is left', () => {
    const closure = { goal: 'plan:ts-0004-dd', follow: 'depends_on' as const }
    for (const base of [
      view('ready', { type: 'builtin' }),
      view('picked', { type: 'repo' }, { include: ['plan:ts-0001-aa'] }),
      view('to', { type: 'repo' }, { closure }),
    ]) {
      expect(saveOf(base, chips, 'x')).toHaveProperty('view')
    }
    expect(Object.keys(model)).not.toContain('cannotSave')
  })

  test('puts the name in as typed, less the white space round it', () => {
    expect(saveOf(undefined, chips, '  Mine  ')).toEqual({ view: { name: 'Mine', where: CHOICES } })
  })

  test('is refused with no name', () => {
    expect(saveOf(undefined, chips, '  ')).toHaveProperty('why')
  })
})

describe('what the Save dialog says of the view it starts from', () => {
  const chips = on({ categories: ['active'] })
  const CHOICES = 'category in ["active"]'

  test('is nothing over the whole board', () => {
    expect(saveFromOf(undefined, chips)).toBeNull()
  })

  test("is the rules copied in and then the filter, over a view of the person's own", () => {
    const base = view('mine', { type: 'personal' }, { where: "status != 'done'", exclude: ['plan:ts-0009-ii'] })
    const from = saveFromOf(base, chips)!
    expect(from.name).toBe('mine')
    expect(from.whose).toBe('your view')
    expect(from.rules).toBe("where: 'status != ''done'''\nexclude: [plan:ts-0009-ii]")
    expect(from.filter).toBe(`filter: '${CHOICES}'`)
    expect(from.builtin).toBe(false)
  })

  test("calls a repo view this board's and a pack's view by the pack's last name", () => {
    expect(saveFromOf(view('team', { type: 'repo' }, { where: 'true' }), chips)!.whose).toBe("this board's view")
    const pack = view('collide/plan/spikes', { type: 'pack', pack: 'collide/plan' }, { where: 'true' })
    expect(saveFromOf(pack, chips)!.whose).toBe("the plan pack's view")
  })

  test('shows a closure and the tasks named as the file writes them', () => {
    const closure = { goal: 'plan:ep-001-aa', follow: 'depends_on' as const }
    const base = view('walk', { type: 'repo' }, { include: ['plan:ts-0001-aa', 'plan:ts-0002-bb'], closure })
    expect(saveFromOf(base, chips)!.rules).toBe(
      'include: [plan:ts-0001-aa, plan:ts-0002-bb]\nclosure: { goal: plan:ep-001-aa, follow: depends_on }',
    )
  })

  test('says `where: true` for a view with no rule that picks tasks', () => {
    expect(saveFromOf(view('bare', { type: 'repo' }), chips)!.rules).toBe('where: true')
  })

  test('is `over` the name for a built-in view, which is Collide\'s own', () => {
    const from = saveFromOf(view('ready', { type: 'builtin' }), chips)!
    expect(from.builtin).toBe(true)
    expect(from.rules).toBe('over: ready')
    expect(from.whose).toBe("Collide's own view")
    expect(from.filter).toBe(`filter: '${CHOICES}'`)
  })

  test("puts the base's own filter first in the filter step, as the file will have it", () => {
    const base = view('cut', { type: 'personal' }, { where: 'true', filter: 'key != "x"' })
    expect(saveFromOf(base, chips)!.filter).toBe(`filter: '${['(key != "x")', CHOICES].join(AND)}'`)
  })
})

describe('the name the Save box starts with (note 98)', () => {
  const chips = on({ categories: ['active'] })

  test('is "My view" over the whole board', () => {
    expect(defaultNameOf(saveFromOf(undefined, chips), chips)).toBe('My view')
  })

  test("is the view's own name and filtered, a pack's view by its title", () => {
    const pack = view('collide/plan/spikes', { type: 'pack', pack: 'collide/plan' }, { where: 'true' })
    expect(defaultNameOf(saveFromOf(pack, chips), chips)).toBe('Spikes, filtered')
  })

  test('is the words searched for, over any base', () => {
    const searched = on({ categories: ['active'], text: '  parser ' })
    const mine = view('mine', { type: 'personal' }, { where: 'true' })
    expect(defaultNameOf(saveFromOf(mine, searched), searched)).toBe('Search: parser')
  })
})

describe('the save box', () => {
  const views = [
    view('ready', { type: 'builtin' }),
    view('Slow spots', { type: 'personal' }, { where: 'true' }),
    view('team', { type: 'repo' }),
    view('collide/plan/spikes', { type: 'pack', pack: 'collide/plan' }),
  ]

  test('is free for a name no view has, and Save view is what it does', () => {
    expect(saveBoxOf(views, 'Fresh one')).toEqual({ kind: 'free' })
  })

  test('is a replace for the name of a view of the person\'s own, whatever white space is round it', () => {
    expect(saveBoxOf(views, 'Slow spots')).toEqual({ kind: 'replace', name: 'Slow spots' })
    expect(saveBoxOf(views, '  Slow spots ')).toEqual({ kind: 'replace', name: 'Slow spots' })
  })

  test('is refused, with the words, for a name that differs from a view of the person\'s own only in case', () => {
    const box = saveBoxOf(views, 'slow SPOTS')
    expect(box).toHaveProperty('kind', 'refused')
    const why = (box as { why: string }).why
    expect(why).toContain('only in case')
    expect(why).toContain('Slow spots')
  })

  test('leaves a built-in\'s name, a pack\'s and a repo view\'s to the daemon, which refuses or takes them', () => {
    for (const name of ['ready', 'collide/plan/spikes', 'team']) {
      expect(saveBoxOf(views, name)).toEqual({ kind: 'free' })
    }
  })
})

describe('the filters on top of a view', () => {
  test('are counted by the chips on, and a search is one more', () => {
    expect(filterCount(NO_FILTERS)).toBe(0)
    expect(filterCount(on({ categories: ['ready', 'active'], labels: ['perf'] }))).toBe(3)
    expect(filterCount(on({ epics: ['plan:ep-001-aa'], sources: ['plan'], text: ' parse ' }))).toBe(3)
    expect(filterCount(on({ text: '   ' }))).toBe(0)
  })

  test('are said beside the name of a saved view, "1 filter" for one', () => {
    expect(headingOf('Slow spots', on({ categories: ['ready'] }))).toBe('Slow spots + 1 filter')
    expect(headingOf('Slow spots', on({ categories: ['ready'], labels: ['perf'] }))).toBe('Slow spots + 2 filters')
  })

  test('are not said with no chips: the name alone', () => {
    expect(headingOf('Slow spots', NO_FILTERS)).toBe('Slow spots')
  })

  test("names a pack's view by its title, and leaves any other name as it is", () => {
    expect(headingOf('collide/plan/waiting-on-me', NO_FILTERS)).toBe('Waiting on me')
    expect(headingOf('collide/plan/reopened', on({ labels: ['perf'] }))).toBe('Reopened + 1 filter')
    expect(headingOf('slow-spots', NO_FILTERS)).toBe('slow-spots')
  })
})

describe('the picker rows', () => {
  const personal = view('mine', { type: 'personal' }, { where: 'true' })
  const repo = view('mine', { type: 'repo' }, { where: 'true' })

  test('lists a personal view and the repo view of the same name once, as the repo view, when they match', () => {
    const rows = rowsOf([view('ready', { type: 'builtin' }), personal, repo])
    expect(rows.map((row) => [row.view.name, row.source.type])).toEqual([
      ['ready', 'builtin'],
      ['mine', 'repo'],
    ])
  })

  test('says what the personal view, which the daemon uses, says: its error and its count', () => {
    const used = { ...personal, task_count: 7, error_count: 2 }
    const shadowed = { ...repo, error: '`mine` is also a personal view, and that one is used' }
    const [row] = rowsOf([used, shadowed])
    expect(row?.task_count).toBe(7)
    expect(row?.error_count).toBe(2)
    expect(row?.error).toBeUndefined()
  })

  test('keeps both rows when the two differ, since the one the daemon uses is not the one in the repo', () => {
    const changed = view('mine', { type: 'repo' }, { where: 'false' })
    expect(rowsOf([personal, changed]).map((row) => row.source.type)).toEqual(['personal', 'repo'])
  })

  test('keeps a personal view with no repo view, and a repo view with no personal one', () => {
    expect(rowsOf([personal]).map((row) => row.source.type)).toEqual(['personal'])
    expect(rowsOf([repo]).map((row) => row.source.type)).toEqual(['repo'])
  })
})

describe('the fold of the bar', () => {
  test('starts open, and is kept for each board', () => {
    const store = memoryStore()
    expect(readBarFolded(store, 'b-alpha')).toBe(false)
    setBarFolded(store, 'b-alpha', true)
    expect(readBarFolded(store, 'b-alpha')).toBe(true)
    expect(readBarFolded(store, 'b-beta')).toBe(false)
    setBarFolded(store, 'b-alpha', false)
    expect(readBarFolded(store, 'b-alpha')).toBe(false)
  })

  test('is open when there is no store, or the store fails', () => {
    expect(readBarFolded(null, 'b-alpha')).toBe(false)
    const broken = {
      getItem: () => {
        throw new Error('no storage')
      },
      setItem: () => {
        throw new Error('no storage')
      },
    }
    expect(readBarFolded(broken, 'b-alpha')).toBe(false)
    expect(() => setBarFolded(broken, 'b-alpha', true)).not.toThrow()
  })
})

describe('Save as a view keeps the columns (ts-0304-xv; note 102)', () => {
  const chips = on({ categories: ['active'] })
  const CHOICES = 'category in ["active"]'
  const repo = (layout?: Record<string, string>) => view('open', { type: 'repo' }, { where: 'true', layout })

  test('writes `layout.groupBy` for a mode over the whole board', () => {
    expect(saveOf(undefined, chips, 'By label', 'label')).toEqual({
      view: { name: 'By label', where: CHOICES, layout: { groupBy: 'label' } },
    })
  })

  test('writes nothing for Auto, or for no pick over the whole board', () => {
    for (const choice of ['auto', null, undefined] as const) {
      expect(saveOf(undefined, chips, 'x', choice)).toEqual({ view: { name: 'x', where: CHOICES } })
    }
  })

  test("sets the mode over the copy of a view's layout and keeps the rest of the layout", () => {
    const base = repo({ default: 'graph', groupBy: 'category' })
    expect(saveOf(base, chips, 'x', 'epic')).toMatchObject({ view: { layout: { default: 'graph', groupBy: 'epic' } } })
  })

  test('a built-in view has no layout to copy, so the pick is the whole layout', () => {
    expect(saveOf(view('ready', { type: 'builtin' }), chips, 'x', 'source')).toMatchObject({
      view: { over: 'ready', layout: { groupBy: 'source' } },
    })
  })

  test('Auto over a view that groups takes the grouping out of the copy and keeps the rest of its layout', () => {
    const base = repo({ default: 'graph', groupBy: 'label' })
    const saved = saveOf(base, chips, 'x', 'auto') as { view: { layout?: Record<string, string> } }
    expect(saved.view.layout).toEqual({ default: 'graph' })
    const alone = saveOf(repo({ groupBy: 'label' }), chips, 'x', 'auto') as { view: object }
    expect(alone.view).not.toHaveProperty('layout')
  })

  test('no pick leaves the copied layout as it was', () => {
    const saved = saveOf(repo({ groupBy: 'label' }), chips, 'x', null)
    expect(saved).toMatchObject({ view: { layout: { groupBy: 'label' } } })
  })

  test('keptColumnsOf is the mode written, or null when nothing is', () => {
    expect(keptColumnsOf(undefined, 'label')).toBe('label')
    expect(keptColumnsOf(undefined, 'auto')).toBeNull()
    expect(keptColumnsOf(undefined, null)).toBeNull()
    expect(keptColumnsOf(repo({ groupBy: 'category' }), null)).toBe('category')
    expect(keptColumnsOf(repo({ groupBy: 'category' }), 'auto')).toBeNull()
    expect(keptColumnsOf(repo({ groupBy: 'category' }), 'epic')).toBe('epic')
    expect(keptColumnsOf(view('ready', { type: 'builtin' }), null)).toBeNull()
  })
})

describe('the counts of the bar, said by the one rule for counts (ts-0305-xn)', () => {
  test('a board of 1,204 tasks has a comma, and a view shows 12 of them', () => {
    expect(showingWords(12, 1204)).toBe('Showing 12 of 1,204 tasks')
    expect(taskCountWords(1204)).toBe('1,204 tasks')
  })

  test('one task has no s, and no tasks has one', () => {
    expect(showingWords(0, 1)).toBe('Showing 0 of 1 task')
    expect(taskCountWords(0)).toBe('0 tasks')
  })

  test('a count of epics and of named tasks has its word', () => {
    expect(epicWords({ ...NO_FILTERS, epics: ['a', 'b'] }, [])).toBe('2 epics')
    expect(model.idsWords({ ...NO_FILTERS, ids: ['x'] })).toBe('Only these 1 task')
    expect(headingOf('All tasks', { ...NO_FILTERS, statuses: ['ready'] })).toMatch(/\+ 1 filter$/)
  })
})

describe('a Columns pick alone can be saved as a view (ts-0314-ez)', () => {
  const chips = on({ categories: ['active'] })
  const repo = (layout?: Record<string, string>) =>
    view('open', { type: 'repo' }, { where: "status != 'done'", layout })
  const builtin = view('ready', { type: 'builtin' })

  test('Save is on for a filter alone, a pick alone and both, and off for neither', () => {
    const base = repo({ groupBy: 'category' })
    expect(canSaveOf(base, chips, null)).toBe(true)
    expect(canSaveOf(base, NO_FILTERS, 'epic')).toBe(true)
    expect(canSaveOf(base, chips, 'epic')).toBe(true)
    expect(canSaveOf(base, NO_FILTERS, null)).toBe(false)
    expect(canSaveOf(base, NO_FILTERS, undefined)).toBe(false)
  })

  test('a pick that is the view\'s own mode is no change, so it does not turn Save on', () => {
    expect(canSaveOf(repo({ groupBy: 'category' }), NO_FILTERS, 'category')).toBe(false)
    expect(canSaveOf(repo({ groupBy: 'category' }), NO_FILTERS, 'epic')).toBe(true)
  })

  test('Auto against a view that names a mode is a change, and against one that names none is not', () => {
    expect(canSaveOf(repo({ groupBy: 'label' }), NO_FILTERS, 'auto')).toBe(true)
    expect(canSaveOf(repo({ default: 'graph' }), NO_FILTERS, 'auto')).toBe(false)
    expect(canSaveOf(repo(), NO_FILTERS, 'auto')).toBe(false)
  })

  test('a mode against a view that names none (Auto) is a change, over a view, a built-in and the whole board', () => {
    expect(canSaveOf(repo(), NO_FILTERS, 'label')).toBe(true)
    expect(canSaveOf(builtin, NO_FILTERS, 'label')).toBe(true)
    expect(canSaveOf(undefined, NO_FILTERS, 'label')).toBe(true)
    expect(canSaveOf(undefined, NO_FILTERS, 'auto')).toBe(false)
  })

  test('with no filter, a pick over the whole board saves as `where: true` with the layout', () => {
    expect(saveOf(undefined, NO_FILTERS, 'By label', 'label')).toEqual({
      view: { name: 'By label', where: 'true', layout: { groupBy: 'label' } },
    })
  })

  test('with no filter, a pick over a built-in view saves as `over` it, with the layout and no filter', () => {
    expect(saveOf(builtin, NO_FILTERS, 'x', 'epic')).toEqual({
      view: { name: 'x', over: 'ready', layout: { groupBy: 'epic' } },
    })
  })

  test("with no filter, a pick over a view of the person's own keeps its `where` and writes no filter", () => {
    const base = view('mine', { type: 'personal' }, { where: "status != 'done'", layout: { default: 'graph' } })
    expect(saveOf(base, NO_FILTERS, 'x', 'source')).toEqual({
      view: { name: 'x', where: "status != 'done'", layout: { default: 'graph', groupBy: 'source' } },
    })
  })

  test('with no filter, a pick over a view with a filter of its own keeps that filter as it was', () => {
    const base = view('cut', { type: 'personal' }, { where: 'true', filter: 'key != "x"' })
    expect(saveOf(base, NO_FILTERS, 'x', 'epic')).toEqual({
      view: { name: 'x', where: 'true', filter: 'key != "x"', layout: { groupBy: 'epic' } },
    })
  })

  test('with no filter, a pick over a base with no key that picks tasks writes `where: true`', () => {
    expect(saveOf(view('bare', { type: 'repo' }), NO_FILTERS, 'x', 'epic')).toEqual({
      view: { name: 'x', where: 'true', layout: { groupBy: 'epic' } },
    })
  })

  test('with no filter, Auto over a view that groups saves the view without its grouping', () => {
    const saved = saveOf(repo({ groupBy: 'label' }), NO_FILTERS, 'x', 'auto') as { view: object }
    expect(saved.view).toEqual({ name: 'x', where: "status != 'done'" })
  })

  test('is still refused with no name, and with neither a filter nor a different pick', () => {
    expect(saveOf(undefined, NO_FILTERS, '  ', 'label')).toEqual({ why: 'Give the view a name.' })
    expect(saveOf(builtin, NO_FILTERS, 'x', null)).toEqual({ why: 'Choose something to filter by first.' })
    expect(saveOf(repo({ groupBy: 'label' }), NO_FILTERS, 'x', 'label')).toEqual({
      why: 'Choose something to filter by first.',
    })
  })

  test('the dialog says the rules as before and has no filter step when there is no filter', () => {
    const from = saveFromOf(repo(), NO_FILTERS)!
    expect(from.rules).toBe("where: 'status != ''done'''")
    expect(from.filter).toBeNull()
    expect(saveFromOf(builtin, NO_FILTERS)!.rules).toBe('over: ready')
    expect(saveFromOf(undefined, NO_FILTERS)).toBeNull()
  })

  test('the dialog keeps the filter step of a view that has a filter of its own', () => {
    const base = view('cut', { type: 'personal' }, { where: 'true', filter: 'key != "x"' })
    expect(saveFromOf(base, NO_FILTERS)!.filter).toBe(`filter: 'key != "x"'`)
  })

  test('the name starts as the view\'s own, and "My view" over the whole board, with no filter', () => {
    expect(defaultNameOf(saveFromOf(undefined, NO_FILTERS), NO_FILTERS)).toBe('My view')
    expect(defaultNameOf(saveFromOf(repo(), NO_FILTERS), NO_FILTERS)).toBe('open, columns')
  })
})
