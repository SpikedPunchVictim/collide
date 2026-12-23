import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { TasksPage } from '../src/tasks/TasksPage.tsx'
import { loadTasks, loadViews } from '../src/tasks/load.ts'
import { foldKey, memoryStore } from '../src/tasks/folds.ts'
import { NO_FILTERS, type Filters } from '../src/filters/model.ts'
import { ViewPicker, ViewPickerBody, viewSource } from '../src/tasks/ViewPicker.tsx'
import type { TasksState } from '../src/tasks/useTasks.ts'
import { TasksWorld, eightStatuses, mixedSources, onePlanSource } from './support/tasks-world.ts'
import { flowWorld, unmappedStatusWorld } from './support/worlds.ts'

// The Tasks page's page and the view picker, drawn to text over the scripted worlds (ts-0181-ft). What a click, a key
// and a reload do is in `browser/fake-tasks.spec.ts`.

const noop = () => {}

/** The way to the daemon, which no test of this page uses: the drawer is not drawn to text here. */
const OWNER = new TasksWorld().owner

/** A Tasks page that has read nothing: the live parts are at rest. */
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

async function page(world: TasksWorld, view: string | null = null, over: Partial<TasksState> = {}) {
  const views = await loadViews(world.owner, 'b-alpha')
  const data = await loadTasks(world.owner, 'b-alpha', view)
  const tasksPage: TasksState = { ...IDLE, views, view, data, ...over }
  return renderToString(<TasksPage owner={OWNER} boardId="b-alpha" tasksPage={tasksPage} store={memoryStore()} />)
}

