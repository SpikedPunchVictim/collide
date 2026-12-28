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

/** One stored figure of `run.usage`: a call's cost and tokens, or a phase's agent time and waits (ts-0562-us). */
export type UsageStep = G.UsageQueryResultOutput['steps'][number]
export type UsageLimit = G.UsageQueryResultOutput['limits'][number]

export type UsageGroupBy = 'project' | 'epic' | 'workflow' | 'phase' | 'model'
export type UsageMeasure = 'cost' | 'tokens' | 'time'
/** How many days a range is, today included. */
export type UsageRange = 1 | 7 | 30 | 90

export interface UsageFigures {
  /** Null when nothing was recorded; `atLeast` says a run reported no cost. */
  readonly cost: Figure
  readonly tokens: number | null
  readonly agentMs: number | null
  readonly runs: number
}

export interface UsageTotals extends UsageFigures {
  /** Every run's cost, those thrown away included, over the runs accepted. */
  readonly costPerAccepted: number | null
  readonly accepted: number
  readonly firstTime: number
  readonly waitMs: number | null
}

export interface UsageColumn {
  readonly startMs: number
  /** By group key; a group with nothing here is left out. */
  readonly values: ReadonlyMap<string, number>
  readonly total: number | null
}

export interface UsageReport {
  readonly totals: UsageTotals
  /** The period of the same length before. */
  readonly before: UsageTotals
  /** Largest first by the chosen measure: the table. */
  readonly groups: readonly (UsageFigures & { readonly key: string })[]
  readonly columns: readonly UsageColumn[]
}

function sumNullable(values: readonly (number | null | undefined)[]): number | null {
  let sum: number | null = null
  for (const v of values) if (v != null && Number.isFinite(v)) sum = (sum ?? 0) + v
  return sum
}

function groupBy<T>(list: readonly T[], key: (each: T) => string): Map<string, T[]> {
  const groups = new Map<string, T[]>()
  for (const each of list) {
    const k = key(each)
    const own = groups.get(k)
    if (own === undefined) groups.set(k, [each])
    else own.push(each)
  }
  return groups
}

export function groupKey(step: UsageStep, by: UsageGroupBy): string {
  if (by === 'project') return step.board ?? 'none'
  if (by === 'epic') return step.epic ?? 'none'
  if (by === 'model') return step.model ?? 'unknown'
  return by === 'phase' ? step.phase : step.workflow
}

function figures(steps: readonly UsageStep[]): UsageFigures {
  const runs = new Set(steps.map((s) => s.run))
  const priced = new Set(steps.filter((s) => s.cost_usd != null).map((s) => s.run))
  // A pure settlement marker row (emitted at merge time with no call/time) does not make another run's cost "at least".
  const counted = new Set(
    steps
      .filter((s) => !(s.accepted && s.cost_usd == null && s.tokens == null && s.agent_ms == null && s.wait_ms == null))
      .map((s) => s.run),
  )
  const cost = sumNullable(steps.map((s) => s.cost_usd))
  return {
    cost: { value: cost, atLeast: cost !== null && priced.size < counted.size },
    tokens: sumNullable(steps.map((s) => s.tokens)),
    agentMs: sumNullable(steps.map((s) => s.agent_ms)),
    runs: runs.size,
  }
}

function totalsOf(steps: readonly UsageStep[]): UsageTotals {
  const all = figures(steps)
  const accepted = new Set(steps.filter((s) => s.accepted).map((s) => s.run)).size
  return {
    ...all,
    accepted,
    firstTime: new Set(steps.filter((s) => s.first_time).map((s) => s.run)).size,
    costPerAccepted: all.cost.value !== null && accepted > 0 ? all.cost.value / accepted : null,
    waitMs: sumNullable(steps.map((s) => s.wait_ms)),
  }
}

const measured = (f: UsageFigures, measure: UsageMeasure) =>
  measure === 'cost' ? f.cost.value : measure === 'tokens' ? f.tokens : f.agentMs

/** Local midnight `days` days before the day of `ms`. By the calendar, so a 23-hour day is one day. */
export function dayStart(ms: number, days = 0): number {
  const d = new Date(ms)
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() - days).getTime()
}

