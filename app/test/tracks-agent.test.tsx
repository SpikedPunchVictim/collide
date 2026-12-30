import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { shownChip, shownTracksChip } from '../src/ask/chip.ts'
import type { QueueItem, RunSummary } from '../src/loop/types.ts'
import { OverviewPage } from '../src/overview/OverviewPage.tsx'
import { FakeOwner } from '../src/owner/fake.ts'
import { memoryStore } from '../src/tasks/folds.ts'
import {
  type ToolReply,
  type UiStore,
  answerToolCall,
  arrangeTracks,
  corpusOf,
  createUiStore,
  deleteSavedTracksView,
  readSavedTracksViews,
  saveTracksView,
  savedTracksViewOf,
  tracksBandsOf,
  waitMsByRunFromUsage,
} from '../src/ui/index.ts'
import { initialLoopState } from '../src/loop/state.ts'
import { LARDER_TASKS, larder } from './support/larder.ts'

// Reducer, tool, and band tests for Tracks over a nine-run fixture (ts-0429-af; 0.11), with no model and no browser.
// Build durations match S6's `DEMO_RUNS` (sp-0009-bb, `src/agentDemo.ts`).

const AT = '2026-11-15T10:30:00Z'
const BASE_MS = new Date(2026, 10, 15, 9, 0, 0).getTime()
const NOW_MS = new Date(2026, 10, 15, 10, 30, 0).getTime()
const ASKS = { 'ask-1': { agent: 'claude', model: 'haiku' } } as const

function phase(
  name: string,
  started_ms: number | null,
  ended_ms: number | null,
  spend_usd: number | null = null,
): RunSummary['phases'][number] {
  return {
    name,
    kind: 'agent',
    round: 1,
    started_ms,
    ended_ms,
    spend_usd,
    gate_results: {},
    instances: [{ id: `${name}-1`, state: { state: started_ms === null ? 'pending' : ended_ms === null ? 'running' : 'ended' } }],
  }
}

interface FixtureSpec {
  readonly id: string
  readonly task: string
  readonly workflow: string
  readonly startMin: number
  readonly buildSec: number
  readonly reviewSec?: number | null
  readonly spend: number
  readonly waitMs?: number | null
}

const NINE_SPECS: readonly FixtureSpec[] = [
  { id: 'R-101', task: larder(1), workflow: 'collide/review', startMin: 0, buildSec: 420, reviewSec: 120, spend: 0.42, waitMs: 30_000 },
  { id: 'R-102', task: larder(2), workflow: 'collide/review', startMin: 10, buildSec: 1380, reviewSec: 180, spend: 1.38, waitMs: 60_000 },
  { id: 'R-103', task: larder(3), workflow: 'collide/review', startMin: 20, buildSec: 640, reviewSec: 90, spend: 0.64, waitMs: 0 },
  { id: 'R-104', task: larder(4), workflow: 'collide/review', startMin: 30, buildSec: 960, reviewSec: 150, spend: 0.96, waitMs: 120_000 },
  { id: 'R-105', task: larder(5), workflow: 'collide/quick', startMin: 40, buildSec: 280, spend: 0.28, waitMs: 15_000 },
  { id: 'R-106', task: larder(6), workflow: 'collide/review', startMin: 45, buildSec: 1180, reviewSec: null, spend: 1.18, waitMs: null },
  { id: 'R-107', task: larder(7), workflow: 'collide/review', startMin: 50, buildSec: 780, reviewSec: 60, spend: 0.78, waitMs: 45_000 },
  { id: 'R-108', task: larder(8), workflow: 'collide/review', startMin: 55, buildSec: 1500, reviewSec: 210, spend: 1.50, waitMs: 90_000 },
  { id: 'R-109', task: larder(9), workflow: 'collide/quick', startMin: 60, buildSec: 340, spend: 0.34, waitMs: 10_000 },
]

const BUILD_ORDER_DESC = [...NINE_SPECS].sort((a, b) => b.buildSec - a.buildSec).map((spec) => spec.id)
const BUILD_ORDER_ASC = [...BUILD_ORDER_DESC].reverse()

