// Footer status bar and rising metrics sheet (ts-0564-sb; note 112): shows agents working/waiting, branch, CPU,
// RAM, free disk, open ports, and tightest limit on every page (Settings too). Clicking any item raises the sheet over
// the page without losing state; clicking again, Escape, or clicking outside closes it. Missing figures say "missing".
import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import {
  type RunMemoryShare,
  type StatusItemId,
  formatMetric,
  memoryWarning,
  splitShare,
  visibleStatusItems,
} from './status-bar.ts'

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
  readonly openPortsCount?: number | null
  readonly limitLabel?: string | null
  readonly runs?: readonly RunMemoryShare[]
  readonly branches?: readonly { readonly name: string; readonly branch: string; readonly unpushed: number }[]
}

const DEFAULT_ENABLED: readonly StatusItemId[] = ['agents', 'branch', 'cpu', 'ram', 'disk', 'ports', 'limit']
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

export function StatusBar({ data, onShowRun }: { readonly data: StatusBarData; readonly onShowRun?: (run: string) => void }) {
  const [enabled, setEnabled] = useState<readonly StatusItemId[]>(() => readPrefs())
  const [width, setWidth] = useState(() => (typeof window === 'undefined' ? 1280 : window.innerWidth))
  const [openTab, setOpenTab] = useState<'computer' | 'branches' | null>(null)
  const rootRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const onResize = () => setWidth(window.innerWidth)
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])

  useEffect(() => {
    if (openTab === null) return
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setOpenTab(null)
    }
    const onDown = (event: MouseEvent) => {
      if (rootRef.current !== null && !rootRef.current.contains(event.target as Node)) {
        setOpenTab(null)
      }
    }
    window.addEventListener('keydown', onKey)
    window.addEventListener('mousedown', onDown)
    return () => {
      window.removeEventListener('keydown', onKey)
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

  const press = (target: 'computer' | 'branches') => {
    setOpenTab((cur) => (cur === target ? null : target))
  }

  return (
    <div ref={rootRef} className="relative sticky bottom-0 z-20 border-t bg-chrome text-xs">
      {openTab === null ? null : (
        <section
          role="dialog"
          aria-label="Metrics sheet"
          className="absolute right-0 bottom-full left-0 z-30 flex max-h-[55vh] flex-col gap-3 overflow-y-auto border-t bg-card p-4 shadow-pop"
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
            <div className="ml-auto flex flex-wrap items-center gap-1.5">
              {(['agents', 'branch', 'cpu', 'ram', 'disk', 'ports', 'limit'] as const).map((id) => (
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
            <Button type="button" size="sm" variant="ghost" onClick={() => setOpenTab(null)}>
              Close
            </Button>
          </div>
          {openTab === 'computer' ? (
            <div className="flex flex-col gap-2 text-sm">
              {ramWarn.warned ? (
                <p role="status" className="font-medium text-waiting">
                  {`Memory is nearly full (${formatMetric(ramPct, '%')})${ramWarn.heaviestRun === null ? '' : ` — ${ramWarn.heaviestRun} holds the most`}.`}
                </p>
              ) : null}
              <div className="grid gap-2 sm:grid-cols-2">
                <div className="rounded-md border p-2.5">
                  <div className="font-semibold">CPU</div>
                  <div className="text-xs text-muted-foreground">
                    {`Total: ${formatMetric(data.cpuPercent, '%')} · Runs: ${formatMetric(cpuShare.runs, '%')} · Other: ${formatMetric(cpuShare.other, '%')}`}
                  </div>
                </div>
                <div className="rounded-md border p-2.5">
                  <div className="font-semibold">RAM</div>
                  <div className="text-xs text-muted-foreground">
                    {`Total: ${gb(data.ramUsedBytes)} / ${gb(data.ramTotalBytes)} · Runs: ${gb(ramShare.runs)} · Other: ${gb(ramShare.other)}`}
                  </div>
                </div>
              </div>
              {runs.length === 0 ? (
                <p className="text-xs text-muted-foreground">No active runs sampled yet.</p>
              ) : (
                <ul className="flex flex-col gap-1 text-xs">
                  {runs.map((run) => (
                    <li key={run.run} className="flex items-center justify-between gap-2 rounded border px-2.5 py-1.5">
                      <span className="font-mono">{run.run}</span>
                      <span className="text-muted-foreground">
                        {`CPU ${formatMetric(run.cpuPercent, '%')} · RAM ${gb(run.residentBytes)}`}
                      </span>
                      {onShowRun === undefined ? null : (
                        <Button type="button" variant="ghost" size="sm" onClick={() => onShowRun(run.run)}>
                          Open run
                        </Button>
                      )}
                    </li>
                  ))}
                </ul>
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
                    <span className="font-mono text-muted-foreground">{b.branch}</span>
                    <span>{b.unpushed > 0 ? `${b.unpushed} not pushed` : 'Up to date'}</span>
                  </div>
                ))
              )}
            </div>
          )}
        </section>
      )}
      <footer aria-label="Status bar" className="flex flex-wrap items-center gap-3 px-4 py-1.5">
        {shown.map((id) => {
          if (id === 'agents') {
            return (
              <button key={id} type="button" onClick={() => press('computer')} className="cursor-pointer hover:underline">
                {`${data.workingCount} working · ${data.waitingCount} waiting`}
              </button>
            )
          }
          if (id === 'branch') {
            return (
              <button key={id} type="button" onClick={() => press('branches')} className="cursor-pointer font-mono hover:underline">
                {data.branch ?? 'no branch'}
              </button>
            )
          }
          if (id === 'cpu') {
            return (
              <button key={id} type="button" onClick={() => press('computer')} className="cursor-pointer hover:underline">
                {`CPU ${formatMetric(data.cpuPercent, '%')}`}
              </button>
            )
          }
          if (id === 'ram') {
            return (
              <button
                key={id}
                type="button"
                onClick={() => press('computer')}
                className={cn('cursor-pointer hover:underline', ramWarn.warned && 'font-semibold text-waiting')}
              >
                {`RAM ${formatMetric(ramPct, '%')}${ramWarn.warned ? ' (nearly full)' : ''}`}
              </button>
            )
          }
          if (id === 'disk') {
            return (
              <button key={id} type="button" onClick={() => press('computer')} className="cursor-pointer hover:underline">
                {`Disk ${gb(data.freeDiskBytes)}`}
              </button>
            )
          }
          if (id === 'ports') {
            return (
              <button key={id} type="button" onClick={() => press('computer')} className="cursor-pointer hover:underline">
                {`Ports ${formatMetric(data.openPortsCount, '')}`}
              </button>
            )
          }
          if (id === 'limit') {
            return (
              <button key={id} type="button" onClick={() => press('computer')} className="cursor-pointer hover:underline">
                {data.limitLabel ?? 'No limit'}
              </button>
            )
          }
          return null
        })}
      </footer>
    </div>
  )
}
