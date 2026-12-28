// Unit tests for phase cost, usage aggregation, limit pace, and model comparison (ts-0442-er, ts-0562-us, ts-0563-sp).
import { describe, expect, test } from 'vitest'
import {
  type UsageEntryRow,
  aggregateUsage,
  compareModels,
  limitLastsUntilReset,
  summarizeCost,
} from '../src/runs/usage.ts'

describe('aggregateUsage and limitLastsUntilReset', () => {
  const rows: UsageEntryRow[] = [
    {
      runId: 'r1',
      project: 'alpha',
      epic: 'ep-1',
      workflow: 'collide/quick',
      phase: 'build',
      model: 'm1',
      costUsd: 1.0,
      outputTokens: 200,
      totalTokens: 1000,
      modelTimeMs: 4000,
      waitMs: 500,
      accepted: true,
      acceptedFirstTry: true,
      passedFirstTry: true,
      timestampMs: 1000,
    },
    {
      runId: 'r2',
      project: 'alpha',
      epic: 'ep-1',
      workflow: 'collide/quick',
      phase: 'build',
      model: 'm2',
      costUsd: 2.0,
      outputTokens: 100,
      totalTokens: 500,
      modelTimeMs: null,
      waitMs: 200,
      accepted: false,
      acceptedFirstTry: false,
      passedFirstTry: false,
      timestampMs: 2000,
    },
  ]

  test('aggregates totals including discarded runs in cost per accepted run', () => {
    const summary = aggregateUsage(rows, 'model')
    expect(summary.totalCostUsd).toBe(3.0)
    expect(summary.acceptedRuns).toBe(1)
    expect(summary.acceptedFirstTry).toBe(1)
    expect(summary.costPerAcceptedRun).toBe(3.0)
    expect(summary.waitForPersonMs).toBe(700)
    expect(summary.groups.map((g) => g.key)).toEqual(['m2', 'm1'])
  })

  test('handles empty store and limit pace', () => {
    expect(aggregateUsage([], 'project').totalCostUsd).toBeNull()
    expect(limitLastsUntilReset(0.4, 0.5)).toBe(true)
    expect(limitLastsUntilReset(0.8, 0.5)).toBe(false)
    expect(limitLastsUntilReset(null, 0.5)).toBeNull()
  })
})

describe('compareModels', () => {
  test('computes median tokens/sec excluding null model times and flags < 10 steps ineligible', () => {
    const mk = (i: number, model: string, out: number | null, ms: number | null): UsageEntryRow => ({
      runId: `r-${model}-${i}`,
      project: 'alpha',
      epic: null,
      workflow: 'collide/quick',
      phase: 'build',
      model,
      costUsd: 0.5,
      outputTokens: out,
      totalTokens: out,
      modelTimeMs: ms,
      waitMs: 9000,
      accepted: true,
      acceptedFirstTry: true,
      passedFirstTry: true,
      timestampMs: i,
    })
    const rows = [
      ...Array.from({ length: 10 }, (_, i) => mk(i, 'fast', 100, 2000)),
      mk(1, 'few', 200, 1000),
      mk(2, 'no-time', 100, null),
    ]
    const cmp = compareModels(rows, 'build')
    const fast = cmp.find((c) => c.model === 'fast')!
    const few = cmp.find((c) => c.model === 'few')!
    const noTime = cmp.find((c) => c.model === 'no-time')!
    expect(fast.medianTokensPerSec).toBeCloseTo(50)
    expect(fast.eligibleForBest).toBe(true)
    expect(few.medianTokensPerSec).toBeCloseTo(200)
    expect(few.eligibleForBest).toBe(false)
    expect(noTime.medianTokensPerSec).toBeNull()
  })
})

