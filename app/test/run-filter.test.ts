// Which runs each choice of the Tracks filter lists (ts-0532-rf).
import { describe, expect, test } from 'vitest'
import type { RunSummary } from '../src/loop/types.ts'
import { type RunFilter, runsShown } from '../src/runs/runFilter.ts'

const STATES: RunSummary['state'][] = [
  { state: 'running' },
  { state: 'paused', cause: 'ask_human' },
  { state: 'integrating' },
  { state: 'ended', outcome: 'done' },
  { state: 'failed' },
  { state: 'stopped' },
]

describe('runsShown', () => {
  const shown = (filter: RunFilter) => runsShown(STATES.map((state) => ({ state })), filter).map((run) => run.state.state)

  test('running holds every run that is not over, a paused one too', () => {
    expect(shown('running')).toEqual(['running', 'paused', 'integrating'])
  })

  test('finished holds the runs that ended, failed or were stopped', () => {
    expect(shown('finished')).toEqual(['ended', 'failed', 'stopped'])
  })

  test('all holds every run, in the order given', () => {
    expect(shown('all')).toEqual(STATES.map((each) => each.state))
  })
})