function makeRun(spec: FixtureSpec): RunSummary {
  const started_ms = BASE_MS + spec.startMin * 60_000
  const setupEnd = started_ms + 30_000
  const buildEnd = setupEnd + spec.buildSec * 1000
  const phases: RunSummary['phases'] = [phase('build', setupEnd, buildEnd, spec.spend)]
  let ended_ms = buildEnd
  if (spec.reviewSec !== undefined) {
    if (spec.reviewSec === null) {
      // Declared phase with no span yet.
      phases.push(phase('review', null, null, null))
    } else {
      const reviewEnd = buildEnd + spec.reviewSec * 1000
      phases.push(phase('review', buildEnd, reviewEnd, 0.1))
      ended_ms = reviewEnd
    }
  }
  return {
    id: spec.id,
    board: 'b-larder',
    line: 'main',
    workflow: spec.workflow,
    state: { state: 'ended', outcome: 'done' },
    started_ms,
    ended_ms,
    tasks: [{ key: spec.task, title: spec.task, status: 'ready' }],
    phases,
    warnings: [],
  }
}

/** A tenth run with no build span at all (still in setup), to verify missing values sort last. */
const NO_BUILD_RUN: RunSummary = {
  id: 'R-110',
  board: 'b-larder',
  line: 'main',
  workflow: 'collide/review',
  state: { state: 'running' },
  started_ms: BASE_MS + 75 * 60_000,
  ended_ms: null,
  tasks: [{ key: larder(10), title: larder(10), status: 'ready' }],
  phases: [phase('build', null, null, null)],
  warnings: [],
}

const NINE_RUNS: readonly RunSummary[] = NINE_SPECS.map(makeRun)
const ALL_RUNS: readonly RunSummary[] = [...NINE_RUNS, NO_BUILD_RUN]

const WAIT_MS_BY_RUN = new Map<string, number | null>(
  NINE_SPECS.map((spec) => [spec.id, spec.waitMs ?? null]),
)

const QUEUE_ITEMS: readonly QueueItem[] = [
  {
    id: 'Q-1',
    kind: 'human_phase',
    title: 'Approve build plan',
    run: 'R-110',
    phase: 'build',
    since_ms: BASE_MS + 76 * 60_000,
    answers: ['text'],
    show: [],
    untrusted_input: false,
  },
  {
    id: 'Q-2',
    kind: 'status_check',
    title: 'Unmapped status blocked',
    since_ms: BASE_MS + 77 * 60_000,
    answers: ['dismiss'],
    show: [],
    untrusted_input: false,
  },
]

function makeStore(runs: readonly RunSummary[] = ALL_RUNS, queueItems: readonly QueueItem[] = QUEUE_ITEMS): UiStore {
  const store = createUiStore()
  store.dispatch({
    type: 'user/corpus_loaded',
    corpus: corpusOf(LARDER_TASKS, LARDER_TASKS, { runs, queueItems }),
  })
  return store
}

function call(
  store: UiStore,
  name: string,
  args: unknown,
  runs: readonly RunSummary[] = ALL_RUNS,
  queueItems: readonly QueueItem[] = QUEUE_ITEMS,
): ToolReply {
  const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }
  return answerToolCall(
    store,
    { caller: 'ask-1', message },
    {
      tasks: LARDER_TASKS,
      runs,
      queueItems,
      nowMs: NOW_MS,
      waitMsByRun: WAIT_MS_BY_RUN,
      at: AT,
      ask: (id) => ASKS[id as keyof typeof ASKS] ?? null,
    },
  )
}

const text = (reply: ToolReply) => reply.content[0]?.text ?? ''

