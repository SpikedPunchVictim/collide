// The track of a run (ts-0405-fy), driven by made-up streams of summaries: what `run.list` would give at each moment.
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import type { PhaseSummary } from '../src/components/types.ts'
import type { DiffResult, RunSummary } from '../src/loop/types.ts'
import { PhaseDigest } from '../src/runs/PhasePanel.tsx'
import { Track } from '../src/runs/Track.tsx'
import { durationWords, spendOf, trackOf } from '../src/runs/track.ts'

type State = PhaseSummary['instances'][number]['state']['state']

function phase(name: string, states: readonly State[], over: Partial<PhaseSummary> = {}): PhaseSummary {
  return {
    name,
    kind: states.length > 1 ? 'fanout' : 'agent',
    round: 1,
    gate_results: {},
    instances: states.map((state, at) => ({
      id: states.length > 1 ? `reviewer ${'AB'[at]}` : name,
      state: { state } as PhaseSummary['instances'][number]['state'],
    })),
    ...over,
  }
}

function run(phases: PhaseSummary[], over: Partial<RunSummary> = {}): RunSummary {
  return {
    id: 'R-118',
    started_ms: 1_000,
    tasks: [{ key: 'plan:a', status: 'active' }],
    line: 'main',
    workflow: 'collide/review',
    state: { state: 'running' },
    phases,
    warnings: [],
    ...over,
  }
}

const seen = (summary: RunSummary, now: number) =>
  trackOf(summary, now).map((s) => `${s.name}:${s.status}:${s.round}:${s.ms}`)

describe('trackOf', () => {
  test('a run goes from setup to its build phase and ends', () => {
    expect(seen(run([]), 5_000)).toEqual(['setup:running:1:4000'])
    const building = run([phase('build', ['running'], { started_ms: 3_000 })])
    expect(seen(building, 5_000)).toEqual(['setup:done:1:2000', 'build:running:1:2000'])
    const done = run([phase('build', ['ended'], { started_ms: 3_000, ended_ms: 9_000 })], {
      state: { state: 'ended', outcome: 'done' },
      ended_ms: 9_000,
    })
    expect(seen(done, 50_000)).toEqual(['setup:done:1:2000', 'build:done:1:6000'])
  })

  test('a run that fails in setup says so there', () => {
    expect(seen(run([], { state: { state: 'failed' }, ended_ms: 2_000 }), 9_000)).toEqual(['setup:failed:1:1000'])
  })

  test('a fan-out is one step with each agent’s state, and a second round keeps its place', () => {
    // Given to the track as the daemon sorts them: the phase not yet started is first.
    const stream = [
      run([phase('fix', ['pending']), phase('review', ['running', 'running'], { started_ms: 3_000 })]),
      run([phase('fix', ['pending']), phase('review', ['ended', 'running'], { started_ms: 3_000 })]),
      run([
        phase('review', ['ended', 'pending'], { started_ms: 3_000, round: 2 }),
        phase('fix', ['ended'], { started_ms: 4_000, ended_ms: 6_000 }),
      ]),
    ]
    const [first, half, second] = stream.map((each) => trackOf(each, 8_000))
    expect(first!.map((s) => s.name)).toEqual(['setup', 'review', 'fix'])
    expect(half![1]!.status).toBe('running')
    expect(half![1]!.agents.map((a) => `${a.name} ${a.status}`)).toEqual(['reviewer A done', 'reviewer B running'])
    expect([second![1]!.round, second![1]!.status]).toEqual([2, 'running'])
    expect(second![2]!.status).toBe('done')
  })

  test('a failed agent fails its step while the other still works', () => {
    const track = trackOf(run([phase('review', ['failed', 'running'], { started_ms: 2_000 })]), 3_000)
    expect(track[1]!.status).toBe('failed')
  })

  test('spend is each phase’s and adds up to the run’s', () => {
    const track = trackOf(
      run([
        phase('build', ['ended'], { started_ms: 2_000, spend_usd: 1.25 }),
        phase('review', ['running'], { started_ms: 3_000, spend_usd: 0.5 }),
      ]),
      4_000,
    )
    expect(spendOf(track)).toBe(1.75)
    expect(spendOf(trackOf(run([]), 4_000))).toBeNull()
  })

  test('progress goes on the step the run is on, setup included, and not on a run that is over', () => {
    const progress = { done: 3, total: 8 }
    expect(trackOf(run([], { progress }), 2_000)[0]!.progress).toEqual(progress)
    const building = run([phase('build', ['running'], { started_ms: 2_000 })], { progress })
    expect(trackOf(building, 3_000).map((s) => s.progress)).toEqual([null, progress])
    expect(trackOf(run([], { progress, state: { state: 'stopped' } }), 2_000)[0]!.progress).toBeNull()
  })

  test('times are said in the largest two units', () => {
    expect([900, 61_000, 3_720_000].map(durationWords)).toEqual(['0 s', '1 min 1 s', '1 h 2 min'])
  })
})

describe('the drawn track', () => {
  test('a row names its steps, their spend against the cap and the progress', () => {
    const summary = run([phase('build', ['running'], { started_ms: 2_000, spend_usd: 1.5 })], {
      budget_usd: 5,
      progress: { done: 2, total: 4 },
    })
    const html = renderToString(
      <Track
        run={summary}
        nowMs={4_000}
        selected={false}
        openStep={null}
        needsYou={0}
        onPick={() => {}}
        onOpenTask={() => {}}
      />,
    )
    for (const words of ['R-118', 'plan:a', 'setup', 'build', '$1.50 of $5.00', '2 of 4', 'Working']) {
      expect(html).toContain(words)
    }
  })

  test('a digest shows commands, the report and the diff with its folders counted and its lock file listed', () => {
    const diff: DiffResult = {
      base: 'a',
      head: 'b',
      more: 0,
      files: [{ path: 'pnpm-lock.yaml', status: 'modified', additions: 4, deletions: 1 }],
      collapsed: [{ path: 'node_modules', files: 812, bytes: 2_000 }],
    }
    const html = renderToString(
      <PhaseDigest
        phase={phase('build', ['ended'], { gate_results: { tests: 'fail' } })}
        commands={[{ call_id: 'c1', phase: 'build', started_ms: 1, command: 'pnpm test', result: 'failed' }]}
        report="All **done**."
        diff={diff}
        problem={null}
        onOpenFile={() => {}}
      />,
    )
    for (const words of ['pnpm test', 'Failed', 'tests', 'done', 'pnpm-lock.yaml', 'node_modules: 812 files']) {
      expect(html).toContain(words)
    }
  })
})
