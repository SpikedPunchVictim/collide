// Footer status bar and rising metrics sheet (ts-0564-sb; note 112): shows agents working/waiting, branch, CPU,
// RAM, free disk, open ports, today's cost and the tightest limit on every page (Settings too). Clicking any item raises the sheet over
// the page without losing state; clicking again, Escape, or clicking outside closes it. Missing figures say "missing".
import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import {
  type HistoryPoint,
  type RunMemoryShare,
  type StatusItemId,
  formatMetric,
  historyLines,
  memoryWarning,
  splitShare,
  visibleStatusItems,
} from './status-bar.ts'
import { type UsageEntryRow, type UsageGroupBy, aggregateUsage, compareModels } from '../runs/usage.ts'

export interface StatusBarData {
  readonly workingCount: number
  readonly waitingCount: number
  readonly branch?: string | null
  readonly cpuPercent?: number | null
  readonly runsCpuPercent?: number | null
  readonly ramUsedBytes?: number | null
  readonly ramTotalBytes?: number | null
  readonly runsRamBytes?: number | null
  readonly freeDiskBytes?: number | null
  readonly ports?: readonly { readonly run: string; readonly port: number }[] | null
  readonly unpushed?: number | null
  readonly history?: readonly HistoryPoint[]
  readonly limitLabel?: string | null
  readonly runs?: readonly (RunMemoryShare & { readonly workCopy?: string | null })[]
  readonly branches?: readonly { readonly name: string; readonly branch: string | null; readonly unpushed: number | null }[]
  readonly usageRows?: readonly UsageEntryRow[]
}

const DEFAULT_ENABLED: readonly StatusItemId[] = ['agents', 'branch', 'cpu', 'ram', 'disk', 'ports', 'cost', 'limit']
const PREFS_KEY = 'collide.status-bar.items'

function readPrefs(): readonly StatusItemId[] {
  try {
    const raw = localStorage.getItem(PREFS_KEY)
    if (raw === null) return DEFAULT_ENABLED
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return DEFAULT_ENABLED
    const allowed: readonly StatusItemId[] = ['agents', 'branch', 'cpu', 'ram', 'disk', 'ports', 'cost', 'limit']
    const clean = parsed.filter((x): x is StatusItemId => typeof x === 'string' && allowed.includes(x as StatusItemId))
    return clean.length > 0 ? clean : DEFAULT_ENABLED
  } catch {
    return DEFAULT_ENABLED
  }
}

function gb(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes)) return 'missing'
  return `${(bytes / 1_073_741_824).toFixed(1)} GB`
}

function History({
  title,
  history,
  total,
  runs,
}: {
  readonly title: string
  readonly history: readonly HistoryPoint[]
  readonly total: (point: HistoryPoint) => number | null
  readonly runs: (point: HistoryPoint) => number | null
}) {
  return (
    <svg
      role="img"
      aria-label={`${title} over the last five minutes: all, and the runs as a dashed line`}
      viewBox="0 0 300 60"
      preserveAspectRatio="none"
      className="mt-1 h-16 w-full border-b border-l"
    >
      {historyLines(history, total, 300, 60).map((points) => (
        <polyline key={points} points={points} fill="none" stroke="currentColor" strokeWidth="1.5" />
      ))}
      {historyLines(history, runs, 300, 60).map((points) => (
        <polyline key={points} points={points} fill="none" stroke="currentColor" strokeWidth="1.5" strokeDasharray="4 3" />
      ))}
    </svg>
  )
}