describe('query over runs', () => {
  test('returns id, task, status, workflow, start, total and wait seconds, spend, and seconds per phase', () => {
    const store = makeStore()
    const reply = call(store, 'query', { subject: 'runs', filter: { ids: ['R-108', 'R-106', 'R-105', 'R-110'] } })
    expect(reply.isError).toBe(false)
    const result = JSON.parse(text(reply))
    expect(result.total).toBe(4)

    const r108 = result.rows.find((row: { id: string }) => row.id === 'R-108')
    expect(r108).toEqual({
      id: 'R-108',
      task: larder(8),
      status: 'ended',
      workflow: 'collide/review',
      started: new Date(BASE_MS + 55 * 60_000).toISOString(),
      total_seconds: 30 + 1500 + 210,
      wait_seconds: 90,
      spend_usd: 1.6,
      phases: { build: 1500, review: 210 },
    })

    // Declared phase with no span has value null.
    const r106 = result.rows.find((row: { id: string }) => row.id === 'R-106')
    expect(r106.phases).toEqual({ build: 1180, review: null })
    expect(r106.wait_seconds).toBeNull()

    // Workflow without a review phase omits it.
    const r105 = result.rows.find((row: { id: string }) => row.id === 'R-105')
    expect(r105.phases).toEqual({ build: 280 })
    expect('review' in r105.phases).toBe(false)

    // Run with no build span has build: null.
    const r110 = result.rows.find((row: { id: string }) => row.id === 'R-110')
    expect(r110.phases).toEqual({ build: null })
    expect(r110.spend_usd).toBeNull()
  })

  test('filters by status, task, and workflow, and supports fields projection and cursor paging', () => {
    const store = makeStore()
    const quick = JSON.parse(text(call(store, 'query', { subject: 'runs', filter: { workflow: ['collide/quick'] } })))
    expect(quick.rows.map((row: { id: string }) => row.id)).toEqual(['R-105', 'R-109'])

    const byTask = JSON.parse(text(call(store, 'query', { subject: 'runs', filter: { task: [larder(2)] } })))
    expect(byTask.rows.map((row: { id: string }) => row.id)).toEqual(['R-102'])

    const byStatus = JSON.parse(text(call(store, 'query', { subject: 'runs', filter: { status: ['running'] } })))
    expect(byStatus.rows.map((row: { id: string }) => row.id)).toEqual(['R-110'])

    const page1 = JSON.parse(
      text(call(store, 'query', { subject: 'runs', fields: ['id', 'workflow'], limit: 4 })),
    )
    expect(page1).toMatchObject({ total: 10, returned: 4, more: 6 })
    expect(Object.keys(page1.rows[0])).toEqual(['id', 'workflow'])
    const page2 = JSON.parse(
      text(call(store, 'query', { subject: 'runs', fields: ['id', 'workflow'], limit: 4, cursor: page1.next_cursor })),
    )
    const page3 = JSON.parse(
      text(call(store, 'query', { subject: 'runs', fields: ['id', 'workflow'], limit: 4, cursor: page2.next_cursor })),
    )
    expect([...page1.rows, ...page2.rows, ...page3.rows].map((row: { id: string }) => row.id)).toEqual(
      ALL_RUNS.map((run) => run.id),
    )
  })

  test('waitMsByRunFromUsage sums numeric waits and keeps unknown waits null', () => {
    const map = waitMsByRunFromUsage({
      steps: [
        { run: 'R-101', phase: 'build', workflow: 'w', accepted: true, at_ms: 0, first_time: true, phase_first_time: true, wait_ms: 10_000 },
        { run: 'R-101', phase: 'review', workflow: 'w', accepted: true, at_ms: 0, first_time: true, phase_first_time: true, wait_ms: 20_000 },
        { run: 'R-106', phase: 'build', workflow: 'w', accepted: false, at_ms: 0, first_time: false, phase_first_time: false, wait_ms: null },
      ],
      limits: [],
    })
    expect(map.get('R-101')).toBe(30_000)
    expect(map.get('R-106')).toBeNull()
  })
})

describe('set_view on Tracks', () => {
  test('phase:build descending over the nine fixture runs gives the known order', () => {
    const store = makeStore(NINE_RUNS)
    const reply = call(
      store,
      'set_view',
      { surface: 'tracks', title: 'Longest builds', sort: { by: 'phase:build', dir: 'desc' } },
      NINE_RUNS,
    )
    expect(reply.isError).toBe(false)
    const arranged = arrangeTracks(NINE_RUNS, store.get().screen.tracks, { nowMs: NOW_MS, waitMsByRun: WAIT_MS_BY_RUN })
    expect(arranged.map((run) => run.id)).toEqual(BUILD_ORDER_DESC)
    expect(store.get().chips[0]?.statement).toBe('set_view: tracks sorted by phase:build, descending')
  })

  test('a run with no build span sorts last in both descending and ascending order', () => {
    const store = makeStore()
    call(store, 'set_view', { surface: 'tracks', title: 'Longest builds', sort: { by: 'phase:build', dir: 'desc' } })
    const desc = arrangeTracks(ALL_RUNS, store.get().screen.tracks, { nowMs: NOW_MS, waitMsByRun: WAIT_MS_BY_RUN })
    expect(desc.map((run) => run.id)).toEqual([...BUILD_ORDER_DESC, 'R-110'])

    call(store, 'set_view', { surface: 'tracks', title: 'Shortest builds', sort: { by: 'phase:build', dir: 'asc' } })
    const asc = arrangeTracks(ALL_RUNS, store.get().screen.tracks, { nowMs: NOW_MS, waitMsByRun: WAIT_MS_BY_RUN })
    expect(asc.map((run) => run.id)).toEqual([...BUILD_ORDER_ASC, 'R-110'])
  })

  test('takes run filters and a clock window, and Undo restores the prior view', () => {
    const store = makeStore()
    const before = structuredClone(store.get().screen)
    const reply = call(store, 'set_view', {
      surface: 'tracks',
      title: 'Quick morning',
      filter: { workflow: ['collide/quick'] },
      sort: { by: 'total', dir: 'asc' },
      window: { from: '09:35', to: '09:50' },
    })
    expect(reply.isError).toBe(false)
    const arranged = arrangeTracks(ALL_RUNS, store.get().screen.tracks, { nowMs: NOW_MS, waitMsByRun: WAIT_MS_BY_RUN })
    expect(arranged.map((run) => run.id)).toEqual(['R-105'])

    store.dispatch({ type: 'user/undo' })
    expect(store.get().screen).toEqual(before)
  })

  test('refuses an unknown phase name and lists the known ones', () => {
    const store = makeStore()
    const before = store.get()
    const reply = call(store, 'set_view', {
      surface: 'tracks',
      title: 'Bad phase',
      sort: { by: 'phase:deploy', dir: 'desc' },
    })
    expect(reply.isError).toBe(true)
    expect(text(reply)).toContain('unknown sort phase "deploy"; known: build, review')
    expect(store.get()).toBe(before)
  })
})

