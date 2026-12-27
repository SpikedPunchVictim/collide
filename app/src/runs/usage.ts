// Phase cost, usage-across-runs aggregation, limit pace forecast, and model comparison (ts-0442-er, ts-0562-us,
// ts-0563-sp). Missing figures are always `null` (rendered "unknown" / "missing"), never zero.

export interface PhaseCostInput {
  readonly inputTokens: number | null
  readonly outputTokens: number | null
  readonly cacheReadTokens: number | null
  readonly costUsd: number | null
  readonly activeMs: number | null
  readonly waitMs: number | null
  readonly cpuMs: number | null
  readonly peakMemoryBytes: number | null
  readonly workspaceBytes: number | null
}

export interface PhaseCostSummary {
  readonly totalTokens: number | null
  readonly cacheHitRate: number | null
  /** Explicitly labelled as an API-equivalent estimate, never a subscription bill. */
  readonly costLabel: string
  readonly activeMs: number | null
  readonly waitMs: number | null
  readonly cpuMs: number | null
  readonly peakMemoryBytes: number | null
  readonly workspaceBytes: number | null
}

export function summarizePhaseCost(input: PhaseCostInput): PhaseCostSummary {
  const totalTokens =
    input.inputTokens !== null && input.outputTokens !== null
      ? input.inputTokens + input.outputTokens
      : null
  const cacheDenom =
    input.inputTokens !== null && input.cacheReadTokens !== null
      ? input.inputTokens + input.cacheReadTokens
      : null
  const cacheHitRate =
    cacheDenom !== null && cacheDenom > 0 && input.cacheReadTokens !== null
      ? input.cacheReadTokens / cacheDenom
      : null
  const costLabel =
    input.costUsd === null ? 'unknown (API-equivalent)' : `$${input.costUsd.toFixed(2)} (API-equivalent est.)`
  return {
    totalTokens,
    cacheHitRate,
    costLabel,
    activeMs: input.activeMs,
    waitMs: input.waitMs,
    cpuMs: input.cpuMs,
    peakMemoryBytes: input.peakMemoryBytes,
    workspaceBytes: input.workspaceBytes,
  }
}

export interface UsageEntryRow {
  readonly runId: string
  readonly project: string
  readonly epic: string | null
  readonly workflow: string
  readonly phase: string
  readonly model: string | null
  readonly costUsd: number | null
  readonly outputTokens: number | null
  readonly totalTokens: number | null
  readonly modelTimeMs: number | null
  readonly waitMs: number | null
  readonly accepted: boolean
  readonly acceptedFirstTry: boolean
  readonly passedFirstTry: boolean
  readonly timestampMs: number
}

export type UsageGroupBy = 'project' | 'epic' | 'workflow' | 'phase' | 'model'

export interface UsageGroupTotal {
  readonly key: string
  readonly costUsd: number | null
  readonly tokens: number | null
  readonly agentTimeMs: number | null
  readonly runs: number
}

export interface UsageSummary {
  readonly totalCostUsd: number | null
  readonly costPerAcceptedRun: number | null
  readonly acceptedRuns: number
  readonly acceptedFirstTry: number
  readonly waitForPersonMs: number | null
  readonly groups: readonly UsageGroupTotal[]
}

function sumNullable(values: readonly (number | null)[]): number | null {
  let seen = false
  let sum = 0
  for (const v of values) {
    if (v !== null && Number.isFinite(v)) {
      seen = true
      sum += v
    }
  }
  return seen ? sum : null
}

export function aggregateUsage(rows: readonly UsageEntryRow[], groupBy: UsageGroupBy): UsageSummary {
  const byRun = new Map<string, UsageEntryRow[]>()
  const byGroup = new Map<string, UsageEntryRow[]>()
  for (const row of rows) {
    const runList = byRun.get(row.runId) ?? []
    runList.push(row)
    byRun.set(row.runId, runList)

    const gKey =
      groupBy === 'project'
        ? row.project
        : groupBy === 'epic'
          ? (row.epic ?? 'none')
          : groupBy === 'workflow'
            ? row.workflow
            : groupBy === 'phase'
              ? row.phase
              : (row.model ?? 'unknown')
    const gList = byGroup.get(gKey) ?? []
    gList.push(row)
    byGroup.set(gKey, gList)
  }

  let acceptedRuns = 0
  let acceptedFirstTry = 0
  for (const runRows of byRun.values()) {
    if (runRows.some((r) => r.accepted)) acceptedRuns++
    if (runRows.some((r) => r.acceptedFirstTry)) acceptedFirstTry++
  }

  const totalCostUsd = sumNullable(rows.map((r) => r.costUsd))
  const costPerAcceptedRun =
    totalCostUsd !== null && acceptedRuns > 0 ? totalCostUsd / acceptedRuns : null
  const waitForPersonMs = sumNullable(rows.map((r) => r.waitMs))

  const groups: UsageGroupTotal[] = [...byGroup.entries()].map(([key, list]) => ({
    key,
    costUsd: sumNullable(list.map((r) => r.costUsd)),
    tokens: sumNullable(list.map((r) => r.totalTokens)),
    agentTimeMs: sumNullable(list.map((r) => r.modelTimeMs)),
    runs: new Set(list.map((r) => r.runId)).size,
  }))
  groups.sort((a, b) => (b.costUsd ?? -1) - (a.costUsd ?? -1))

  return {
    totalCostUsd,
    costPerAcceptedRun,
    acceptedRuns,
    acceptedFirstTry,
    waitForPersonMs,
    groups,
  }
}

