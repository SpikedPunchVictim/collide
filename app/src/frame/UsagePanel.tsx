// The Usage tab of the metrics sheet (ts-0562-us; note 112): limits first, then a range, a grouping and a measure, the
// totals beside the period before, a chart read by mouse or arrow keys, and its table. Missing figures say "missing".
import { type KeyboardEvent, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { clockWords, dayWords, whenWords } from '../lib/format.ts'
import type * as G from '../owner/generated.ts'
import {
  type Figure,
  type UsageGroupBy,
  type UsageMeasure,
  type UsageRange,
  aggregateUsage,
  compareModels,
  limitPace,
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

export function UsagePanel({
  usage,
  projectNames,
  onUseModelForBuild,
  nowMs = Date.now(),
}: {
  readonly usage: G.UsageQueryResultOutput | null
  readonly projectNames?: ReadonlyMap<string, string>
  readonly onUseModelForBuild?: (model: string) => void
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
  const models = compareModels(usage.steps, 'build')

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
      {models.length === 0 ? null : (
        <div className="flex flex-col gap-1">
          <h3 className="font-semibold">Compare models (build phase)</h3>
          <table className="w-full text-left">
            <thead>
              <tr className="border-b text-muted-foreground">
                <th className="py-1">Model</th>
                <th className="py-1">Steps</th>
                <th className="py-1">Tokens/s</th>
                <th className="py-1">Pass 1st</th>
                {onUseModelForBuild === undefined ? null : <th className="py-1">Action</th>}
              </tr>
            </thead>
            <tbody>
              {models.map((m) => (
                <tr key={m.model} className="border-b">
                  <td className="py-1 font-mono">
                    {m.model}
                    {m.eligibleForBest ? '' : ' (<10 steps)'}
                  </td>
                  <td className="py-1">{m.steps}</td>
                  <td className="py-1">{m.medianTokensPerSec === null ? 'missing' : m.medianTokensPerSec.toFixed(1)}</td>
                  <td className="py-1">{`${Math.round(m.passRateFirstTry * 100)}%`}</td>
                  {onUseModelForBuild === undefined ? null : (
                    <td className="py-1">
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        title={`Use ${m.model} for Build on future runs`}
                        onClick={() => onUseModelForBuild(m.model)}
                      >
                        Use for Build
                      </Button>
                    </td>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  )
}