describe('the Tasks page', () => {
  test('says no board is open when none is', () => {
    const tasksPage: TasksState = IDLE
    expect(renderToString(<TasksPage owner={OWNER} boardId={null} tasksPage={tasksPage} />)).toContain('No board is open')
  })

  test('a first read that failed is the error alone, with its reason and Retry (ts-0309-ga)', () => {
    const tasksPage: TasksState = { ...IDLE, problem: 'no daemon' }
    const html = renderToString(<TasksPage owner={OWNER} boardId="b-alpha" tasksPage={tasksPage} />)
    expect(html).toContain('role="alert"')
    expect(html).toContain('The board could not be read.')
    expect(html).toContain('no daemon')
    expect(html).toMatch(/<button[^>]*>Retry<\/button>/)
    expect(html).not.toContain('aria-label="Columns"')
  })

  test('while nothing has come it draws nothing at first, and the loading bars once the delay is over', () => {
    const tasksPage: TasksState = IDLE
    const quick = renderToString(<TasksPage owner={OWNER} boardId="b-alpha" tasksPage={tasksPage} />)
    expect(quick).not.toContain('aria-busy')
    const slow = renderToString(<TasksPage owner={OWNER} boardId="b-alpha" tasksPage={tasksPage} loadingDelayMs={0} />)
    expect(slow).toContain('aria-busy="true"')
    expect(slow).toContain('Loading the board')
  })

  test('a later read that failed keeps the board under the error line, as of the last read', async () => {
    const at = new Date(2026, 11, 20, 10, 12).getTime()
    const html = await page(onePlanSource(), null, { problem: 'the daemon is busy', updatedAt: at })
    expect(html).toContain('The board could not be read.')
    expect(html).toContain('the daemon is busy')
    expect(html).toContain('As of 10:12')
    expect(html).toContain('aria-label="Columns"')
  })

  test('a column whose one source did not answer keeps its cards, as of the last read, with Retry', async () => {
    const world = onePlanSource()
    world.staleSources = [{ source: 'plan', reason: 'timed out', cause: 'network' }]
    const at = new Date(2026, 11, 20, 10, 12).getTime()
    const html = await page(world, null, { updatedAt: at })
    expect(html).toContain('plan did not answer.')
    expect(html).toContain('Its tasks stay as of the last read.')
    expect(html).toContain('could not be read')
    expect(html).toContain('As of 10:12')
  })

  test('a quiet stale source is no error', async () => {
    const world = onePlanSource()
    world.staleSources = [{ source: 'plan', reason: 'signed out', cause: 'auth', quiet: true }]
    expect(await page(world)).not.toContain('did not answer')
  })

  test('draws a column for each category of the plan, each with its words and its count', async () => {
    const html = await page(onePlanSource())
    for (const word of ['Ready', 'Active', 'Review']) expect(html).toContain(`aria-label="${word}"`)
    // The plan has no backlog status, so it has no such column.
    expect(html).not.toContain('aria-label="Backlog"')
    expect(html).toContain('can start')
    expect(html).toContain('being worked on')
  })

  test('draws Done and Dropped folded, with their counts and none of their cards', async () => {
    const html = await page(onePlanSource())
    expect(html).not.toContain('aria-label="Done"')
    expect(html).not.toContain('aria-label="Dropped"')
    expect(html).not.toContain('Ship the shell')
    expect(html).toMatch(/Done<[^]*?>2</)
  })

  test('draws a card with its title, its short id and its stage', async () => {
    const html = await page(onePlanSource())
    expect(html).toContain('Design the board')
    expect(html).toContain('ts-0002-bb')
    expect(html).toContain('ep-006-wq')
  })

  test('gives a card that is being worked on the lit border, and no other', async () => {
    const html = await page(onePlanSource())
    const lit = html.match(/<button[^>]*ring-c-active[^>]*>/g) ?? []
    expect(lit).toHaveLength(1)
    expect(lit[0]).toContain('data-card="plan:ts-0003-cc|"')
  })

  test('draws chips only for what a card says: waits, a difference, a collision', async () => {
    const html = await page(onePlanSource())
    expect(html).toContain('Waits on 1')
    expect(html).toContain('r-121')
    expect(html).toMatch(/collid|same|twice|two places/i)
  })

  test('draws the eight statuses as columns, each saying what it counts as', async () => {
    const html = await page(eightStatuses())
    for (const name of ['Idea', 'Triage', 'Queued', 'Doing', 'In review', 'Qa']) {
      expect(html).toContain(`aria-label="${name}"`)
    }
    expect(html).toContain('counts as backlog')
    expect(html).toContain('counts as in review')
  })

  test('draws a mixed board as the six categories', async () => {
    const html = await page(mixedSources())
    expect(html).toContain('aria-label="In review"')
    expect(html).not.toContain('counts as')
  })

  test('says what the view says of itself, above the board', async () => {
    const html = await page(onePlanSource(), 'ready')
    expect(html).toContain('aria-label="About this view"')
    expect(html).toContain('Tasks that wait on each other')
    expect(html.indexOf('About this view')).toBeLessThan(html.indexOf('aria-label="Columns"'))
  })

  test('says nothing of a view that has nothing to say', async () => {
    expect(await page(onePlanSource(), 'by-status')).not.toContain('About this view')
    expect(await page(onePlanSource())).not.toContain('About this view')
  })

  test('names the view above the board, and counts its tasks', async () => {
    expect(await page(onePlanSource(), 'by-status')).toMatch(/<h1[^>]*>by-status<\/h1>/)
    expect(await page(onePlanSource())).toMatch(/<h1[^>]*>All tasks<\/h1>/)
  })

  test('says it is live, and when the board last changed', async () => {
    const html = await page(onePlanSource(), null, { updatedAt: Date.now() - 30_000 })
    expect(html).toContain('The board follows the files as they change')
    expect(html).toMatch(/Live[^]*30 s ago/)
  })

  test('says just now for a change that is a moment old', async () => {
    expect(await page(onePlanSource(), null, { updatedAt: Date.now() })).toContain('Live · updated just now')
  })

  test('has no Live stamp before the first read has changed anything', async () => {
    expect(await page(onePlanSource())).not.toContain('Live')
  })

  test('marks the cards that flash, and only them', async () => {
    const html = await page(onePlanSource(), null, { flashed: new Set(['plan:ts-0001-aa|']) })
    const marked = html.match(/<button[^>]*data-flash="true"[^>]*>/g) ?? []
    expect(marked).toHaveLength(1)
    expect(marked[0]).toContain('data-card="plan:ts-0001-aa|"')
  })

  test('shows no toast or alert for a change', async () => {
    const html = await page(onePlanSource(), null, { flashed: new Set(['plan:ts-0001-aa|']), updatedAt: Date.now() })
    expect(html).not.toContain('role="alert"')
    expect(html).not.toContain('aria-live="assertive"')
  })

  test('has no drawer place until a card is selected', async () => {
    expect(await page(onePlanSource())).not.toContain('The drawer comes next')
  })
})

