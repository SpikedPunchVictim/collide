import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { DrawerView } from '../src/drawer/DrawerView.tsx'
import { cardOf } from '../src/tasks/model.ts'
import { TasksPage } from '../src/tasks/TasksPage.tsx'
import { loadTasks, loadViews } from '../src/tasks/load.ts'
import { memoryStore } from '../src/tasks/folds.ts'
import { untrustWhy } from '../src/tasks/trust.ts'
import type { TasksState } from '../src/tasks/useTasks.ts'
import { NO_FILTERS } from '../src/filters/model.ts'
import type { TasksWorld } from './support/tasks-world.ts'
import { untrustedWorld } from './support/worlds.ts'
import { TODAY } from './support/today.ts'

// The mark of an untrusted task on a card and in the drawer (ts-0301-qy; note 109 of the board mock), over the
// `untrusted` world, read over the wire the daemon gives. The words are in `trust-words.test.ts`.

const noop = () => {}
const DRAFT = 'github:acme/projects/3/draft/7f2a'
const WORDS = (key: string, data: Awaited<ReturnType<typeof loadTasks>>) =>
  untrustWhy(data.tasks.find((each) => each.key === key)!)!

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

async function cardsOf(world: TasksWorld) {
  const data = await loadTasks(world.owner, 'b-alpha', null)
  return new Map(data.tasks.map((each) => [each.key, cardOf(each, data, 'status')]))
}

async function drawer(world: TasksWorld, key: string): Promise<string> {
  const data = await loadTasks(world.owner, 'b-alpha', null)
  const shown = data.tasks.find((each) => each.key === key)!
  const got = await world.owner.rpc('task.get', { board: 'b-alpha', id: key })
  return renderToString(
    <DrawerView
      now={TODAY}
      shown={shown}
      got={got}
      problem={null}
      data={data}
      board={{ name: 'alpha', line: 'main' }}
      shut={[]}
      changes={null}
      onFlip={noop}
      onOpenTask={noop}
      onOpenFile={noop}
      onClose={noop}
    />,
  )
}

const marks = (html: string) => [...html.matchAll(/data-untrusted-mark="true"/g)].length
const textOf = (html: string) => html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ')

describe('the card of an untrusted task', () => {
  test('has the chip for a draft item, a contributor and an issue with no association', async () => {
    const cards = await cardsOf(untrustedWorld())
    for (const key of [DRAFT, 'github:acme/shop#22', 'github:acme/shop#23']) {
      expect(cards.get(key)?.chips.map((chip) => chip.id)).toContain('untrusted')
    }
  })

  test('has no chip for a collaborator, or for a plan task', async () => {
    const cards = await cardsOf(untrustedWorld())
    for (const key of ['github:acme/shop#21', 'plan:ts-0001-aa']) {
      expect(cards.get(key)?.chips.map((chip) => chip.id)).not.toContain('untrusted')
    }
  })

  test('says Untrusted, and its title is the words of the mark', async () => {
    const world = untrustedWorld()
    const data = await loadTasks(world.owner, 'b-alpha', null)
    const chip = cardOf(data.tasks.find((each) => each.key === DRAFT)!, data, 'status').chips.find(
      (each) => each.id === 'untrusted',
    )
    expect(chip?.text).toBe('Untrusted')
    expect(chip?.title).toBe(WORDS(DRAFT, data))
  })

  test('is drawn with the mark on the page, three times for the three untrusted tasks', async () => {
    const world = untrustedWorld()
    const data = await loadTasks(world.owner, 'b-alpha', null)
    const views = await loadViews(world.owner, 'b-alpha')
    const tasksPage: TasksState = { ...IDLE, views, data }
    const html = renderToString(<TasksPage owner={world.owner} boardId="b-alpha" tasksPage={tasksPage} store={memoryStore()} />)
    expect(marks(html)).toBe(3)
  })
})

describe('the drawer of an untrusted task', () => {
  test('has the mark in its header and the line that says why under the title', async () => {
    const world = untrustedWorld()
    const html = await drawer(world, DRAFT)
    const data = await loadTasks(world.owner, 'b-alpha', null)
    expect(marks(html)).toBe(1)
    expect(textOf(html)).toContain(`Untrusted. ${WORDS(DRAFT, data)}`)
    expect(html.indexOf('data-untrusted-mark')).toBeLessThan(html.indexOf('<h2'))
    expect(html.indexOf('<h2')).toBeLessThan(html.indexOf('Untrusted.'))
  })

  test('says outside the repo for a contributor', async () => {
    const html = await drawer(untrustedWorld(), 'github:acme/shop#22')
    expect(textOf(html)).toContain('Opened by someone outside acme/shop.')
  })

  test('names no author', async () => {
    for (const [key, author] of [
      [DRAFT, 'drafter-dana'],
      ['github:acme/shop#22', 'outsider-sam'],
      ['github:acme/shop#23', 'newcomer-pat'],
    ] as const) {
      const html = await drawer(untrustedWorld(), key)
      expect(html).not.toContain(author)
    }
  })

  test('has no mark for a collaborator, or for a plan task', async () => {
    for (const key of ['github:acme/shop#21', 'plan:ts-0001-aa']) {
      const html = await drawer(untrustedWorld(), key)
      expect(marks(html)).toBe(0)
      expect(textOf(html)).not.toContain('Untrusted')
    }
  })

  test('has a header row that wraps', async () => {
    const html = await drawer(untrustedWorld(), DRAFT)
    expect(html).toMatch(/<header[^>]*>.*?<div class="[^"]*\bflex-wrap\b[^"]*"/s)
  })
})