// A run with known totals. `pnpm dogfood` over the same rows prints $0.3500, input 300, output 100, cache read 400.
const call = { scope: 'turn', quality: 'exact' } as const
const whole = {
  calls: [
    { ...call, phase: 'build', input: 100, output: 50, cache_read: 300, cache_write: 0, cost: { amount: 0.1, currency: 'USD' } },
    { ...call, phase: 'review', input: 200, output: 50, cache_read: 100, cache_write: 0, cost: { amount: 0.25, currency: 'USD' } },
  ],
  phases: [
    { phase: 'build', active_ms: 60_000, wait_ms: 0, cpu_ms: 1500, max_rss_bytes: 2048, workspace_bytes: 10 },
    { phase: 'review', active_ms: 30_000, wait_ms: 6000, cpu_ms: 500, max_rss_bytes: 4096, workspace_bytes: 20 },
  ],
}

describe('summarizeCost', () => {
  test('sums a run with known totals', () => {
    const run = summarizeCost(whole)
    expect(run.costUsd).toEqual({ value: 0.35, atLeast: false })
    expect(run.input.value).toBe(300)
    expect(run.output.value).toBe(100)
    expect(run.cacheRead.value).toBe(400)
    expect(run.cacheHitRate).toBeCloseTo(400 / 700)
    expect(run).toMatchObject({ activeMs: 90_000, waitMs: 6000, cpuMs: 2000, peakMemoryBytes: 4096, workspaceBytes: 20 })
  })

  test('narrows to one phase', () => {
    expect(summarizeCost(whole, 'build')).toMatchObject({ input: { value: 100 }, cpuMs: 1500, peakMemoryBytes: 2048 })
  })

  test('a phase that never started does not blank the totals, and reads unknown itself', () => {
    const record = {
      calls: [],
      phases: [
        { phase: 'build', active_ms: 1000, wait_ms: 0, cpu_ms: 500, max_rss_bytes: 2048, workspace_bytes: 10 },
        { phase: 'review', never_ran: true, workspace_bytes: 30 },
      ],
    }
    expect(summarizeCost(record)).toMatchObject({ activeMs: 1000, waitMs: 0, cpuMs: 500, peakMemoryBytes: 2048, workspaceBytes: 30 })
    expect(summarizeCost(record, 'review')).toMatchObject({ activeMs: null, waitMs: null, cpuMs: null, peakMemoryBytes: null })
  })

  test('counts the wait of a phase stopped before it started', () => {
    const held = { phase: 'review', never_ran: true, wait_ms: 4000 }
    expect(summarizeCost({ calls: [], phases: [held] })).toMatchObject({ waitMs: 4000, activeMs: null })
    const built = { phase: 'build', active_ms: 1000, wait_ms: 500, cpu_ms: 500, max_rss_bytes: 2048 }
    expect(summarizeCost({ calls: [], phases: [built, held] })).toMatchObject({ waitMs: 4500, activeMs: 1000, cpuMs: 500 })
  })

  test('never reads a wait that was not measured as zero', () => {
    const phases = [{ phase: 'build', active_ms: 1000, wait_ms: 0 }, { phase: 'review' }]
    expect(summarizeCost({ calls: [], phases }).waitMs).toBeNull()
  })

  test('keeps a missing part unknown or a floor, never zero', () => {
    const cost = summarizeCost({
      calls: [
        { ...call, phase: 'build', input: 100, cost: { amount: 0.1, currency: 'USD' } },
        { phase: 'build', scope: 'step', quality: 'partial', input: 7 },
      ],
      phases: [{ phase: 'build', active_ms: 1000 }, { phase: 'review' }],
    })
    expect(cost.costUsd).toEqual({ value: 0.1, atLeast: true })
    expect(cost.input).toEqual({ value: 100, atLeast: true })
    expect(cost.output).toEqual({ value: null, atLeast: false })
    expect(cost).toMatchObject({ cacheHitRate: null, activeMs: null, waitMs: null, cpuMs: null, peakMemoryBytes: null, workspaceBytes: null })
  })
})
