// Unit tests for Stage 9a/9b run UI surfaces (ts-0319-wy): LoopController multi-run/launch actions, TracksPage,
// QueuePage, LaunchDialog, DrawerView launch button, and Frame tracks/queue wiring.
import { renderToString } from 'react-dom/server'
import { describe, expect, test, vi } from 'vitest'
import { DrawerView } from '../src/drawer/DrawerView.tsx'
import { loadField } from '../src/field/load.ts'
import { Frame } from '../src/frame/Frame.tsx'
import { createLoop } from '../src/loop/loop.ts'
import { initialLoopState, type LoopState } from '../src/loop/state.ts'
import type { QueueItem, RunSummary } from '../src/loop/types.ts'
import { FakeOwner } from '../src/owner/fake.ts'
import { LaunchDialog } from '../src/runs/LaunchDialog.tsx'
import { QueuePage } from '../src/runs/QueuePage.tsx'
import { TracksPage } from '../src/runs/TracksPage.tsx'
import { drawerWorld, task } from './support/field-world.ts'
import { twoBoards } from './support/worlds.ts'

function sampleRun(over: Partial<RunSummary> = {}): RunSummary {
  return {
    id: 'run-1',
    started_ms: 1_000,
    tasks: [{ key: 'plan:ts-0319-wy', status: 'active' }],
    line: 'main',
    workflow: 'collide/review',
    state: { state: 'running' },
    phases: [
      {
        name: 'review',
        kind: 'agent',
        round: 2,
        instances: [{ id: 'i-1', state: { state: 'running' } }],
        gate_results: {},
      },
    ],
    warnings: [],
    ...over,
  }
}

function sampleReviewItem(run = 'run-1'): QueueItem {
  return {
    id: `${run}-review`,
    kind: 'review',
    run,
    task: 'plan:ts-0319-wy',
    since_ms: 1_000,
    title: 'The agent finished and its changes are ready to review',
    untrusted_input: false,
    show: [],
    answers: ['accept', 'reprompt', 'discard'],
  }
}

describe('LoopController Stage 9a actions', () => {
  test('populates runs from run.list, selects a run, stops a run, and launches a board task', async () => {
    const owner = new FakeOwner()
    const run1 = sampleRun({ id: 'run-1' })
    const run2 = sampleRun({ id: 'run-2', tasks: [{ key: 'plan:ts-0320-zv', status: 'active' }] })
    const stopped: string[] = []
    const startedParams: unknown[] = []

    owner.handle('board.list', () => ({
      boards: [{ id: 'b-1', root: '/repo', lines: [], last_opened_ms: 1 }],
    }))
    owner.handle('daemon.agent_versions', () => ({ agents: [] }))
    owner.handle('queue.list', () => ({ items: [] }))
    owner.handle('run.list', () => ({ runs: [run2, run1] }))
    owner.handle('run.get', ({ run }) => ({
      summary: run === 'run-1' ? run1 : run2,
      snapshot_commit: 'abc',
      launch: {},
      implementations: {},
      rounds: {},
      fingerprint: {},
      annotations: [],
    }))
    owner.handle('run.record', ({ run }) => ({
      run,
      state: { state: 'running' },
      presence: 'present',
      wall_ms: 1000,
      tool_calls: 0,
      decisions: [],
      held_hosts: [],
      calls: [],
      warnings: [],
      env_removed: [],
      env_blanked: [],
      ref_findings: [],
      allowed_hosts: [],
      allowed_hosts_problems: [],
    }))
    owner.handle('run.guard', () => ({
      guard_mode: 'contained',
      source: 'default',
      presence: 'present',
      flags: [],
    }))
    owner.handle('task.get', () => ({
      task: null,
      runs: [],
      ambiguous: [],
      collisions: [],
      copies: [],
      links: [],
    }))
    owner.handle('run.stop', ({ run }) => {
      stopped.push(run)
      return { state: { state: 'stopped' }, signalled: 1, survivors: [] }
    })
    owner.handle('run.start', (params) => {
      startedParams.push(params)
      if (params.workflow === 'collide/bad') {
        return { outcome: 'refused', problems: [{ message: 'unknown workflow' }] }
      }
      return { outcome: 'started', run: 'run-1' }
    })

    const loop = createLoop(owner)
    await loop.open()
    await loop.idle()

    expect(loop.getState().runs.map((r) => r.id)).toEqual(['run-2', 'run-1'])
    expect(loop.getState().run?.id).toBe('run-2')

    await loop.selectRun('run-1')
    expect(loop.getState().run?.id).toBe('run-1')

    await loop.stopRun('run-1')
    expect(stopped).toEqual(['run-1'])
    expect(loop.getState().notice).toContain('Stopped run-1')

    const refused = await loop.launchTask({
      board: 'b-1',
      task: 'plan:ts-0319-wy',
      workflow: 'collide/bad',
    })
    expect(refused.started).toBeNull()
    expect(refused.problems).toEqual(['unknown workflow'])

    const ok = await loop.launchTask({
      board: 'b-1',
      task: 'plan:ts-0319-wy',
      workflow: 'collide/review',
      budgetUsd: 5,
      guardMode: 'contained',
    })
    expect(ok.started).toBe('run-1')
    expect(startedParams[1]).toMatchObject({
      board: 'b-1',
      tasks: ['plan:ts-0319-wy'],
      workflow: 'collide/review',
      budget_usd: 5,
      guard_mode: 'contained',
    })
    loop.close()
  })
})