export function StatusBar({
  data,
  onShowRun,
  onUseModelForBuild,
  defaultOpenTab = null,
}: {
  readonly data: StatusBarData
  readonly onShowRun?: (run: string) => void
  readonly onUseModelForBuild?: (model: string) => void
  readonly defaultOpenTab?: 'computer' | 'branches' | 'usage' | null
}) {
  const [enabled, setEnabled] = useState<readonly StatusItemId[]>(() => readPrefs())
  const [width, setWidth] = useState(() => (typeof window === 'undefined' ? 1280 : window.innerWidth))
  const [openTab, setOpenTab] = useState<'computer' | 'branches' | 'usage' | null>(defaultOpenTab)
  // The item that raised the sheet: only it, of the bar's items, closes it again.
  const [openedBy, setOpenedBy] = useState<StatusItemId | null>(null)
  const [groupBy, setGroupBy] = useState<UsageGroupBy>('model')
  const rootRef = useRef<HTMLDivElement>(null)
  const dialogRef = useRef<HTMLElement>(null)
  const lastTriggerRef = useRef<HTMLButtonElement | null>(null)
  const [warnAnnouncement, setWarnAnnouncement] = useState('')
  const prevWarnedRef = useRef(false)

  useEffect(() => {
    const onResize = () => setWidth(window.innerWidth)
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])

  useEffect(() => {
    if (openTab === null) return
    dialogRef.current?.focus()
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        // Taken before the page sees it, so the task panel under the sheet stays open.
        event.preventDefault()
        event.stopPropagation()
        setOpenTab(null)
        lastTriggerRef.current?.focus()
      }
    }
    const onDown = (event: MouseEvent) => {
      if (rootRef.current !== null && !rootRef.current.contains(event.target as Node)) {
        setOpenTab(null)
      }
    }
    window.addEventListener('keydown', onKey, true)
    window.addEventListener('mousedown', onDown)
    return () => {
      window.removeEventListener('keydown', onKey, true)
      window.removeEventListener('mousedown', onDown)
    }
  }, [openTab])

  const shown = visibleStatusItems(enabled, width)
  const runs = data.runs ?? []
  const ramWarn = memoryWarning(data.ramUsedBytes ?? null, data.ramTotalBytes ?? null, runs)
  const ramPct =
    data.ramUsedBytes != null && data.ramTotalBytes != null && data.ramTotalBytes > 0
      ? (data.ramUsedBytes / data.ramTotalBytes) * 100
      : null
  useEffect(() => {
    // Latch a single static sentence on false -> true transition; never re-announce on ticking samples (ts-0564-sb).
    if (ramWarn.warned && !prevWarnedRef.current) {
      setWarnAnnouncement(
        `Memory is nearly full (${formatMetric(ramPct, '%')})${ramWarn.heaviestRun === null ? '' : `, ${ramWarn.heaviestRun} holds the most`}.`,
      )
    } else if (!ramWarn.warned && prevWarnedRef.current) {
      setWarnAnnouncement('')
    }
    prevWarnedRef.current = ramWarn.warned
  }, [ramWarn.warned, ramWarn.heaviestRun, ramPct])
  const cpuShare = splitShare(data.cpuPercent ?? null, data.runsCpuPercent ?? null)
  const ramShare = splitShare(data.ramUsedBytes ?? null, data.runsRamBytes ?? null)

  const toggleItem = (id: StatusItemId) => {
    const next = enabled.includes(id) ? enabled.filter((each) => each !== id) : [...enabled, id]
    if (next.length === 0) return
    setEnabled(next)
    try {
      localStorage.setItem(PREFS_KEY, JSON.stringify(next))
    } catch {
      // Ignore storage errors in private/restricted webviews.
    }
  }

  const press = (id: StatusItemId, target: 'computer' | 'branches' | 'usage', trigger: HTMLButtonElement) => {
    lastTriggerRef.current = trigger
    setOpenTab(openTab !== null && openedBy === id ? null : target)
    setOpenedBy(id)
  }
  const usageRows = data.usageRows ?? []
  const usage = aggregateUsage(usageRows, groupBy)
  const midnight = new Date().setHours(0, 0, 0, 0)
  const todayRows = usageRows.filter((row) => row.timestampMs >= midnight)
  // No run today cost nothing; runs with no recorded price cost an unknown amount.
  const todayCost = todayRows.length === 0 ? 0 : aggregateUsage(todayRows, 'model').totalCostUsd
  const modelCmp = compareModels(usageRows, 'build')

  return (
    <div
      ref={rootRef}
      data-status-bar
      onBlurCapture={(event) => {
        // Tabbing out of the sheet closes it so focus never lands behind it (ts-0564-sb).
        if (openTab === null) return
        const next = event.relatedTarget as Node | null
        if (next !== null && rootRef.current !== null && !rootRef.current.contains(next)) {
          setOpenTab(null)
        }
      }}
      className="relative border-t bg-chrome text-xs"
    >
      <span role="status" className="sr-only">
        {warnAnnouncement}
      </span>
      {openTab === null ? null : (
        <section
          ref={dialogRef}
          tabIndex={-1}
          role="dialog"
          aria-label="Metrics sheet"
          className="absolute right-0 bottom-full left-0 z-30 flex max-h-[55vh] flex-col gap-3 overflow-y-auto border-t bg-card p-4 shadow-pop outline-none"
        >
          <div className="flex flex-wrap items-center gap-2 border-b pb-2">
            <Button
              type="button"
              size="sm"
              variant={openTab === 'computer' ? 'secondary' : 'ghost'}
              onClick={() => setOpenTab('computer')}
            >
              This computer
            </Button>
            <Button
              type="button"
              size="sm"
              variant={openTab === 'branches' ? 'secondary' : 'ghost'}
              onClick={() => setOpenTab('branches')}
            >
              Branches
            </Button>
            <Button
              type="button"
              size="sm"
              variant={openTab === 'usage' ? 'secondary' : 'ghost'}
              onClick={() => setOpenTab('usage')}
            >
              Usage
            </Button>
            <div className="ml-auto flex flex-wrap items-center gap-1.5">
              {(['agents', 'branch', 'cpu', 'ram', 'disk', 'ports', 'cost', 'limit'] as const).map((id) => (
                <button
                  key={id}
                  type="button"
                  aria-pressed={enabled.includes(id)}
                  onClick={() => toggleItem(id)}
                  className={cn(
                    'cursor-pointer rounded border px-1.5 py-0.5 text-xs',
                    enabled.includes(id) ? 'bg-primary-soft font-medium' : 'text-muted-foreground',
                  )}
                >
                  {id}
                </button>
              ))}
            </div>
            <Button
              type="button"
              size="sm"
              variant="ghost"
              onClick={() => {
                setOpenTab(null)
                lastTriggerRef.current?.focus()
              }}
            >
              Close
            </Button>
          </div>
          {openTab === 'computer' ? (
            <div className="flex flex-col gap-2 text-sm">
              {ramWarn.warned ? (
                <p className="inline-flex items-center gap-1.5 font-medium text-waiting">
                  <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className="size-4 shrink-0">
                    <path d="M12 3 2 20h20L12 3Z" />
                    <path d="M12 9v4M12 17h.01" />
                  </svg>
                  {`Memory is nearly full (${formatMetric(ramPct, '%')})${ramWarn.heaviestRun === null ? '' : ` — ${ramWarn.heaviestRun} holds the most`}.`}
                </p>
              ) : null}
              <div className="grid gap-2 sm:grid-cols-2">
                <div className="rounded-md border p-2.5">
                  <div className="font-semibold">CPU</div>
                  <div className="text-xs text-muted-foreground">
                    {`Total: ${formatMetric(data.cpuPercent, '%')} · Runs: ${formatMetric(cpuShare.runs, '%')} · Other: ${formatMetric(cpuShare.other, '%')}`}
                  </div>
                  <History title="CPU" history={data.history ?? []} total={(p) => p.cpu} runs={(p) => p.runsCpu} />
                </div>
                <div className="rounded-md border p-2.5">
                  <div className="font-semibold">RAM</div>
                  <div className="text-xs text-muted-foreground">
                    {`Total: ${gb(data.ramUsedBytes)} / ${gb(data.ramTotalBytes)} · Runs: ${gb(ramShare.runs)} · Other: ${gb(ramShare.other)}`}
                  </div>
                  <History title="RAM" history={data.history ?? []} total={(p) => p.ram} runs={(p) => p.runsRam} />
                </div>
              </div>
              {runs.length === 0 ? (
                <p className="text-xs text-muted-foreground">No active runs sampled yet.</p>
              ) : (
                <ul className="flex flex-col gap-1 text-xs">
                  {runs.map((run) => (
                    <li key={run.run} className="flex items-center justify-between gap-2 rounded border px-2.5 py-1.5">
                      <span className="font-mono">{run.run}</span>
                      <span className="min-w-0 flex-1 truncate font-mono text-muted-foreground" title={run.workCopy ?? undefined}>
                        {run.workCopy ?? 'Work copy missing'}
                      </span>
                      <span className="text-muted-foreground">
                        {`CPU ${formatMetric(run.cpuPercent, '%')} · RAM ${gb(run.residentBytes)}`}
                      </span>
                      {onShowRun === undefined ? null : (
                        <Button
                          type="button"
                          variant="ghost"
                          size="sm"
                          onClick={() => {
                            setOpenTab(null)
                            onShowRun(run.run)
                          }}
                        >
                          Show run
                        </Button>
                      )}
                    </li>
                  ))}
                </ul>
              )}
              <div className="text-xs">
                <span className="font-semibold">Ports</span>
                {data.ports == null ? (
                  <p className="text-muted-foreground">Ports missing.</p>
                ) : data.ports.length === 0 ? (
                  <p className="text-muted-foreground">No run has started a server.</p>
                ) : (
                  <ul>
                    {data.ports.map((each) => (
                      <li key={`${each.run}:${each.port}`} className="font-mono">{`:${each.port} · ${each.run}`}</li>
                    ))}
                  </ul>
                )}
              </div>
            </div>
          ) : openTab === 'usage' ? (
            <div className="flex flex-col gap-3 text-xs">
              <div className="flex flex-wrap items-center gap-2">
                <span className="font-semibold">
                  {usage.totalCostUsd === null
                    ? 'Cost: missing (API-equivalent estimate)'
                    : `Cost: $${usage.totalCostUsd.toFixed(2)} (API-equivalent estimate — not a subscription bill)`}
                </span>
                <span className="text-muted-foreground">
                  {`Accepted: ${usage.acceptedRuns} (${usage.acceptedFirstTry} first time)`}
                </span>
                <span className="text-muted-foreground">
                  {usage.costPerAcceptedRun === null
                    ? 'Per accepted: missing'
                    : `Per accepted: $${usage.costPerAcceptedRun.toFixed(2)}`}
                </span>
                <div className="ml-auto flex gap-1">
                  {(['project', 'workflow', 'phase', 'model'] as const).map((g) => (
                    <Button
                      key={g}
                      type="button"
                      size="sm"
                      variant={groupBy === g ? 'secondary' : 'ghost'}
                      onClick={() => setGroupBy(g)}
                    >
                      {g}
                    </Button>
                  ))}
                </div>
              </div>
              {usage.groups.length === 0 ? (
                <p className="text-muted-foreground">No usage rows recorded yet.</p>
              ) : (
                <table className="w-full text-left">
                  <thead>
                    <tr className="border-b text-muted-foreground">
                      <th className="py-1">Group</th>
                      <th className="py-1">Runs</th>
                      <th className="py-1">Cost (est.)</th>
                      <th className="py-1">Tokens</th>
                    </tr>
                  </thead>
                  <tbody>
                    {usage.groups.map((row) => (
                      <tr key={row.key} className="border-b">
                        <td className="py-1 font-mono">{row.key}</td>
                        <td className="py-1">{row.runs}</td>
                        <td className="py-1">{row.costUsd === null ? 'missing' : `$${row.costUsd.toFixed(2)}`}</td>
                        <td className="py-1">{row.tokens === null ? 'missing' : row.tokens}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
              {modelCmp.length === 0 ? null : (
                <div className="flex flex-col gap-1">
                  <span className="font-semibold">Compare models (build phase)</span>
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
                      {modelCmp.map((m) => (
                        <tr key={m.model} className="border-b">
                          <td className="py-1 font-mono">
                            {m.model}
                            {m.eligibleForBest ? '' : ' (<10 steps)'}
                          </td>
                          <td className="py-1">{m.steps}</td>
                          <td className="py-1">
                            {m.medianTokensPerSec === null ? 'missing' : m.medianTokensPerSec.toFixed(1)}
                          </td>
                          <td className="py-1">{`${Math.round(m.passRateFirstTry * 100)}%`}</td>
                          {onUseModelForBuild === undefined ? null : (
                            <td className="py-1">
                              <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onUseModelForBuild(m.model)}
                                title={`Use ${m.model} for Build on future runs`}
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
          ) : (
            <div className="flex flex-col gap-1 text-xs">
              {(data.branches ?? []).length === 0 ? (
                <p className="text-muted-foreground">No open projects with branch details.</p>
              ) : (
                (data.branches ?? []).map((b) => (
                  <div key={b.name} className="flex items-center justify-between gap-2 rounded border px-2.5 py-1.5">
                    <span className="font-semibold">{b.name}</span>
                    <span className="font-mono text-muted-foreground">{b.branch ?? 'missing'}</span>
                    <span>
                      {b.unpushed === null
                        ? 'Not pushed: missing'
                        : b.unpushed > 0
                          ? `${b.unpushed} not pushed`
                          : 'Up to date'}
                    </span>
                  </div>
                ))
              )}
            </div>
          )}
        </section>
      )}
      <footer aria-label="Status bar" className="flex h-8 items-center gap-3 overflow-hidden px-4 whitespace-nowrap">
        {shown.map((id) => {
          if (id === 'agents') {
            return (
              <button key={id} type="button" onClick={(e) => press('agents', 'computer', e.currentTarget)} className="cursor-pointer hover:underline">
                {`${data.workingCount} working · ${data.waitingCount} waiting`}
              </button>
            )
          }
          if (id === 'branch') {
            const unpushedText =
              data.unpushed === null
                ? ' · unpushed missing'
                : data.unpushed && data.unpushed > 0
                  ? ` · ${data.unpushed} not pushed`
                  : ''
            return (
              <button key={id} type="button" onClick={(e) => press('branch', 'branches', e.currentTarget)} className="cursor-pointer font-mono hover:underline">
                {`${data.branch ?? 'Branch missing'}${unpushedText}`}
              </button>
            )
          }
          if (id === 'cpu') {
            return (
              <button key={id} type="button" onClick={(e) => press('cpu', 'computer', e.currentTarget)} className="cursor-pointer hover:underline">
                {`CPU ${formatMetric(data.cpuPercent, '%')}`}
              </button>
            )
          }
          if (id === 'ram') {
            return (
              <button
                key={id}
                type="button"
                onClick={(e) => press('ram', 'computer', e.currentTarget)}
                className={cn(
                  'inline-flex cursor-pointer items-center gap-1 hover:underline',
                  ramWarn.warned && 'font-semibold text-waiting',
                )}
              >
                {ramWarn.warned ? (
                  <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className="size-3.5">
                    <path d="M12 3 2 20h20L12 3Z" />
                    <path d="M12 9v4M12 17h.01" />
                  </svg>
                ) : null}
                {`RAM ${formatMetric(ramPct, '%')}${ramWarn.warned ? ` (nearly full${ramWarn.heaviestRun === null ? '' : `: ${ramWarn.heaviestRun}`})` : ''}`}
              </button>
            )
          }
          if (id === 'disk') {
            return (
              <button key={id} type="button" onClick={(e) => press('disk', 'computer', e.currentTarget)} className="cursor-pointer hover:underline">
                {`Disk ${gb(data.freeDiskBytes)}`}
              </button>
            )
          }
          if (id === 'ports') {
            return (
              <button key={id} type="button" onClick={(e) => press('ports', 'computer', e.currentTarget)} className="cursor-pointer hover:underline">
                {`Ports ${formatMetric(data.ports?.length, '')}`}
              </button>
            )
          }
          if (id === 'limit') {
            return (
              <button key={id} type="button" onClick={(e) => press('limit', 'usage', e.currentTarget)} className="cursor-pointer hover:underline">
                {data.limitLabel ?? 'Limit missing'}
              </button>
            )
          }
          if (id === 'cost') {
            return (
              <button key={id} type="button" onClick={(e) => press('cost', 'usage', e.currentTarget)} className="cursor-pointer hover:underline">
                {todayCost === null ? 'Cost missing' : `$${todayCost.toFixed(2)} today (est.)`}
              </button>
            )
          }
          return null
        })}
      </footer>
    </div>
  )
}
