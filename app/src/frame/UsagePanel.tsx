// The Usage tab of the metrics sheet (ts-0562-us; note 112): limits first, then a range, a grouping and a measure, the
// totals beside the period before, a chart read by mouse or arrow keys, and its table. Missing figures say "missing".
import { type KeyboardEvent, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { clockWords, dayWords, whenWords } from '../lib/format.ts'
import type * as G from '../owner/generated.ts'
import {
  type Figure,
  MIN_STEPS_FOR_BEST,
  MODEL_FIGURES,
  type ModelComparisonRow,
  type ModelFigure,
  type UsageGroupBy,
  type UsageMeasure,
  type UsageRange,
  aggregateUsage,
  compareModels,
  limitPace,
  sortModels,
} from '../runs/usage.ts'

const RANGES: readonly (readonly [UsageRange, string])[] = [[1, 'Today'], [7, '7 days'], [30, '30 days'], [90, '90 days']]
const GROUPS: readonly UsageGroupBy[] = ['project', 'epic', 'workflow', 'phase', 'model']
const MEASURES: readonly (readonly [UsageMeasure, string])[] = [['cost', 'Cost'], ['tokens', 'Tokens'], ['time', 'Agent time']]
/** A group's colour is its place among the largest; the rest share the fifth, as "Other". */
const COLOURS = ['var(--us1)', 'var(--us2)', 'var(--us3)', 'var(--us4)']
const OTHER = 'var(--us5)'

const money = (v: number | null) => (v === null ? 'missing' : `$${v.toFixed(2)}`)
const cost = (f: Figure) => (f.atLeast ? `at least ${money(f.value)}` : money(f.value))
function count(v: number | null): string {
  if (v === null) return 'missing'
  if (v >= 1e6) return `${(v / 1e6).toFixed(1)}M`
  return v >= 1e3 ? `${(v / 1e3).toFixed(1)}K` : String(v)
}
function duration(ms: number | null): string {
  if (ms === null) return 'missing'
  const minutes = ms / 60_000
  if (minutes >= 60) return `${Math.floor(minutes / 60)} h ${Math.round(minutes % 60)} min`
  return minutes >= 1 ? `${Math.round(minutes)} min` : `${Math.round(ms / 1000)} s`
}
const SHOW: Record<UsageMeasure, (v: number | null) => string> = { cost: money, tokens: count, time: duration }

function when(ms: number, range: UsageRange, now: number): string {
  if (range === 1) return clockWords(ms)
  const day = dayWords(ms, now)
  return range === 90 ? `week of ${day}` : day
}

function Choice<T extends string | number>({
  label,
  options,
  value,
  onChange,
}: {
  readonly label: string
  readonly options: readonly (readonly [T, string])[]
  readonly value: T
  readonly onChange: (value: T) => void
}) {
  return (
    <div role="group" aria-label={label} className="flex gap-1">
      {options.map(([key, name]) => (
        <Button
          key={key}
          type="button"
          size="sm"
          variant={value === key ? 'secondary' : 'ghost'}
          aria-pressed={value === key}
          onClick={() => onChange(key)}
        >
          {name}
        </Button>
      ))}
    </div>
  )
}

function Limits({ limits }: { readonly limits: readonly G.UsageQueryResultOutput['limits'][number][] }) {
  return (
    <section aria-label="Limits">
      <h3 className="font-semibold">Limits</h3>
      <ul>
        {limits.map((limit) => {
          const { name, lasts } = limitPace(limit)
          const resets = whenWords(limit.resets_ms, Date.now())
          return (
            <li key={`${limit.agent}:${limit.window}`}>
              {`${name}: ${Math.round(limit.used * 100)}% used, resets ${resets}. `}
              {lasts === null
                ? 'Pace unknown.'
                : limit.used >= 1
                  ? 'Reached.'
                  : lasts
                    ? 'Lasts until the reset at this pace.'
                    : 'Runs out before the reset at this pace.'}
            </li>
          )
        })}
        {limits.some((l) => l.agent === 'Claude') ? null : <li>Claude has reported no limit.</li>}
        <li className="text-muted-foreground">Agents over ACP report no limit.</li>
      </ul>
    </section>
  )
}

const COLUMNS: readonly (readonly [ModelFigure, string])[] = [
  ['speed', 'Tokens per second'],
  ['firstAnswer', 'First answer'],
  ['time', 'Time a step'],
  ['cost', 'Cost a step'],
  ['pass', 'Passed first time'],
]
const title = (phase: string) => phase.charAt(0).toUpperCase() + phase.slice(1)

function CompareModels({
  steps,
  range,
  nowMs,
  preferred,
  onUse,
  useError,
}: {
  readonly steps: G.UsageQueryResultOutput['steps']
  readonly range: UsageRange
  readonly nowMs: number
  readonly preferred: Readonly<Record<string, string>>
  readonly onUse?: (phase: string, model: string) => void
  readonly useError?: string | null
}) {
  const [chosen, setChosen] = useState('build')
  const [sort, setSort] = useState<ModelFigure>('speed')
  const phases = [...new Set(['build', ...steps.map((s) => s.phase)])]
  const phase = phases.includes(chosen) ? chosen : 'build'
  const rows = sortModels(compareModels(steps, phase, range, nowMs), sort)

  const seconds = (ms: number) => `${(ms / 1000).toFixed(1)} s`
  const text: Record<ModelFigure, (row: ModelComparisonRow) => string> = {
    speed: ({ speed }) =>
      speed === null ? 'missing' : `${Math.round(speed.usual)} (${Math.round(speed.low)} to ${Math.round(speed.high)})`,
    firstAnswer: ({ firstAnswerMs }) => (firstAnswerMs === null ? 'missing' : seconds(firstAnswerMs)),
    time: ({ stepMs }) => duration(stepMs),
    cost: ({ stepCostUsd }) => money(stepCostUsd),
    pass: ({ passRate }) => `${Math.round(passRate * 100)}%`,
  }

  return (
    <section aria-label="Compare models" className="flex flex-col gap-2 border-t pt-2">
      <h3 className="font-semibold">Compare models</h3>
      <Choice label="Phase to compare" options={phases.map((p) => [p, title(p)] as const)} value={phase} onChange={setChosen} />
      {useError == null ? null : (
        <p role="alert" className="text-destructive">
          {useError}
        </p>
      )}
      {rows.length === 0 ? (
        <p className="text-muted-foreground">{`No ${title(phase)} steps in this range.`}</p>
      ) : (
        <div className="overflow-x-auto">
          <table className="w-full text-left">
            <thead>
              <tr className="border-b text-muted-foreground">
                <th scope="col" className="py-1">
                  Model
                </th>
                {COLUMNS.map(([key, name]) => (
                  <th key={key} scope="col" className="py-1" aria-sort={sort === key ? (MODEL_FIGURES[key].more ? 'descending' : 'ascending') : undefined}>
                    <button type="button" title="Best first" className="cursor-pointer hover:underline" onClick={() => setSort(key)}>
                      {name}
                    </button>
                  </th>
                ))}
                <th scope="col" className="py-1">
                  Steps
                </th>
                {onUse === undefined ? null : (
                  <th scope="col" className="py-1">
                    <span className="sr-only">Use it</span>
                  </th>
                )}
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <tr key={row.model} className="border-b">
                  <td className="py-1 font-mono">{row.model}</td>
                  {COLUMNS.map(([key]) => (
                    <td key={key} className="py-1">
                      <span className={row.best.has(key) ? 'font-semibold' : undefined}>{text[key](row)}</span>
                      {row.best.has(key) ? <span className="ml-1 text-muted-foreground">best</span> : null}
                    </td>
                  ))}
                  <td className="py-1">{row.steps}</td>
                  {onUse === undefined ? null : (
                    <td className="py-1">
                      {preferred[phase] === row.model ? (
                        <span className="text-muted-foreground">{`Set for ${title(phase)}`}</span>
                      ) : (
                        <Button type="button" size="sm" variant="outline" onClick={() => onUse(phase, row.model)}>
                          {`Use for ${title(phase)}`}
                        </Button>
                      )}
                    </td>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <p className="text-muted-foreground">
        {`The usual speed, with the normal range. Speed counts output tokens over model time, which includes each call's wait for its first token but no tool or approval. A model with fewer than ${MIN_STEPS_FOR_BEST} steps is never called best. A new choice applies to newly launched runs; a follow-up to an earlier run keeps that run's models.`}
      </p>
    </section>
  )
}

export function UsagePanel({
  usage,
  projectNames,
  phaseModels = {},
  onUseModel,
  useError,
  nowMs = Date.now(),
}: {
  readonly usage: G.UsageQueryResultOutput | null
  readonly projectNames?: ReadonlyMap<string, string>
  /** The model each phase takes from the next run, by phase. */
  readonly phaseModels?: Readonly<Record<string, string>>
  readonly onUseModel?: (phase: string, model: string) => void
  /** Why the last "Use for" was refused. */
  readonly useError?: string | null
  readonly nowMs?: number
}) {
  const [range, setRange] = useState<UsageRange>(7)
  const [by, setBy] = useState<UsageGroupBy>('model')
  const [measure, setMeasure] = useState<UsageMeasure>('cost')
  const [picked, setPicked] = useState<number | null>(null)
  const chart = useRef<HTMLDivElement>(null)

  if (usage === null) return <p className="text-xs text-muted-foreground">Usage missing: it has not been read.</p>

  const report = aggregateUsage(usage.steps, { by, measure, range, nowMs })
  const { totals, before, columns, groups } = report
  const show = SHOW[measure]
  const name = (key: string) => (by === 'project' ? (projectNames?.get(key) ?? key) : key)
  const colour = (key: string) => COLOURS[groups.findIndex((g) => g.key === key)] ?? OTHER
  const max = Math.max(...columns.map((c) => c.total ?? 0), 0)
  const at = Math.min(picked ?? columns.length - 1, columns.length - 1)
  const parts = (index: number) => {
    const column = columns[index]!
    const each = groups.filter((g) => column.values.has(g.key)).map((g) => `${name(g.key)} ${show(column.values.get(g.key)!)}`)
    return `${when(column.startMs, range, nowMs)}: ${show(column.total)}${each.length > 1 ? ` (${each.join(', ')})` : ''}`
  }
  const move = (event: KeyboardEvent) => {
    const to = { ArrowLeft: at - 1, ArrowRight: at + 1, Home: 0, End: columns.length - 1 }[event.key]
    if (to === undefined) return
    event.preventDefault()
    const next = Math.max(0, Math.min(columns.length - 1, to))
    setPicked(next)
    chart.current?.querySelectorAll('button')[next]?.focus()
  }
  const stat = (label: string, value: string, was: string) => (
    <div>
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="text-sm font-semibold">{value}</dd>
      <dd className="text-muted-foreground">{`before: ${was}`}</dd>
    </div>
  )

  return (
    <div className="flex flex-col gap-3 text-xs">
      <Limits limits={usage.limits} />
      <div className="flex flex-wrap gap-3">
        <Choice label="Range" options={RANGES} value={range} onChange={(v) => { setRange(v); setPicked(null) }} />
        <Choice label="Group by" options={GROUPS.map((g) => [g, g] as const)} value={by} onChange={setBy} />
        <Choice label="Measure" options={MEASURES} value={measure} onChange={setMeasure} />
      </div>
      <dl className="flex flex-wrap gap-x-6 gap-y-2">
        {stat('Cost (est.)', cost(totals.cost), cost(before.cost))}
        {stat('Per accepted run', money(totals.costPerAccepted), money(before.costPerAccepted))}
        {stat('Runs accepted', String(totals.accepted), String(before.accepted))}
        {stat('Accepted first time', String(totals.firstTime), String(before.firstTime))}
        {stat('Waited for you', duration(totals.waitMs), duration(before.waitMs))}
      </dl>
      <p className="text-muted-foreground">
        Cost is an API-equivalent estimate, not what a subscription bills. Runs thrown away are included.
      </p>
      {groups.length === 0 ? (
        <p className="text-muted-foreground">No usage recorded in this range.</p>
      ) : (
        <>
          <div ref={chart} role="group" aria-label="Usage over time, arrow keys move between columns" className="flex h-24 items-end gap-0.5 border-b" onKeyDown={move}>
            {columns.map((column, index) => (
              <button
                key={column.startMs}
                type="button"
                tabIndex={index === at ? 0 : -1}
                aria-label={parts(index)}
                onClick={() => setPicked(index)}
                onFocus={() => setPicked(index)}
                onMouseEnter={() => setPicked(index)}
                className={`flex h-full min-w-0 flex-1 flex-col-reverse gap-0.5 ${index === at ? 'bg-muted' : ''}`}
              >
                {groups.map((g) => {
                  const value = column.values.get(g.key)
                  return value === undefined || max === 0 ? null : (
                    <span key={g.key} className="w-full" style={{ height: `${(value / max) * 100}%`, background: colour(g.key) }} />
                  )
                })}
              </button>
            ))}
          </div>
          <p aria-live="polite">{parts(at)}</p>
          <table className="w-full text-left">
            <thead>
              <tr className="border-b text-muted-foreground">
                <th className="py-1">{by}</th>
                <th className="py-1">Runs</th>
                <th className="py-1">Cost (est.)</th>
                <th className="py-1">Tokens</th>
                <th className="py-1">Agent time</th>
              </tr>
            </thead>
            <tbody>
              {groups.map((row) => (
                <tr key={row.key} className="border-b">
                  <td className="py-1 font-mono">
                    <span aria-hidden="true" className="mr-1 inline-block size-2" style={{ background: colour(row.key) }} />
                    {name(row.key)}
                  </td>
                  <td className="py-1">{row.runs}</td>
                  <td className="py-1">{cost(row.cost)}</td>
                  <td className="py-1">{count(row.tokens)}</td>
                  <td className="py-1">{duration(row.agentMs)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      <CompareModels
        steps={usage.steps}
        range={range}
        nowMs={nowMs}
        preferred={phaseModels}
        onUse={onUseModel}
        useError={useError}
      />
    </div>
  )
}