describe('TracksPage', () => {
  const noopActions = {
    setBudget: vi.fn(),
    setGuardMode: vi.fn(),
    setPresence: vi.fn(),
    startRun: vi.fn(async () => true),
    selectRun: vi.fn(async () => {}),
    stopRun: vi.fn(async () => {}),
    revokeHost: vi.fn(async () => {}),
    rewind: vi.fn(async () => {}),
    dismissRefusal: vi.fn(),
  }

  test('shows an empty state when no runs exist', () => {
    const html = renderToString(
      <TracksPage filter="all" onFilter={() => {}} state={initialLoopState()} actions={noopActions} nowMs={1_000} onShowField={() => {}} />,
    )
    expect(html).toContain('No runs on this board yet')
    expect(html).toContain('Go to Field')
  })

  test('lists runs with workflow, round badge, waiting badge and stop control for live runs', () => {
    const run = sampleRun()
    const state: LoopState = {
      ...initialLoopState(),
      loading: false,
      boardId: 'b-1',
      runs: [run],
      run,
      followed: { run: run.id, board: 'b-1', task: 'plan:ts-0319-wy', prompt: 'Wire Stage 9a' },
      items: [sampleReviewItem(run.id)],
    }
    const html = renderToString(
      <TracksPage filter="all" onFilter={() => {}} state={state} actions={noopActions} nowMs={1_000} onShowQueue={() => {}} />,
    )
    expect(html).toContain('plan:ts-0319-wy')
    expect(html).toContain('collide/review')
    expect(html).toContain('review · round 2')
    expect(html).toContain('1 waiting')
    expect(html).toContain('Stop run')
    expect(html).toContain('Answer in Queue (1)')
  })
})

describe('QueuePage', () => {
  const noopActions = {
    allowOnce: vi.fn(async () => {}),
    deny: vi.fn(async () => {}),
    allowHostForRun: vi.fn(async () => {}),
    allowHostForPhase: vi.fn(async () => {}),
    denyHost: vi.fn(async () => {}),
    revokeHost: vi.fn(async () => {}),
    rewind: vi.fn(async () => {}),
    accept: vi.fn(async () => {}),
    acceptLeavingPrivate: vi.fn(async () => {}),
    keepAndAccept: vi.fn(async () => {}),
    cancelAccept: vi.fn(),
    keepFollowUp: vi.fn(async () => {}),
    dismiss: vi.fn(async () => {}),
    retry: vi.fn(async () => {}),
    reprompt: vi.fn(async () => {}),
    discard: vi.fn(async () => {}),
    keep: vi.fn(),
    pickFile: vi.fn(async () => {}),
    openItem: vi.fn(async () => {}),
    dismissRefusal: vi.fn(),
    refreshBoards: vi.fn(async () => {}),
  }

  test('renders clear empty state when queue has no items', () => {
    const html = renderToString(
      <QueuePage
        state={{ ...initialLoopState(), loading: false }}
        actions={noopActions}
        onShowTracks={() => {}}
        onShowField={() => {}}
      />,
    )
    expect(html).toContain('Queue is clear')
    expect(html).toContain('Open Field')
    expect(html).toContain('Open Tracks')
  })

  test('an empty queue is only called clear once it was read', () => {
    const read: LoopState = { ...initialLoopState(), loading: false }
    const show = (state: LoopState, onTrust: (() => void) | null = null) =>
      renderToString(<QueuePage state={state} actions={noopActions} onTrust={onTrust} />)
    for (const html of [
      show({ ...read, loading: true }),
      show({ ...read, connection: 'lost' }),
      show({ ...read, problem: 'the daemon did not answer' }),
      show(read, () => {}),
    ]) {
      expect(html).not.toContain('Queue is clear')
      expect(html).not.toContain('Nothing waiting on you')
    }
    expect(show({ ...read, problem: 'the daemon did not answer' })).toContain('the daemon did not answer')
    expect(show(read, () => {})).toContain('Review and trust')
  })

  test("a review of a run that is not the one followed is listed, not opened: its changes were not read", () => {
    const working = sampleRun({ id: 'r-new' })
    const state: LoopState = {
      ...initialLoopState(),
      loading: false,
      run: working,
      followed: { run: working.id, board: 'b-1', task: 'plan:ts-0319-wy', prompt: null },
      items: [sampleReviewItem('r-old')],
    }
    const html = renderToString(<QueuePage state={state} actions={noopActions} />)
    expect(html).toContain('Open the run')
    expect(html).not.toContain('Accept the run')
  })

  test('renders waiting review item with accept, reprompt and discard actions', () => {
    const run = sampleRun({ state: { state: 'ended', outcome: 'done' } })
    const state: LoopState = {
      ...initialLoopState(),
      loading: false,
      run,
      followed: { run: run.id, board: 'b-1', task: 'plan:ts-0319-wy', prompt: 'Wire Stage 9a' },
      items: [sampleReviewItem(run.id)],
      diff: {
        base: 'abc1234',
        head: 'def5678',
        files: [{ path: 'app/src/App.tsx', status: 'modified', additions: 10, deletions: 2 }],
        collapsed: [],
        more: 0,
      },
    }
    const html = renderToString(<QueuePage state={state} actions={noopActions} />)
    expect(html).toContain('The agent finished and its changes are ready to review')
    expect(html).toContain('app/src/App.tsx')
    expect(html).toContain('Accept')
    expect(html).toContain('Discard')
  })
})

