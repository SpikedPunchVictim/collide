// Unit tests for the run pages (ts-0319-wy, ts-0543-rt): the loop's multi-run and launch actions, the Overview drawn to
// text, LaunchDialog, DrawerView's launch button, and the count on the Overview's button.
import { renderToString } from 'react-dom/server'
import { describe, expect, test, vi } from 'vitest'
import { DrawerView } from '../src/drawer/DrawerView.tsx'
import { loadTasks } from '../src/tasks/load.ts'
import { Frame } from '../src/frame/Frame.tsx'
import { createLoop } from '../src/loop/loop.ts'
import { initialLoopState, type LoopState } from '../src/loop/state.ts'
import type { QueueItem, RunSummary } from '../src/loop/types.ts'
import { FakeOwner } from '../src/owner/fake.ts'
import { LaunchDialog } from '../src/runs/LaunchDialog.tsx'
import { RunDetail } from '../src/runs/RunDetail.tsx'
import { Overview, type RunActions } from './support/run-pages.tsx'
import { drawerWorld, task } from './support/tasks-world.ts'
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

describe('the Overview', () => {
  test("a run that comes with its task's title shows it from the first draw", () => {
    const run = sampleRun({ tasks: [{ key: 'plan:ts-0319-wy', status: 'active', title: 'Show many runs at once' }] })
    const state = { ...initialLoopState(), runs: [run] }
    const html = renderToString(<Overview state={state} actions={{} as RunActions} nowMs={1_000} />)
    expect(html).toContain('Show many runs at once')
    expect(html).not.toContain('plan:ts-0319-wy')
  })

  // Drawn to text, so no action is called.
  const actions = {} as RunActions
  const read: LoopState = { ...initialLoopState(), loading: false }
  const show = (state: LoopState, onTrust: (() => void) | null = null) =>
    renderToString(<Overview state={state} actions={actions} nowMs={1_000} onTrust={onTrust} />)
  const following = (run: RunSummary, items: readonly QueueItem[]): LoopState => ({
    ...read,
    boardId: 'b-1',
    runs: [run],
    run,
    followed: { run: run.id, board: 'b-1', task: 'plan:ts-0319-wy', prompt: 'Wire Stage 9a' },
    items: [...items],
  })

  test('with no run it says how to start one, on the Tasks page or here', () => {
    const html = show(read)
    expect(html).toContain('Nothing needs you')
    expect(html).toContain('Nothing has run yet.')
    expect(html).toContain('Open Tasks')
    expect(html).toContain('New quick prompt')
  })

  test('nothing is said to be clear before it was read', () => {
    for (const html of [
      show({ ...read, loading: true }),
      show({ ...read, connection: 'lost' }),
      show({ ...read, problem: 'the daemon did not answer' }),
      show(read, () => {}),
    ]) {
      expect(html).not.toContain('Nothing needs you')
    }
    expect(show({ ...read, problem: 'the daemon did not answer' })).toContain('the daemon did not answer')
    expect(show(read, () => {})).toContain('Review and trust')
  })

  test('a live run shows its workflow, its round, what waits and a way to stop it', () => {
    const run = sampleRun()
    const html = show(following(run, [sampleReviewItem(run.id)]))
    for (const words of ['1 waiting for you', 'Stop the run']) expect(html).toContain(words)
    const steps = show(following(run, []))
    for (const words of ['collide/review', 'review · round 2']) expect(steps).toContain(words)
  })

  test('a review of another run is counted, and not opened: its changes were not read', () => {
    const html = show(following(sampleRun({ id: 'r-new' }), [sampleReviewItem('r-old')]))
    expect(html).toContain('1 waiting for you')
    expect(html).not.toContain('Accept the run')
  })

  test('the review of the run that is followed has Accept, Send back and Discard', () => {
    const run = sampleRun({ state: { state: 'ended', outcome: 'done' } })
    const html = show(following(run, [sampleReviewItem(run.id)]))
    for (const words of ['Accept the run', 'Send back', 'Discard the run']) expect(html).toContain(words)
    expect(html).not.toContain('Stop the run')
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
    const data = await loadTasks(world.owner, 'b-alpha', null)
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

  test('the button of the Overview has the count of what waits on every page', async () => {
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
      tasks: <p>field</p>,
      planning: <p>planning</p>,
      comms: <p>comms</p>,
      settings: () => <p>settings</p>,
      overview: <p>the overview</p>,
      queueCount: 3,
    }
    const tasksHtml = renderToString(<Frame {...base} tab="tasks" />)
    expect(tasksHtml).toContain('>3<')
    expect(tasksHtml).not.toContain('the overview')
    expect(renderToString(<Frame {...base} tab="overview" />)).toContain('the overview')
  })

  test('RunDetail does not mount TerminalPane when a phase with take_over is no longer running', () => {
    const owner = new FakeOwner()
    const actions = {
      rewind: async () => {},
      revokeHost: async () => {},
      messageAgent: async () => null,
      answerText: async () => null,
    }
    const endedRun = sampleRun({
      state: { state: 'ended', outcome: 'done' },
      phases: [
        {
          name: 'review',
          kind: 'agent',
          round: 1,
          instances: [{ id: 'i-1', state: { state: 'ended' } }],
          gate_results: {},
          take_over: { state: 'detached' },
        },
      ],
    })
    const baseState: LoopState = { ...initialLoopState(), run: endedRun }
    const followed = { follow: () => {}, unfollow: () => {}, state: 'idle' as const } as never

    const endedHtml = renderToString(
      <RunDetail
        owner={owner}
        state={baseState}
        run={endedRun}
        followed={followed}
        step="review"
        part="workflow"
        actions={actions}
      />,
    )
    expect(endedHtml).not.toContain('Opening the terminal')
    expect(endedHtml).not.toContain('Take-over detached')
    expect(endedHtml).not.toContain('Take over')

    const runningRun = sampleRun({
      state: { state: 'running' },
      phases: [
        {
          name: 'review',
          kind: 'agent',
          round: 1,
          instances: [{ id: 'i-1', state: { state: 'running' } }],
          gate_results: {},
          take_over: { state: 'detached' },
        },
      ],
    })
    const runningHtml = renderToString(
      <RunDetail
        owner={owner}
        state={{ ...initialLoopState(), run: runningRun }}
        run={runningRun}
        followed={followed}
        step="review"
        part="workflow"
        actions={actions}
      />,
    )
    expect(runningHtml).toContain('Opening the terminal')
  })
})