describe('show_groups bands, highlight, and open', () => {
  test('show_groups draws bands with the active sort value on each row', () => {
    const store = makeStore()
    call(store, 'set_view', { surface: 'tracks', title: 'Longest builds', sort: { by: 'phase:build', dir: 'desc' } })
    const reply = call(store, 'show_groups', {
      surface: 'tracks',
      title: 'Build speed',
      groups: [
        { name: 'Slow', ids: ['R-102', 'R-108'], reason: 'over 20 min of build' },
        { name: 'Fast', ids: ['R-105', 'R-109'], reason: 'under 6 min of build' },
      ],
      rest: 'dim',
    })
    expect(reply.isError).toBe(false)
    expect(text(reply)).toBe('Done. 2 groups, 4 runs; 6 not grouped. The person can undo it.')

    const bands = tracksBandsOf(
      ALL_RUNS,
      store.get().screen.lens.tracks!,
      store.get().screen.tracks.sort,
      { nowMs: NOW_MS, waitMsByRun: WAIT_MS_BY_RUN },
    )
    expect(bands.map((band) => band.name)).toEqual(['Slow', 'Fast', 'Not grouped'])
    // Sorted inside each band by phase:build descending.
    expect(bands[0]?.rows.map((row) => [row.run.id, row.sortValue, row.sortLabel, row.dimmed])).toEqual([
      ['R-108', 1500, '25 min 0 s', false],
      ['R-102', 1380, '23 min 0 s', false],
    ])
    expect(bands[1]?.rows.map((row) => [row.run.id, row.sortValue])).toEqual([
      ['R-109', 340],
      ['R-105', 280],
    ])
    // Missing build span sorts last in Not grouped and shows "—".
    const last = bands[2]?.rows.at(-1)
    expect(last?.run.id).toBe('R-110')
    expect(last?.sortValue).toBeNull()
    expect(last?.sortLabel).toBe('—')
    expect(last?.dimmed).toBe(true)

    // Render OverviewPage via SSR to confirm bands and sort values appear in markup.
    const state = {
      ...initialLoopState(),
      loading: false,
      readAt: NOW_MS,
      boardId: 'b-larder',
      boards: [{ id: 'b-larder', root: '/repo', lines: [{ ref_name: 'main', head: 'abc', default: true }], trusted: true }],
      runs: [...ALL_RUNS],
      items: [...QUEUE_ITEMS],
    }
    const noop = () => {}
    const html = renderToString(
      <OverviewPage
        owner={new FakeOwner()}
        state={state as never}
        actions={{
          refreshBoards: async () => {},
          selectRun: async () => {},
          stopRun: async () => {},
          pauseRun: async () => {},
          resumeRun: async () => {},
          messageAgent: async () => null,
          answerText: async () => null,
          rewind: async () => null,
          revokeHost: async () => {},
          holdChosen: noop,
          followsChosen: () => false,
          setBudget: async () => null,
          setGuardMode: async () => {},
          setPresence: async () => {},
          startRun: async () => null,
          allow: async () => {},
          allowForRun: async () => {},
          allowForPhase: async () => {},
          deny: async () => {},
          proceed: async () => {},
          dismiss: async () => {},
          stopItem: async () => {},
          raiseCap: async () => {},
          refreshSource: async () => {},
          checkStatuses: async () => {},
          keepQuestions: async () => {},
          openContext: async () => {},
        } as never}
        nowMs={NOW_MS}
        filter="all"
        onFilter={noop}
        onShowTasks={noop}
        drawer={null}
        ui={store}
        waitMsByRun={WAIT_MS_BY_RUN}
      />,
    )
    expect(html).toContain('aria-label="Tracks lens: Build speed"')
    expect(html).toContain('over 20 min of build')
    expect(html).toContain('data-sort-value="25 min 0 s"')
    expect(html).toContain('data-sort-value="23 min 0 s"')
    expect(html).toContain('data-dimmed="true"')
  })

  test('highlight and open work on runs and Queue items, and Undo restores state', () => {
    const store = makeStore()
    const hiRun = call(store, 'highlight', { surface: 'tracks', ids: ['R-102', 'R-108'], note: 'slowest' })
    expect(hiRun.isError).toBe(false)
    expect(store.get().screen.highlight.tracks?.ids).toEqual(['R-102', 'R-108'])
    expect(shownChip(store.get())).toBeNull()
    expect(shownTracksChip(store.get())?.statement).toBe('highlight: 2 runs on tracks')

    const hiQueue = call(store, 'highlight', { surface: 'queue', ids: ['Q-2'], note: 'needs review' })
    expect(hiQueue.isError).toBe(false)
    expect(store.get().screen.highlight.queue?.ids).toEqual(['Q-2'])
    expect(shownTracksChip(store.get())?.statement).toBe('highlight: 1 queue item on queue')

    const badQueue = call(store, 'highlight', { surface: 'queue', ids: ['Q-999'] })
    expect(badQueue.isError).toBe(true)
    expect(text(badQueue)).toContain('unknown queue item id Q-999')

    const openRun = call(store, 'open', { surface: 'tracks', id: 'R-108' })
    expect(openRun.isError).toBe(false)
    expect(store.get().screen.surface).toBe('tracks')
    expect(store.get().screen.selection.tracks).toBe('R-108')

    const openItem = call(store, 'open', { surface: 'queue', id: 'Q-2' })
    expect(openItem.isError).toBe(false)
    expect(store.get().screen.surface).toBe('queue')
    expect(store.get().screen.selection.queue).toBe('Q-2')

    store.dispatch({ type: 'user/undo' })
    expect(store.get().screen.surface).toBe('tracks')
    expect(store.get().screen.selection.tracks).toBe('R-108')

    const badOpen = call(store, 'open', { surface: 'queue', id: 'Q-missing' })
    expect(badOpen.isError).toBe(true)
    expect(text(badOpen)).toContain('unknown queue item id Q-missing')
  })
})

