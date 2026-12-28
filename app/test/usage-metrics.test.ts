// Unit tests for phase cost, usage aggregation, limit pace, and model comparison (ts-0442-er, ts-0562-us, ts-0563-sp).
import { describe, expect, test } from 'vitest'
import {
  type UsageStep,
  aggregateUsage,
  compareModels,
  costToday,
  limitLastsUntilReset,
  sortModels,
  limitPace,
  summarizeCost,
  tightestLimit,
} from '../src/runs/usage.ts'

const NOW = new Date(2026, 11, 28, 12, 0).getTime()
const at = (day: number, hour = 9) => new Date(2026, 11, day, hour).getTime()
const step = (over: Partial<UsageStep>): UsageStep => ({
  run: 'r1',
  workflow: 'collide/quick',
  phase: 'build',
  accepted: false,
  first_time: false,
  phase_first_time: true,
  at_ms: at(28),
  ...over,
})
const read = (steps: UsageStep[], range: 1 | 7 = 7, by: 'model' | 'project' | 'epic' = 'model') =>
  aggregateUsage(steps, { by, measure: 'cost', range, nowMs: NOW })

describe('aggregateUsage', () => {
  const steps = [
    step({ model: 'm1', board: 'a', epic: 'ep-1', cost_usd: 1, tokens: 1000, accepted: true, first_time: true }),
    step({ model: 'm1', board: 'a', epic: 'ep-1', agent_ms: 4000, wait_ms: 500, accepted: true, first_time: true }),
    step({ run: 'r2', model: 'm2', board: 'b', cost_usd: 2, tokens: 500, wait_ms: 200 }),
    step({ run: 'r0', model: 'm1', cost_usd: 8, at_ms: at(20) }),
  ]

  test('counts thrown away runs in the cost per accepted run, and sets the period before beside it', () => {
    const report = read(steps)
    expect(report.totals).toMatchObject({ accepted: 1, firstTime: 1, costPerAccepted: 3, waitMs: 700, agentMs: 4000 })
    expect(report.totals.cost).toEqual({ value: 3, atLeast: false })
    expect(report.before.cost.value).toBe(8)
    expect(report.groups.map((g) => g.key)).toEqual(['m2', 'm1'])
  })

  test('adds the columns and the groups up to the totals in every grouping', () => {
    for (const by of ['model', 'project', 'epic'] as const) {
      const report = read(steps, 7, by)
      expect(report.columns.reduce((sum, c) => sum + (c.total ?? 0), 0)).toBe(3)
      expect(report.groups.reduce((sum, g) => sum + (g.cost.value ?? 0), 0)).toBe(3)
    }
  })

  test('splits a run across midnight by when each figure was recorded', () => {
    const across = [step({ cost_usd: 1, at_ms: at(27, 23) }), step({ cost_usd: 2, at_ms: at(28, 0) })]
    expect(read(across, 1).totals.cost.value).toBe(2)
    expect(read(across, 1).before.cost.value).toBe(1)
    expect(read(across).columns.map((c) => c.total)).toEqual([null, null, null, null, null, 1, 2])
  })

  test('never reads a cost that was not reported as zero', () => {
    expect(read([step({})]).totals.cost).toEqual({ value: null, atLeast: false })
    expect(read([step({ cost_usd: 1 }), step({ run: 'r2' })]).totals.cost).toEqual({ value: 1, atLeast: true })
    expect(costToday([step({})], NOW)).toBeNull()
  })

  test('reads an empty store as missing', () => {
    const report = read([])
    expect(report.totals).toMatchObject({ runs: 0, accepted: 0, costPerAccepted: null, waitMs: null })
    expect(report.groups).toEqual([])
  })

  test('counts acceptance once in the merge period without falsely flagging atLeast cost (r3-A-1)', () => {
    const rows = [
      step({ run: 'r-span', cost_usd: 5, at_ms: at(27, 23) }),
      step({ run: 'r-span', accepted: true, first_time: true, at_ms: at(28, 1) }),
      step({ run: 'r-today', cost_usd: 2, at_ms: at(28, 2) }),
    ]
    const today = read(rows, 1)
    expect(today.totals).toMatchObject({ accepted: 1, firstTime: 1, cost: { value: 2, atLeast: false } })
    expect(today.before).toMatchObject({ accepted: 0, firstTime: 0, cost: { value: 5, atLeast: false } })
  })
})

