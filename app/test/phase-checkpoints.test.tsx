// Unit tests for Tracks phase checkpoints and rewind controls (ts-0328-ev).
import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import { PhaseCheckpoints, shortSha } from '../src/runs/PhaseCheckpoints.tsx'
import type { RunSummary } from '../src/loop/types.ts'

function runWithCheckpoints(state: RunSummary['state']): RunSummary {
  return {
    id: 'run-7',
    started_ms: 1_000,
    tasks: [{ key: 'plan:ts-0328-ev', status: 'review' }],
    line: 'main',
    workflow: 'collide/review',
    state,
    phases: [
      {
        name: 'build',
        kind: 'agent',
        round: 1,
        start_head: '1111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
        end_head: '2222222bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',
        instances: [{ id: 'i-1', state: { state: 'ended' } }],
        gate_results: {},
      },
      {
        name: 'fix',
        kind: 'agent',
        round: 2,
        start_head: '2222222bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',
        end_head: '3333333ccccccccccccccccccccccccccccccccc',
        instances: [{ id: 'i-2', state: { state: 'ended' } }],
        gate_results: {},
      },
    ],
    warnings: [],
  }
}

describe('PhaseCheckpoints', () => {
  test('formats short commit SHAs cleanly', () => {
    expect(shortSha('1111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa')).toBe('1111111')
    expect(shortSha(null)).toBe('—')
  })

  test('offers rewind only while the run is paused', () => {
    const html = (state: RunSummary['state']) =>
      renderToString(<PhaseCheckpoints run={runWithCheckpoints(state)} onRewind={async () => {}} />)
    const running = html({ state: 'running' })
    expect(running).toContain('Phase checkpoints')
    expect(running).toContain('1111111..2222222')
    expect(running).toContain('2222222..3333333')
    expect(running).toContain('fix · r2')
    expect(running).not.toContain('Rewind here')
    expect(html({ state: 'ended', outcome: 'done' })).not.toContain('Rewind here')
    expect(html({ state: 'paused', cause: 'ask_human' })).toContain('Rewind here')
  })

  test('says how to get back after a rewind', () => {
    const html = renderToString(
      <PhaseCheckpoints
        run={runWithCheckpoints({ state: 'paused', cause: 'ask_human' })}
        rewound={{ commit: '2222222bbbbbbb', restore: 'git reset --hard refs/collide/rewind/r/1' }}
      />,
    )
    expect(html).toContain('git reset --hard refs/collide/rewind/r/1')
  })
})
