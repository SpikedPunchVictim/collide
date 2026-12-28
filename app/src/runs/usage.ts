// Phase cost, usage-across-runs aggregation, limit pace forecast, and model comparison (ts-0442-er, ts-0562-us,
// ts-0563-sp). Missing figures are always `null` (rendered "unknown" / "missing"), never zero.

import type * as G from '../owner/generated.ts'

/** A summed figure. `value` is null when nothing was recorded; `atLeast` says a part of it was not. */
export interface Figure {
  readonly value: number | null
  readonly atLeast: boolean
}

/** What a phase, or a whole run, cost (ts-0442-er). */
export interface CostSummary {
  readonly costUsd: Figure
  readonly input: Figure
  readonly output: Figure
  readonly cacheRead: Figure
  readonly cacheWrite: Figure
  /** `cacheRead / (input + cacheRead + cacheWrite)`, over the calls that report the first two. */
  readonly cacheHitRate: number | null
  readonly activeMs: number | null
  readonly waitMs: number | null
  readonly cpuMs: number | null
  readonly peakMemoryBytes: number | null
  readonly workspaceBytes: number | null
}

type Call = G.RunRecordResultOutput['calls'][number]
type Phase = NonNullable<G.RunRecordResultOutput['phases']>[number]

/** Every value, or null when there is none or one is missing: part of a time or a peak does not read as all of it. */
function whole(values: readonly (number | null | undefined)[]): number[] | null {
  const known = values.filter((v) => typeof v === 'number')
  return known.length > 0 && known.length === values.length ? known : null
}

const total = (values: number[] | null) => values?.reduce((a, b) => a + b, 0) ?? null

/**
 * The cost of the calls and phases of a record: of one phase with `phase`, else of the whole run. Calls and times are
 * counted as `scripts/dogfood.ts` counts them, so the figures are equal: the `step` lines of a cut turn are not added,
 * and make the sums a floor.
 */
export function summarizeCost(
  record: Pick<G.RunRecordResultOutput, 'calls' | 'phases'>,
  phase?: string,
): CostSummary {
  const own = record.calls.filter((c) => phase === undefined || c.phase === phase)
  const phases: readonly Phase[] = (record.phases ?? []).filter((p) => phase === undefined || p.phase === phase)
  const counted = own.filter((c) => c.scope !== 'step')
  const cut = own.length > counted.length
  const figure = (of: (call: Call) => number | null | undefined): Figure => {
    const known = counted.map(of).filter((v) => typeof v === 'number')
    return {
      value: total(known.length > 0 ? known : null),
      atLeast: known.length > 0 && (cut || known.length < counted.length || counted.some((c) => c.quality === 'partial')),
    }
  }
  const cached = own.filter((c) => c.input != null && c.cache_read != null)
  const read = cached.reduce((sum, c) => sum + c.cache_read!, 0)
  const asked = cached.reduce((sum, c) => sum + c.input! + c.cache_read! + (c.cache_write ?? 0), 0)
  // A phase that never started has nothing to be missing; only the workspace's size on its row counts.
  const ran = phases.filter((p) => !p.never_ran)
  const rss = whole(ran.map((p) => p.max_rss_bytes))
  // A finished wait counts even in a phase that never ran. A zero does not stand for a wait that was not read.
  const waits = phases.map((p) => p.wait_ms).filter((v) => typeof v === 'number')
  const waited = total(waits.length > 0 ? waits : null)
  const unread = ran.some((p) => p.wait_ms == null)
  return {
    costUsd: figure((c) => (c.cost?.currency === 'USD' ? c.cost.amount : null)),
    input: figure((c) => c.input),
    output: figure((c) => c.output),
    cacheRead: figure((c) => c.cache_read),
    cacheWrite: figure((c) => c.cache_write),
    cacheHitRate: asked > 0 ? read / asked : null,
    activeMs: total(whole(ran.map((p) => p.active_ms))),
    waitMs: waited === 0 && unread ? null : waited,
    cpuMs: total(whole(ran.map((p) => p.cpu_ms))),
    peakMemoryBytes: rss === null ? null : Math.max(...rss),
    // One workspace for the run, so its size is the last one read, never a sum.
    workspaceBytes: phases.findLast((p) => p.workspace_bytes != null)?.workspace_bytes ?? null,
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