describe('LaunchDialog and DrawerView launch entry', () => {
  test('LaunchDialog renders workflow options, budget, guard mode and Start run action', () => {
    const owner = new FakeOwner()
    const html = renderToString(
      <LaunchDialog
        owner={owner}
        boardId="b-1"
        task={{ key: 'plan:ts-0319-wy', title: 'Stage 9a/9b minimal slice', status: 'ready' }}
        defaultBudget="5"
        defaultGuardMode="contained"
        defaultPresence="present"
        onLaunch={async () => ({ started: 'run-1', problems: [] })}
        onClosed={() => {}}
      />,
    )
    expect(html).toContain('Launch run')
    expect(html).toContain('plan:ts-0319-wy')
    expect(html).toContain('collide/quick')
    expect(html).toContain('collide/review')
    expect(html).toContain('Start run')
  })

  test('DrawerView shows Launch the task… only on ready tasks when onLaunch is provided', async () => {
    const readyTask = task('plan:ts-1', 'Ready task', 'ready', 'ready')
    const doneTask = task('plan:ts-2', 'Done task', 'done', 'done')
    const world = drawerWorld()
    const data = await loadField(world.owner, 'b-alpha', null)
    const base = {
      got: null,
      problem: null,
      data,
      board: null,
      now: 1_000,
      shut: [],
      changes: null,
      onFlip: () => {},
      onOpenTask: () => {},
      onOpenFile: () => {},
      onClose: () => {},
    }
    const withLaunch = renderToString(<DrawerView {...base} shown={readyTask} onLaunch={() => {}} />)
    expect(withLaunch).toContain('Launch the task…')

    const onDone = renderToString(<DrawerView {...base} shown={doneTask} onLaunch={() => {}} />)
    expect(onDone).not.toContain('Launch the task…')

    const withoutHandler = renderToString(<DrawerView {...base} shown={readyTask} />)
    expect(withoutHandler).not.toContain('Launch the task…')
  })

  test('Frame renders live tracks, queue and queueCount badge when provided', async () => {
    const { boards } = await twoBoards().owner.rpc('board.list')
    const base = {
      onTab: () => {},
      settingsOpen: false,
      onSettingsOpen: () => {},
      boards,
      boardId: boards[0]!.id,
      folderProblems: [],
      onChooseBoard: () => {},
      onOpenFolder: async () => {},
      field: <p>field</p>,
      planning: <p>planning</p>,
      settings: () => <p>settings</p>,
      tracks: <p>live tracks surface</p>,
      queue: <p>live queue surface</p>,
      queueCount: 3,
    }
    const tracksHtml = renderToString(<Frame {...base} tab="tracks" />)
    expect(tracksHtml).toContain('live tracks surface')
    expect(tracksHtml).toContain('>3<')

    const queueHtml = renderToString(<Frame {...base} tab="queue" />)
    expect(queueHtml).toContain('live queue surface')
  })
})