describe('limits', () => {
  // Half of the five hours gone when it was reported.
  const limit = (used: number, window = 'five_hour') => ({
    agent: 'Claude',
    window,
    used,
    resets_ms: NOW + 2.5 * 3_600_000,
    at_ms: NOW,
  })

  test('says whether a limit lasts until its reset, and guesses no window it does not know', () => {
    expect(limitPace(limit(0.4))).toEqual({ name: 'Claude 5-hour limit', lasts: true })
    expect(limitPace(limit(0.8)).lasts).toBe(false)
    expect(limitPace(limit(0.8, 'overage')).lasts).toBeNull()
    expect(limitLastsUntilReset(null, 0.5)).toBeNull()
  })

  test('takes the one that runs out early as the tightest', () => {
    expect(tightestLimit([limit(0.9, 'overage'), limit(0.8)])?.window).toBe('five_hour')
    expect(tightestLimit([])).toBeNull()
  })
})

describe('compareModels', () => {
  const now = 1_800_000_000_000
  const mk = (run: string, model: string, more: Partial<UsageStep>): UsageStep =>
    step({ run, model, at_ms: now, phase_first_time: true, ...more })
  const by = (rows: UsageStep[], model: string) => compareModels(rows, 'build', 7, now).find((c) => c.model === model)!

  test('takes the usual speed and its normal range from the steps that have a model time', () => {
    const rows = [
      ...[10, 20, 30, 40, 50].map((speed) => mk(`r${speed}`, 'm', { speed_tokens: speed * 2, model_ms: 2000 })),
      mk('untimed', 'm', { output_tokens: 9000 }),
      mk('zero', 'm', { speed_tokens: 9000, model_ms: 0 }),
    ]
    expect(by(rows, 'm').speed).toEqual({ usual: 30, low: 14, high: 46 })
    expect(by(rows, 'm').steps).toBe(7)
  })

  test('says a figure no agent reported is missing', () => {
    const row = by([mk('a', 'quiet', {})], 'quiet')
    expect(row).toMatchObject({ speed: null, firstAnswerMs: null, stepMs: null, stepCostUsd: null })
  })

  test('adds a step up from its rows and counts a merge for every phase of the run', () => {
    const rows = [
      mk('a', 'm', { cost_usd: 1, first_ms: 800 }),
      mk('a', 'm', { agent_ms: 60_000 }),
      mk('a', 'm', { cost_usd: 2, first_ms: 1200 }),
      mk('a', 'other', { phase: 'review', accepted: true }),
      mk('b', 'm', { cost_usd: 5 }),
    ]
    expect(by(rows, 'm')).toMatchObject({ steps: 2, stepCostUsd: 4, stepMs: 60_000, firstAnswerMs: 1000, passRate: 0.5 })
  })

  test.each([
    ['merge', { accepted: true }],
    ['wait', { wait_ms: 5000 }],
  ])('counts no step for a %s row of a run that did no work in the range', (_, marker) => {
    const rows = [mk('a', 'm', { at_ms: now - 30 * 86_400_000, cost_usd: 1 }), mk('a', 'm', marker)]
    expect(compareModels(rows, 'build', 1, now)).toEqual([])
  })

  test('counts a run with work in the range as passed by its merge row', () => {
    const rows = [mk('a', 'm', { agent_ms: 1000, wait_ms: 500 }), mk('a', 'm', { accepted: true })]
    expect(compareModels(rows, 'build', 1, now)).toMatchObject([{ steps: 1, stepMs: 1000, passRate: 1 }])
  })

  test('never calls a model with fewer than ten steps best', () => {
    const many = (model: string, n: number, ms: number) =>
      Array.from({ length: n }, (_, i) => mk(`${model}-${i}`, model, { speed_tokens: 100, model_ms: ms }))
    const rows = [...many('steady', 10, 2000), ...many('slow', 10, 4000), ...many('quick', 9, 500)]
    expect([...by(rows, 'steady').best]).toContain('speed')
    expect(by(rows, 'quick').best.size).toBe(0)
    expect(sortModels(compareModels(rows, 'build', 7, now), 'speed').map((r) => r.model)).toEqual(['quick', 'steady', 'slow'])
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
