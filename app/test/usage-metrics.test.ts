// Unit tests for phase cost, usage aggregation, limit pace, and model comparison (ts-0442-er, ts-0562-us, ts-0563-sp).
import { describe, expect, test } from 'vitest'
import {
  type UsageEntryRow,
  aggregateUsage,
  compareModels,
  limitLastsUntilReset,
  summarizePhaseCost,
  summarizeRecordedCalls,
} from '../src/runs/usage.ts'

describe('summarizePhaseCost', () => {
  test('computes tokens, cache hit rate, and labels cost API-equivalent', () => {
    const res = summarizePhaseCost({
      inputTokens: 200,
      outputTokens: 100,
      cacheReadTokens: 800,
      costUsd: 0.42,
      activeMs: 5000,
      waitMs: 2000,
      cpuMs: 300,
      peakMemoryBytes: 1024,
      workspaceBytes: 4096,
    })
    expect(res.totalTokens).toBe(300)
    expect(res.cacheHitRate).toBeCloseTo(0.8)
    expect(res.costLabel).toBe('$0.42 (API-equivalent est.)')
  })

  test('keeps missing metrics null instead of zero', () => {
    const res = summarizePhaseCost({
      inputTokens: null,
      outputTokens: null,
      cacheReadTokens: null,
      costUsd: null,
      activeMs: null,
      waitMs: null,
      cpuMs: null,
      peakMemoryBytes: null,
      workspaceBytes: null,
    })
    expect(res.totalTokens).toBeNull()
    expect(res.cacheHitRate).toBeNull()
    expect(res.costLabel).toBe('unknown (API-equivalent)')
  })
})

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

describe('summarizeRecordedCalls', () => {
  test('sums recorded wire fields and keeps unrecorded metrics null (never zero)', () => {
    const res = summarizeRecordedCalls([
      {
        scope: 'turn',
        quality: 'exact',
        input: 100,
        output: 50,
        cache_read: 300,
        cost: { amount: 0.1, currency: 'USD' },
        model_ms: 800,
        wall_ms: 1000,
      },
      {
        scope: 'turn',
        quality: 'exact',
        input: 200,
        output: 50,
        cache_read: 100,
        cost: { amount: 0.25, currency: 'USD' },
        model_ms: 1500,
        wall_ms: 2000,
      },
    ])
    expect(res.totalTokens).toBe(400)
    expect(res.cacheHitRate).toBeCloseTo(400 / 700)
    expect(res.costLabel).toBe('$0.35 (API-equivalent est.)')
    expect(res.activeMs).toBe(2300)
    expect(res.waitMs).toBe(700)
    expect(res.cpuMs).toBeNull()
    expect(res.peakMemoryBytes).toBeNull()

    const partial = summarizeRecordedCalls([
      { scope: 'turn', quality: 'exact', input: 100, output: 50, model_ms: 800, wall_ms: 1000 },
      { scope: 'turn', quality: 'partial', input: 100, output: 50, model_ms: null, wall_ms: 1000 },
    ])
    expect(partial.totalTokens).toBe(300)
    expect(partial.activeMs).toBeNull()
    expect(partial.waitMs).toBeNull()
  })
})
