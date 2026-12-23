import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { TasksPage } from '../src/tasks/TasksPage.tsx'
import { memoryStore } from '../src/tasks/folds.ts'
import { lensBoardOf, lensStamp } from '../src/tasks/lens.ts'
import { loadTasks, loadViews } from '../src/tasks/load.ts'
import type { TasksState } from '../src/tasks/useTasks.ts'
import { NO_FILTERS } from '../src/filters/model.ts'
import type { Lens } from '../src/ui/index.ts'
import { TasksWorld, onePlanSource } from './support/tasks-world.ts'

// The lens on the Tasks page (ts-0204-ea; 0.11, A view and a lens are two things; note 48 of the board mock), over the
// scripted worlds: the columns, their reasons, "Not grouped" dimmed or gone, the stamp, and a task that changes after
// the lens was made. What a click does is in `browser/fake-lens.spec.ts`.

const BOARD = 'b-alpha'
const noop = () => {}
const OWNER = new TasksWorld().owner

const lens: Lens = {
  title: 'Same files',
  groups: [
    { name: 'Parsing', ids: ['plan:ts-0001-aa', 'plan:ts-0002-bb'], reason: 'both change the parser' },
    { name: 'Shell', ids: ['plan:ts-0006-ff', 'plan:ts-0007-gg'], reason: 'both touch the shell' },
  ],
  rest: 'dim',
  source: { kind: 'agent', agent: 'claude-haiku', model: 'haiku' },
  at: '2026-11-28T10:00:00Z',
}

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

async function read(world: TasksWorld, view: string | null = null) {
  return loadTasks(world.owner, BOARD, view)
}

async function page(world: TasksWorld, over: Partial<TasksState> = {}, view: string | null = null) {
  const views = await loadViews(world.owner, BOARD)
  const data = await read(world, view)
  const tasksPage: TasksState = { ...IDLE, views, view, data, lens, ...over }
  return renderToString(<TasksPage owner={OWNER} boardId={BOARD} tasksPage={tasksPage} store={memoryStore()} />)
}

describe('the lens board, as a model', () => {
  test('one column for each group, in the agent\'s order, each with its cards and its reason', async () => {
    const board = lensBoardOf(lens, await read(onePlanSource()))
    expect(board.groups.map((group) => group.name)).toEqual(['Parsing', 'Shell'])
    expect(board.groups.map((group) => group.cards.map((card) => card.title))).toEqual([
      ['Write the parser', 'Design the board'],
      ['Ship the shell', 'Draw the tabs'],
    ])
    expect(board.groups.map((group) => group.reason)).toEqual(['both change the parser', 'both touch the shell'])
  })

  test('"Not grouped" holds the tasks of the view the agent left out', async () => {
    const board = lensBoardOf(lens, await read(onePlanSource()))
    expect(board.rest?.cards.map((card) => card.key)).toEqual([
      'plan:ts-0003-cc',
      'plan:ts-0004-dd',
      'plan:ts-0005-ee',
      'plan:ts-0008-hh',
      'plan:ts-0009-ii',
      'plan:ts-0009-ii',
    ])
  })

  test('rest: hide has no "Not grouped" column at all', async () => {
    const board = lensBoardOf({ ...lens, rest: 'hide' }, await read(onePlanSource()))
    expect(board.rest).toBeNull()
  })

  test('a task changed after the lens was made stays in its group and shows its state now', async () => {
    const world = onePlanSource()
    world.edit('plan:ts-0001-aa', { title: 'Write the parser, again', state: { category: 'done', status: 'done' } })
    const board = lensBoardOf(lens, await read(world))
    const card = board.groups[0]!.cards[0]!
    expect(card.title).toBe('Write the parser, again')
    expect(card.chips.find((chip) => chip.id === 'status')?.text).toBe('done')
    expect(board.rest?.cards.map((each) => each.key)).not.toContain('plan:ts-0001-aa')
  })

  test('a task the lens names that the board no longer has is counted as gone, not drawn', async () => {
    const world = onePlanSource()
    world.listing = world.listing.filter((each) => each.key !== 'plan:ts-0002-bb')
    const board = lensBoardOf(lens, await read(world))
    expect(board.groups[0]!.cards.map((card) => card.key)).toEqual(['plan:ts-0001-aa'])
    expect(board.groups[0]!.gone).toBe(1)
    expect(board.groups[1]!.gone).toBe(0)
  })

  test('a task made after the lens is in "Not grouped", since the agent did not place it', async () => {
    const world = onePlanSource()
    const newer = { ...world.listing[0]!, key: 'plan:ts-0010-jj', title: 'Newer', id: 'ts-0010-jj' }
    world.listing = [...world.listing, newer]
    const board = lensBoardOf(lens, await read(world))
    expect(board.rest?.cards.map((card) => card.title)).toContain('Newer')
  })

  test('a key with two places (a collided id) is drawn at both, as the board draws it', async () => {
    const collided: Lens = { ...lens, groups: [{ name: 'Twins', ids: ['plan:ts-0009-ii'], reason: 'same id' }] }
    const board = lensBoardOf(collided, await read(onePlanSource()))
    expect(board.groups[0]!.cards).toHaveLength(2)
    expect(new Set(board.groups[0]!.cards.map((card) => card.id)).size).toBe(2)
  })

  test('the stamp names the agent and model, the time, and that the lens does not follow the tasks', () => {
    const stamp = lensStamp(lens)
    expect(stamp).toContain('claude-haiku (haiku)')
    expect(stamp).toMatch(/at \d\d:\d\d/)
    expect(stamp).toContain('does not follow the tasks')
    expect(lensStamp({ ...lens, source: { kind: 'external' } })).toContain('external client')
  })
})