/** The starts of the range's columns: hours of today, days, or for 90 days the weeks that end today. */
function columnStarts(range: UsageRange, nowMs: number): number[] {
  if (range === 1) {
    const midnight = dayStart(nowMs)
    const hours = Math.floor((nowMs - midnight) / 3_600_000) + 1
    return Array.from({ length: hours }, (_, i) => midnight + i * 3_600_000)
  }
  const step = range === 90 ? 7 : 1
  const count = Math.ceil(range / step)
  return Array.from({ length: count }, (_, i) => dayStart(nowMs, Math.min(range - 1, (count - i) * step - 1)))
}

/** The totals, the table and the chart's columns of a range, all added up from the same steps, so they agree. */
export function aggregateUsage(
  steps: readonly UsageStep[],
  options: { readonly by: UsageGroupBy; readonly measure: UsageMeasure; readonly range: UsageRange; readonly nowMs: number },
): UsageReport {
  const { by, measure, range, nowMs } = options
  const from = dayStart(nowMs, range - 1)
  const inside = steps.filter((s) => s.at_ms >= from)
  const earlier = dayStart(from, range)
  const byGroup = groupBy(inside, (s) => groupKey(s, by))
  const groups = [...byGroup]
    .map(([key, list]) => ({ key, ...figures(list) }))
    .sort((a, b) => (measured(b, measure) ?? -1) - (measured(a, measure) ?? -1))
  const starts = columnStarts(range, nowMs)
  const columns = starts.map((startMs, i) => {
    const next = starts[i + 1] ?? Infinity
    const own = inside.filter((s) => s.at_ms >= startMs && s.at_ms < next)
    const values = new Map<string, number>()
    for (const [key, list] of groupBy(own, (s) => groupKey(s, by))) {
      const value = measured(figures(list), measure)
      if (value !== null) values.set(key, value)
    }
    return { startMs, values, total: measured(figures(own), measure) }
  })
  return {
    totals: totalsOf(inside),
    before: totalsOf(steps.filter((s) => s.at_ms >= earlier && s.at_ms < from)),
    groups,
    columns,
  }
}

/** What was spent since local midnight, or null when nothing reported a cost. */
export function costToday(steps: readonly UsageStep[], nowMs: number): number | null {
  const from = dayStart(nowMs)
  return sumNullable(steps.filter((s) => s.at_ms >= from).map((s) => s.cost_usd))
}

/** Predicts whether a usage limit lasts until reset at the current burn pace. */
export function limitLastsUntilReset(
  usedFraction: number | null,
  elapsedFraction: number | null,
): boolean | null {
  if (usedFraction === null) return null
  if (usedFraction >= 1) return false
  if (elapsedFraction === null || elapsedFraction <= 0) return null
  return usedFraction / elapsedFraction <= 1.0
}

const HOUR_MS = 3_600_000

/** A limit's name and length, or null for a length this version does not know. */
function windowOf(window: string): { readonly name: string; readonly ms: number | null } {
  if (window === 'five_hour') return { name: '5-hour limit', ms: 5 * HOUR_MS }
  if (window.startsWith('seven_day')) {
    const model = window.slice('seven_day'.length).replace('_', ' ').trim()
    return { name: model === '' ? 'weekly limit' : `weekly ${model} limit`, ms: 7 * 24 * HOUR_MS }
  }
  return { name: `${window.replaceAll('_', ' ')} limit`, ms: null }
}

/** A limit as shown: its pace is taken at the time the agent reported it. */
export function limitPace(limit: UsageLimit): { readonly name: string; readonly lasts: boolean | null } {
  const { name, ms } = windowOf(limit.window)
  const elapsed = ms === null ? null : 1 - (limit.resets_ms - limit.at_ms) / ms
  return { name: `${limit.agent} ${name}`, lasts: limitLastsUntilReset(limit.used, elapsed) }
}

/** The fullest limit, one that does not last before one that does. */
export function tightestLimit(limits: readonly UsageLimit[]): UsageLimit | null {
  const risk = (l: UsageLimit) => (limitPace(l).lasts === false ? 1 : 0)
  return [...limits].sort((a, b) => risk(b) - risk(a) || b.used - a.used)[0] ?? null
}

export interface ModelComparisonRow {
  readonly model: string
  /** A step is one run's phase. */
  readonly steps: number
  /** Output tokens per second of model writing time: the median and the 10th to 90th percentile of the steps. */
  readonly speed: { readonly usual: number; readonly low: number; readonly high: number } | null
  /** Median time to a turn's first token. */
  readonly firstAnswerMs: number | null
  readonly stepMs: number | null
  readonly stepCostUsd: number | null
  /** The share of steps entered once, in a run whose work was merged. */
  readonly passRate: number
  /** Where this model is the best of those with enough steps; needs two of them. */
  readonly best: ReadonlySet<ModelFigure>
}

