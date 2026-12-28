// Status bar and metrics sheet rules (ts-0564-sb): shares, narrow-window drop order, nearly-full memory warning,
// and missing-figure formatting (a figure that cannot be read is "missing", never zero).

export type StatusItemId = 'agents' | 'branch' | 'cpu' | 'ram' | 'disk' | 'ports' | 'cost' | 'limit'

/** Items that stay visible even in the narrowest window. */
export const PINNED_STATUS_ITEMS: readonly StatusItemId[] = ['agents', 'cpu', 'ram', 'limit']

/** Order in which optional items drop as the window narrows (first dropped listed first). */
export const STATUS_DROP_ORDER: readonly StatusItemId[] = ['ports', 'disk', 'branch', 'cost']

/** Memory pressure threshold where the bar warns and names the heaviest run. */
export const RAM_WARN_FRACTION = 0.85

export interface RunMemoryShare {
  readonly run: string
  readonly cpuPercent: number | null
  readonly residentBytes: number | null
}

/** Formats a numeric reading, returning "missing" when null/undefined/NaN (never 0). */
export function formatMetric(value: number | null | undefined, unit: string, digits = 0): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return 'missing'
  return `${value.toFixed(digits)}${unit}`
}

/** Splits total usage into the runs' share and everything else. */
export function splitShare(
  total: number | null,
  runsSum: number | null,
): { readonly runs: number | null; readonly other: number | null } {
  if (total === null || !Number.isFinite(total)) return { runs: null, other: null }
  if (runsSum === null || !Number.isFinite(runsSum)) return { runs: null, other: null }
  const clampedRuns = Math.max(0, Math.min(total, runsSum))
  return { runs: clampedRuns, other: Math.max(0, total - clampedRuns) }
}

/** Returns the subset of enabled items that fit at `widthPx`, dropping optional items in fixed order. */
export function visibleStatusItems(enabled: readonly StatusItemId[], widthPx: number): StatusItemId[] {
  const maxItems = widthPx >= 1100 ? enabled.length : widthPx >= 900 ? 6 : widthPx >= 700 ? 5 : 4
  const keep = new Set<StatusItemId>(enabled)
  for (const droppable of STATUS_DROP_ORDER) {
    if (keep.size <= maxItems) break
    if (!PINNED_STATUS_ITEMS.includes(droppable)) keep.delete(droppable)
  }
  return enabled.filter((id) => keep.has(id))
}

/** Detects nearly-full memory and identifies the run holding the most resident memory. */
export function memoryWarning(
  usedBytes: number | null,
  totalBytes: number | null,
  runs: readonly RunMemoryShare[],
): { readonly warned: boolean; readonly fraction: number | null; readonly heaviestRun: string | null } {
  if (
    usedBytes === null ||
    totalBytes === null ||
    !Number.isFinite(usedBytes) ||
    !Number.isFinite(totalBytes) ||
    totalBytes <= 0
  ) {
    return { warned: false, fraction: null, heaviestRun: null }
  }
  const fraction = usedBytes / totalBytes
  if (fraction < RAM_WARN_FRACTION) {
    return { warned: false, fraction, heaviestRun: null }
  }
  const heaviest = [...runs]
    .filter((r) => r.residentBytes !== null)
    .sort((a, b) => (b.residentBytes ?? 0) - (a.residentBytes ?? 0))[0]
  return { warned: true, fraction, heaviestRun: heaviest?.run ?? null }
}

/** The processor's ticks since the machine started. */
export interface CpuTicks {
  readonly busy: number
  readonly total: number
}

/** The share of the processor in use between two readings, 0 to 100; `null` when it cannot be told. */
export function cpuPercent(before: CpuTicks | null, after: CpuTicks | null): number | null {
  if (before === null || after === null) return null
  const total = after.total - before.total
  const busy = after.busy - before.busy
  if (total <= 0 || busy < 0) return null
  return Math.min(100, (busy / total) * 100)
}

/**
 * A run's share of the whole processor between two readings of its CPU time, so it compares with `cpuPercent`. A sum
 * that went down (a child process ended and took its time with it) cannot be told.
 */
export function runCpuPercent(
  beforeNanos: number | null,
  afterNanos: number,
  elapsedMs: number,
  cpus: number | null,
): number | null {
  if (beforeNanos === null || cpus === null || cpus <= 0 || elapsedMs <= 0) return null
  const spent = afterNanos - beforeNanos
  if (spent < 0) return null
  return Math.min(100, (spent / (elapsedMs * 1_000_000 * cpus)) * 100)
}

/** How far back the sheet's chart goes. */
export const HISTORY_MS = 5 * 60_000

export interface HistoryPoint {
  readonly atMs: number
  readonly cpu: number | null
  readonly runsCpu: number | null
  readonly ram: number | null
  readonly runsRam: number | null
}

export function pushHistory(history: readonly HistoryPoint[], point: HistoryPoint): HistoryPoint[] {
  return [...history.filter((each) => point.atMs - each.atMs <= HISTORY_MS), point]
}

/** The SVG polylines of one series of percentages over the last five minutes; a missing figure breaks the line. */
export function historyLines(
  history: readonly HistoryPoint[],
  pick: (point: HistoryPoint) => number | null,
  width: number,
  height: number,
): string[] {
  const now = history.at(-1)?.atMs ?? 0
  const lines: string[][] = [[]]
  for (const point of history) {
    const value = pick(point)
    if (value === null) {
      lines.push([])
      continue
    }
    const x = width - ((now - point.atMs) / HISTORY_MS) * width
    const y = height - (Math.max(0, Math.min(100, value)) / 100) * height
    lines.at(-1)?.push(`${x.toFixed(1)},${y.toFixed(1)}`)
  }
  return lines.filter((each) => each.length > 1).map((each) => each.join(' '))
}