describe('the view picker', () => {
  const body = async (view: string | null = null) => {
    const world = onePlanSource()
    const views = await loadViews(world.owner, 'b-alpha')
    return renderToString(<ViewPickerBody boardName="alpha" views={views} view={view} onChoose={noop} />)
  }

  test('lists the whole board first, then the built-in view, then the rest', async () => {
    const html = await body()
    const at = (text: string) => html.indexOf(text)
    expect(at('All tasks')).toBeGreaterThan(-1)
    expect(at('All tasks')).toBeLessThan(at('>ready<'))
    expect(at('>ready<')).toBeLessThan(at('>mine<'))
  })

  test('says where each view is kept', async () => {
    const html = await body()
    expect(html).toContain('built in')
    expect(html).toContain('in this repo')
    // A pack's view is under the pack's heading, which says it, so it has no "from" line.
    expect(html).toContain('From the plan pack')
    expect(html).not.toContain('from collide/plan')
  })

  test('marks the view that is shown, and only it', async () => {
    const html = await body('mine')
    expect(html.match(/aria-current="true"/g)).toHaveLength(1)
    expect(html).toMatch(/aria-current="true"[^>]*>(?:(?!<\/button>)[^])*mine/)
  })

  describe('the button', () => {
    const button = (view: string | null, filters?: Filters) => {
      const html = renderToString(
        <ViewPicker boardName="alpha" views={[]} view={view} onChoose={noop} filters={filters} />,
      )
      return html.match(/<button[^>]*title="The view of this board"[^>]*>(.*?)<svg/)?.[1]
    }

    test('shows only the view name when no filters are given', () => {
      expect(button('ready')).toBe('ready')
    })

    test('shows only the view name when no filter is on', () => {
      expect(button('ready', NO_FILTERS)).toBe('ready')
    })

    test('adds the count of filters to the view name', () => {
      expect(button('ready', { ...NO_FILTERS, labels: ['a', 'b'] })).toBe('ready + 2 filters')
    })

    test('adds the count to All tasks when no view is selected', () => {
      expect(button(null, { ...NO_FILTERS, labels: ['a'] })).toBe('All tasks + 1 filter')
    })
  })

  test.each([
    [{ type: 'builtin' }, 'built in'],
    [{ type: 'personal' }, 'yours'],
    [{ type: 'repo' }, 'in this repo'],
    [{ type: 'pack', pack: 'octo' }, 'from octo'],
  ] as const)('words for %j', (source, words) => {
    expect(viewSource({ source } as never)).toBe(words)
  })
})