export type ModelFigure = 'speed' | 'firstAnswer' | 'time' | 'cost' | 'pass'

export const MIN_STEPS_FOR_BEST = 10

/** Each figure of a row, and whether more of it is better. */
export const MODEL_FIGURES: Readonly<
  Record<ModelFigure, { readonly of: (row: ModelComparisonRow) => number | null; readonly more: boolean }>
> = {
  speed: { of: (row) => row.speed?.usual ?? null, more: true },
  firstAnswer: { of: (row) => row.firstAnswerMs, more: false },
  time: { of: (row) => row.stepMs, more: false },
  cost: { of: (row) => row.stepCostUsd, more: false },
  pass: { of: (row) => row.passRate, more: true },
}

/** Best first by `figure`; a model that is missing it comes last. */
export function sortModels(rows: readonly ModelComparisonRow[], figure: ModelFigure): ModelComparisonRow[] {
  const { of, more } = MODEL_FIGURES[figure]
  const rank = (row: ModelComparisonRow) => {
    const value = of(row)
    return value === null ? Infinity : more ? -value : value
  }
  return [...rows].sort((a, b) => (rank(a) === rank(b) ? a.model.localeCompare(b.model) : rank(a) < rank(b) ? -1 : 1))
}

/** The value a fraction of the way through `sorted`, between its neighbours. */
function quantile(sorted: readonly number[], at: number): number {
  const i = (sorted.length - 1) * at
  const low = sorted[Math.floor(i)]!
  return low + (sorted[Math.ceil(i)]! - low) * (i - Math.floor(i))
}

const sorted = (values: readonly (number | null | undefined)[]) =>
  values.filter((v): v is number => v != null && Number.isFinite(v)).sort((a, b) => a - b)
const mean = (values: readonly number[]) => (values.length === 0 ? null : values.reduce((a, b) => a + b, 0) / values.length)

export function compareModels(
  rows: readonly UsageStep[],
  phase: string,
  range: UsageRange,
  nowMs: number,
): ModelComparisonRow[] {
  const from = dayStart(nowMs, range - 1)
  // A merge is recorded once, on the run's last phase, and counts for each of its phases.
  const accepted = new Set(rows.filter((r) => r.accepted).map((r) => r.run))
  // The merge marker and a wait for the person carry the last phase and its model, but are no work of it.
  const marker = (r: UsageStep) => r.agent_ms == null && (r.accepted || r.wait_ms != null)
  const filtered = rows.filter((r) => r.phase === phase && r.model != null && r.at_ms >= from && !marker(r))

  const found = [...groupBy(filtered, (r) => r.model!)].map(([model, calls]) => {
    const steps = [...groupBy(calls, (r) => r.run)]
    const speeds = sorted(
      steps.map(([, own]) => {
        const timed = own.filter((r) => r.speed_tokens != null && r.model_ms != null && r.model_ms > 0)
        const tokens = sumNullable(timed.map((r) => r.speed_tokens))
        return tokens === null ? null : tokens / (sumNullable(timed.map((r) => r.model_ms))! / 1000)
      }),
    )
    const firsts = sorted(calls.map((r) => r.first_ms))
    return {
      model,
      steps: steps.length,
      speed:
        speeds.length === 0
          ? null
          : { usual: quantile(speeds, 0.5), low: quantile(speeds, 0.1), high: quantile(speeds, 0.9) },
      firstAnswerMs: firsts.length === 0 ? null : quantile(firsts, 0.5),
      stepMs: mean(sorted(steps.map(([, own]) => sumNullable(own.map((r) => r.agent_ms))))),
      stepCostUsd: mean(sorted(steps.map(([, own]) => sumNullable(own.map((r) => r.cost_usd))))),
      passRate:
        steps.filter(([run, own]) => accepted.has(run) && own.every((r) => r.phase_first_time)).length / steps.length,
      best: new Set<ModelFigure>(),
    }
  })

  const sure = found.filter((row) => row.steps >= MIN_STEPS_FOR_BEST)
  if (sure.length > 1) {
    for (const figure of Object.keys(MODEL_FIGURES) as ModelFigure[]) {
      const first = sortModels(sure, figure)[0]!
      if (MODEL_FIGURES[figure].of(first) !== null) (first.best as Set<ModelFigure>).add(figure)
    }
  }
  return found
}