describe('saving a Tracks view', () => {
  test('saves with its filter and sort, and drops its clock window', () => {
    const store = makeStore()
    call(store, 'set_view', {
      surface: 'tracks',
      title: 'Morning slow builds',
      filter: { workflow: ['collide/review'], status: ['ended'] },
      sort: { by: 'phase:build', dir: 'desc' },
      window: { from: '09:00', to: '10:30' },
    })
    const chip = store.get().chips[0]!
    const made = savedTracksViewOf(chip, 'Slow builds')
    expect('view' in made).toBe(true)
    if (!('view' in made)) return
    expect(made.droppedWindow).toBe(true)
    expect(made.view).toEqual({
      name: 'Slow builds',
      surface: 'tracks',
      filter: { workflow: ['collide/review'], status: ['ended'] },
      sort: { by: 'phase:build', dir: 'desc' },
    })
    expect('window' in made.view).toBe(false)

    const mem = memoryStore()
    saveTracksView(mem, 'b-larder', made.view)
    const loaded = readSavedTracksViews(mem, 'b-larder')
    expect(loaded).toEqual([made.view])
    expect('window' in loaded[0]!).toBe(false)

    expect(deleteSavedTracksView(mem, 'b-larder', 'Slow builds')).toEqual([])
  })

  test('refuses to save a change that sets only a clock window', () => {
    const store = makeStore()
    call(store, 'set_view', {
      surface: 'tracks',
      title: 'Just now',
      window: { from: '09:15', to: '10:00' },
    })
    const made = savedTracksViewOf(store.get().chips[0]!, 'Morning')
    expect('why' in made).toBe(true)
    if (!('why' in made)) return
    expect(made.why).toContain('only a window')
  })
})
