import type { RunSummary } from '../loop/types.ts'

export type RunFilter = 'all' | 'running' | 'finished'

/** A run is over when it ended, failed or was stopped. One that is paused or waits for a person is not. */
export function runIsOver(run: Pick<RunSummary, 'state'>): boolean {
  return ['ended', 'failed', 'stopped'].includes(run.state.state)
}

export function runsShown<Run extends Pick<RunSummary, 'state'>>(runs: readonly Run[], filter: RunFilter): Run[] {
  return runs.filter((run) => filter === 'all' || runIsOver(run) === (filter === 'finished'))
}
