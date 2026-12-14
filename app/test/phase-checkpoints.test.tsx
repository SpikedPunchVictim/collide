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

  test('renders per-phase commit ranges and disables rewind while run is active', () => {
    const runningHtml = renderToString(
      <PhaseCheckpoints run={runWithCheckpoints({ state: 'running' })} onRewind={async () => {}} />,
    )
    expect(runningHtml).toContain('Phase checkpoints')
    expect(runningHtml).toContain('1111111..2222222')
    expect(runningHtml).toContain('2222222..3333333')
    expect(runningHtml).toContain('fix · r2')
    expect(runningHtml).toContain('disabled=""')

    const endedHtml = renderToString(
      <PhaseCheckpoints
        run={runWithCheckpoints({ state: 'ended', outcome: 'done' })}
        onRewind={async () => {}}
      />,
    )
    expect(endedHtml).toContain('Rewind here')
    expect(endedHtml).not.toContain('disabled=""')
  })
})