/** Predicts whether a usage limit lasts until reset at the current burn pace. */
export function limitLastsUntilReset(
  usedFraction: number | null,
  elapsedFraction: number | null,
): boolean | null {
  if (usedFraction === null || elapsedFraction === null || elapsedFraction <= 0) return null
  return usedFraction / elapsedFraction <= 1.0
}

export interface ModelComparisonRow {
  readonly model: string
  readonly steps: number
  /** Median output tokens per second of model writing time (excludes waits & tools). */
  readonly medianTokensPerSec: number | null
  readonly minTokensPerSec: number | null
  readonly maxTokensPerSec: number | null
  readonly avgCostUsd: number | null
  readonly passRateFirstTry: number
  /** Models with fewer than 10 steps are never labelled best. */
  readonly eligibleForBest: boolean
}

export const MIN_STEPS_FOR_BEST = 10

export function compareModels(rows: readonly UsageEntryRow[], phase: string): ModelComparisonRow[] {
  const filtered = rows.filter((r) => r.phase === phase && r.model !== null)
  const byModel = new Map<string, UsageEntryRow[]>()
  for (const row of filtered) {
    const key = row.model!
    const list = byModel.get(key) ?? []
    list.push(row)
    byModel.set(key, list)
  }

  return [...byModel.entries()]
    .map(([model, list]) => {
      const speeds = list
        .filter((r) => r.outputTokens !== null && r.modelTimeMs !== null && r.modelTimeMs > 0)
        .map((r) => r.outputTokens! / (r.modelTimeMs! / 1000))
        .sort((a, b) => a - b)
      const mid = Math.floor(speeds.length / 2)
      const median =
        speeds.length === 0
          ? null
          : speeds.length % 2 === 1
            ? speeds[mid]!
            : (speeds[mid - 1]! + speeds[mid]!) / 2
      const costs = list.map((r) => r.costUsd).filter((c): c is number => c !== null)
      const avgCostUsd = costs.length === 0 ? null : costs.reduce((a, b) => a + b, 0) / costs.length
      const passed = list.filter((r) => r.passedFirstTry).length
      return {
        model,
        steps: list.length,
        medianTokensPerSec: median,
        minTokensPerSec: speeds[0] ?? null,
        maxTokensPerSec: speeds.at(-1) ?? null,
        avgCostUsd,
        passRateFirstTry: passed / list.length,
        eligibleForBest: list.length >= MIN_STEPS_FOR_BEST,
      }
    })
    .sort((a, b) => (b.medianTokensPerSec ?? -1) - (a.medianTokensPerSec ?? -1))
}

import type * as G from '../owner/generated.ts'

export type RecordedCallMetric = G.RunRecordResultOutput['calls'][number]

/**
 * Summarizes recorded `run.record` calls into a phase cost summary using the exact wire schema
 * (`input`, `output`, `cache_read`, `cost`, `model_ms`, `wall_ms`), keeping missing figures `null` (ts-0442-er).
 */
export function summarizeRecordedCalls(
  calls: readonly RecordedCallMetric[],
  extras: {
    readonly cpuMs?: number | null
    readonly peakMemoryBytes?: number | null
    readonly workspaceBytes?: number | null
  } = {},
): PhaseCostSummary {
  // Strict missing-is-unknown: return null if any call lacks the field rather than treating missing as 0.
  const sumStrict = (vals: readonly (number | null | undefined)[]): number | null => {
    if (vals.length === 0) return null
    let total = 0
    for (const v of vals) {
      if (typeof v !== 'number' || !Number.isFinite(v)) return null
      total += v
    }
    return total
  }
  const activeMs = sumStrict(calls.map((c) => c.model_ms))
  const waitMs = sumStrict(
    calls.map((c) => (c.wall_ms != null && c.model_ms != null ? Math.max(0, c.wall_ms - c.model_ms) : null)),
  )
  return summarizePhaseCost({
    inputTokens: sumStrict(calls.map((c) => c.input)),
    outputTokens: sumStrict(calls.map((c) => c.output)),
    cacheReadTokens: sumStrict(calls.map((c) => c.cache_read)),
    costUsd: sumStrict(
      calls.map((c) => (c.cost != null && c.cost.currency === 'USD' ? c.cost.amount : null)),
    ),
    activeMs,
    waitMs,
    cpuMs: extras.cpuMs ?? null,
    peakMemoryBytes: extras.peakMemoryBytes ?? null,
    workspaceBytes: extras.workspaceBytes ?? null,
  })
}