describe('the flow chips on a card (ts-0280-sf)', () => {
  /** The flow world drawn with Done and Dropped open, so every card is there. */
  async function flowHtml(): Promise<string> {
    const world = flowWorld()
    const store = memoryStore()
    store.setItem(foldKey('b-alpha', null), JSON.stringify({ open: ['done', 'dropped'], shut: [] }))
    const views = await loadViews(world.owner, 'b-alpha')
    const data = await loadTasks(world.owner, 'b-alpha', null)
    const tasksPage: TasksState = { ...IDLE, views, data }
    return renderToString(<TasksPage owner={OWNER} boardId="b-alpha" tasksPage={tasksPage} store={store} />)
  }

  /** The opening tag of the chip whose own words end with these, which holds its tone and its title. */
  function chipWith(html: string, words: string): string {
    const at = html.indexOf(`>${words}</span>`)
    expect(at, `a chip that says ${words}`).toBeGreaterThan(-1)
    const badge = html.lastIndexOf('data-slot="badge"', at)
    return html.slice(html.lastIndexOf('<', badge), html.indexOf('>', badge) + 1)
  }

  test('Waiting on you has the warning tone, its words and the whole of the clears text in its title', async () => {
    const html = await flowHtml()
    const chip = chipWith(html, 'Waiting on you:')
    expect(chip).toContain('data-tone="warning"')
    expect(chip).toContain('title="Waiting on you: Pick the header colour')
    expect(chip).toContain('then merge it"')
  })

  test('the other waits are neutral, and say who it is', async () => {
    const html = await flowHtml()
    expect(chipWith(html, 'Waiting on an agent:')).toContain('data-tone="neutral"')
    expect(chipWith(html, 'Waiting outside:')).toContain('data-tone="neutral"')
  })

  test('Carries is info, not done is warning, and the quiet ones are neutral', async () => {
    const html = await flowHtml()
    expect(chipWith(html, 'Carries 2 open')).toContain('data-tone="info"')
    expect(chipWith(html, '3 not done, not carried')).toContain('data-tone="warning"')
    for (const words of ['Reopened', 'Folded into 9011-kk', 'Superseded by 9013-mm']) {
      expect(chipWith(html, words)).toContain('data-tone="neutral"')
    }
  })

  test('a wait is drawn beside the Waits on chip of a blocker', async () => {
    const html = await flowHtml()
    const card = html.match(/<button[^>]*data-card="plan:ts-9015-oo\|"[^]*?<\/button>/)![0]
    expect(card).toContain('Waiting on you:')
    expect(card).toContain('Waits on 1')
    expect(card.indexOf('Waiting on you:')).toBeLessThan(card.indexOf('Waits on 1'))
  })

  test('a card with no flow chip draws no more than it did', async () => {
    const html = await flowHtml()
    const card = html.match(/<button[^>]*data-card="plan:ts-9014-nn\|"[^]*?<\/button>/)![0]
    expect(card).not.toContain('data-tone')
  })
})

describe('the column of a status the source declared unmapped (ts-0300-rw; mock note 108)', () => {
  /** The markup of the open column named `name`, from its section to the next. */
  const sectionOf = (html: string, name: string) => {
    const from = html.indexOf(`aria-label="${name}"`)
    return html.slice(from, html.indexOf('</section>', from))
  }

  test('is drawn under the option\'s own name with the Not mapped chip and the sub line', async () => {
    const html = sectionOf(await page(unmappedStatusWorld()), 'Review')
    expect(html).toContain('>Not mapped<')
    expect(html).toContain('not in board.yaml, counts as backlog')
    expect(html).toContain('Check the cart tests')
  })

  test('the chip says in a title what the mark means', async () => {
    const html = sectionOf(await page(unmappedStatusWorld()), 'Review')
    expect(html).toContain('board.yaml does not list this Status option, so its cards count as backlog')
  })

  test('the head of the column is dashed, and no other column\'s is', async () => {
    const html = await page(unmappedStatusWorld())
    expect(sectionOf(html, 'Review')).toContain('border-dashed')
    expect(sectionOf(html, 'Todo')).not.toContain('border-dashed')
    expect(sectionOf(html, 'Todo')).not.toContain('Not mapped')
  })

  test('by category, no column says Not mapped and the cards carry their own status', async () => {
    const html = await page(unmappedStatusWorld(), 'by-category')
    expect(html).not.toContain('Not mapped')
    expect(sectionOf(html, 'Backlog')).toContain('Review')
  })
})