describe('the lens board, drawn', () => {
  test('names every group, shows its reason marked as the agent\'s, and counts its cards', async () => {
    const html = await page(onePlanSource())
    for (const name of ['Parsing', 'Shell']) expect(html).toContain(`aria-label="${name}"`)
    expect(html).toContain('both change the parser')
    expect(html).toContain('both touch the shell')
    expect(html).toContain('Agent:')
    expect(html).toContain('Write the parser')
  })

  test('the stamp is on the board', async () => {
    const html = await page(onePlanSource())
    expect(html).toContain('claude-haiku (haiku)')
    expect(html).toContain('does not follow the tasks')
  })

  test('"Not grouped" is dimmed for rest: dim and says what it holds', async () => {
    const html = await page(onePlanSource())
    expect(html).toContain('aria-label="Not grouped"')
    expect(html).toContain('The agent left these out')
    expect(html).toMatch(/data-rest="dim"/)
  })

  test('"Not grouped" is not drawn for rest: hide', async () => {
    const html = await page(onePlanSource(), { lens: { ...lens, rest: 'hide' } })
    expect(html).not.toContain('Not grouped')
    expect(html).toContain('aria-label="Parsing"')
  })

  test('the board\'s own columns, the layout switch and the epic strip give way to the lens', async () => {
    const html = await page(onePlanSource())
    expect(html).not.toContain('aria-label="Layout"')
    expect(html).not.toContain('aria-label="Backlog"')
  })

  test('with no lens the board is as it was', async () => {
    const html = await page(onePlanSource(), { lens: null })
    expect(html).toContain('aria-label="Layout"')
    expect(html).not.toContain('Agent:')
  })

  test('a group offers Select group, pressed when all its tasks are selected, with a count', async () => {
    const none = await page(onePlanSource())
    expect(none).toContain('Select group')
    expect(none).not.toContain('aria-pressed="true">Group selected')
    const some = await page(onePlanSource(), { selectedIds: new Set(['plan:ts-0001-aa', 'plan:ts-0002-bb']) })
    expect(some).toContain('Group selected')
    expect(some).toContain('2 selected')
  })

  test('the words of the agent are text: markup in a name or a reason is not markup', async () => {
    const hostile: Lens = {
      ...lens,
      groups: [{ name: '<img src=x onerror=alert(1)>', ids: ['plan:ts-0001-aa'], reason: '**bold** <b>x</b>' }],
    }
    const html = await page(onePlanSource(), { lens: hostile })
    expect(html).not.toContain('<img')
    expect(html).not.toContain('<b>x</b>')
    expect(html).toContain('&lt;b&gt;x&lt;/b&gt;')
    expect(html).toContain('**bold**')
  })

  test('a group whose tasks left the board says so', async () => {
    const world = onePlanSource()
    world.listing = world.listing.filter((each) => each.key !== 'plan:ts-0002-bb')
    const html = await page(world)
    expect(html).toContain('1 task of this group is no longer on the board')
  })
})
