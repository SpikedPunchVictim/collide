// Export filtered runs and their phases as JSONL or CSV (ts-0446-jf).
// Uses an explicit allowlist of structured run metadata and the cost figures shown in PhaseDigest, so no prompt, reply,
// report, command, or tool text can enter an export. Missing figures remain null (JSONL) or empty (CSV), never zero.
import type { RunSummary } from '../loop/types.ts'
import type * as G from '../owner/generated.ts'
import type { OwnerClient } from '../owner/index.ts'
import type { RunFilter } from './runFilter.ts'
import { type CostSummary, type Figure, summarizeCost } from './usage.ts'

export type ExportFormat = 'jsonl' | 'csv'
export type MetricSource = 'measured' | 'reported'

export interface ExportMetric {
  readonly value: number | null
  readonly unit: string
  readonly source: MetricSource
  readonly at_least: boolean
}

export const EXPORT_METRICS = [
  { key: 'cost_usd', unit: 'USD', source: 'reported' },
  { key: 'input_tokens', unit: 'tokens', source: 'reported' },
  { key: 'output_tokens', unit: 'tokens', source: 'reported' },
  { key: 'cache_read_tokens', unit: 'tokens', source: 'reported' },
  { key: 'cache_write_tokens', unit: 'tokens', source: 'reported' },
  { key: 'cache_hit_rate', unit: 'ratio', source: 'reported' },
  { key: 'wall_ms', unit: 'ms', source: 'measured' },
  { key: 'active_ms', unit: 'ms', source: 'measured' },
  { key: 'wait_ms', unit: 'ms', source: 'measured' },
  { key: 'cpu_ms', unit: 'ms', source: 'measured' },
  { key: 'peak_memory_bytes', unit: 'bytes', source: 'measured' },
  { key: 'workspace_bytes', unit: 'bytes', source: 'measured' },
] as const

export type ExportMetricKey = (typeof EXPORT_METRICS)[number]['key']

export interface ExportRow {
  readonly scope: 'run' | 'phase'
  readonly run: string
  readonly board: string | null
  readonly tasks: readonly string[]
  readonly workflow: string
  readonly line: string
  readonly state: RunSummary['state']['state']
  readonly outcome: string | null
  readonly phase: string | null
  readonly started_ms: number | null
  readonly ended_ms: number | null
  readonly metrics: Readonly<Record<ExportMetricKey, ExportMetric>>
}

export interface RunWithRecord {
  readonly run: RunSummary
  readonly record: Pick<G.RunRecordResultOutput, 'calls' | 'phases' | 'wall_ms'>
}

const figureMetric = (
  figure: Figure,
  unit: string,
  source: MetricSource,
): ExportMetric => ({
  value: figure.value,
  unit,
  source,
  at_least: figure.atLeast,
})

const valueMetric = (
  value: number | null,
  unit: string,
  source: MetricSource,
): ExportMetric => ({
  value,
  unit,
  source,
  at_least: false,
})

function metricsOf(cost: CostSummary, wallMs: number | null): Record<ExportMetricKey, ExportMetric> {
  return {
    cost_usd: figureMetric(cost.costUsd, 'USD', 'reported'),
    input_tokens: figureMetric(cost.input, 'tokens', 'reported'),
    output_tokens: figureMetric(cost.output, 'tokens', 'reported'),
    cache_read_tokens: figureMetric(cost.cacheRead, 'tokens', 'reported'),
    cache_write_tokens: figureMetric(cost.cacheWrite, 'tokens', 'reported'),
    cache_hit_rate: valueMetric(cost.cacheHitRate, 'ratio', 'reported'),
    wall_ms: valueMetric(wallMs, 'ms', 'measured'),
    active_ms: valueMetric(cost.activeMs, 'ms', 'measured'),
    wait_ms: valueMetric(cost.waitMs, 'ms', 'measured'),
    cpu_ms: valueMetric(cost.cpuMs, 'ms', 'measured'),
    peak_memory_bytes: valueMetric(cost.peakMemoryBytes, 'bytes', 'measured'),
    workspace_bytes: valueMetric(cost.workspaceBytes, 'bytes', 'measured'),
  }
}

function spanMs(startedMs: number | null | undefined, endedMs: number | null | undefined): number | null {
  return startedMs != null && endedMs != null ? Math.max(0, endedMs - startedMs) : null
}

/** Builds structured export rows (one per run, plus one per phase) holding only metadata and shown figures. */
export function buildExportRows(entries: readonly RunWithRecord[]): ExportRow[] {
  const rows: ExportRow[] = []
  for (const { run, record } of entries) {
    const base = {
      run: run.id,
      board: run.board ?? null,
      tasks: run.tasks.map((task) => task.key),
      workflow: run.workflow,
      line: run.line,
      state: run.state.state,
      outcome: run.state.state === 'ended' ? run.state.outcome : null,
    }
    const runWallMs = record.wall_ms ?? spanMs(run.started_ms, run.ended_ms)
    rows.push({
      scope: 'run',
      ...base,
      phase: null,
      started_ms: run.started_ms,
      ended_ms: run.ended_ms ?? null,
      metrics: metricsOf(summarizeCost(record), runWallMs),
    })

    const phaseNames: string[] = []
    for (const name of [
      ...run.phases.map((phase) => phase.name),
      ...(record.phases ?? []).map((phase) => phase.phase),
    ]) {
      if (!phaseNames.includes(name)) phaseNames.push(name)
    }

    for (const name of phaseNames) {
      const summary = run.phases.find((phase) => phase.name === name)
      const startedMs = summary?.started_ms ?? null
      const endedMs = summary?.ended_ms ?? null
      rows.push({
        scope: 'phase',
        ...base,
        phase: name,
        started_ms: startedMs,
        ended_ms: endedMs,
        metrics: metricsOf(summarizeCost(record, name), spanMs(startedMs, endedMs)),
      })
    }
  }
  return rows
}

/** Serializes export rows as newline-delimited JSON. */
export function runsToJsonl(rows: readonly ExportRow[]): string {
  if (rows.length === 0) return ''
  return `${rows.map((row) => JSON.stringify(row)).join('\n')}\n`
}

/** Parses JSONL written by `runsToJsonl` back into `ExportRow` values. */
export function parseRunsJsonl(text: string): ExportRow[] {
  return text
    .split(/\r?\n/)
    .filter((line) => line.length > 0)
    .map((line) => JSON.parse(line) as ExportRow)
}

const FORMULA_START = /^(?:[=+\-@\t\r\n]|[\t\r\n ]+[=+\-@])/

/**
 * Encodes one CSV cell (RFC 4180) and neutralizes spreadsheet formula injection by prefixing strings that start with
 * `=`, `+`, `-`, `@`, tab, carriage return, newline, or whitespace before a formula character with a single quote.
 */
export function safeCsvCell(value: string | number | boolean | null | undefined): string {
  if (value == null) return ''
  let text = String(value)
  if (typeof value === 'string' && FORMULA_START.test(text)) {
    text = `'${text}`
  }
  if (/[",\r\n]/.test(text)) {
    return `"${text.replaceAll('"', '""')}"`
  }
  return text
}

const CSV_HEADER = [
  'scope',
  'run',
  'board',
  'tasks',
  'workflow',
  'line',
  'state',
  'outcome',
  'phase',
  'started_ms',
  'ended_ms',
  'metric',
  'value',
  'unit',
  'source',
  'at_least',
] as const

/** Serializes export rows as tidy CSV: one row per figure, carrying its value, unit, source, and floor flag. */
export function runsToCsv(rows: readonly ExportRow[]): string {
  const lines: string[] = [CSV_HEADER.join(',')]
  for (const row of rows) {
    const common = [
      row.scope,
      row.run,
      row.board,
      row.tasks.join(' '),
      row.workflow,
      row.line,
      row.state,
      row.outcome,
      row.phase,
      row.started_ms,
      row.ended_ms,
    ]
    for (const { key } of EXPORT_METRICS) {
      const metric = row.metrics[key]
      lines.push(
        [...common, key, metric.value, metric.unit, metric.source, metric.at_least]
          .map(safeCsvCell)
          .join(','),
      )
    }
  }
  return `${lines.join('\n')}\n`
}

export interface ExportResult {
  readonly format: ExportFormat
  readonly filename: string
  readonly mimeType: string
  readonly content: string
  readonly rows: readonly ExportRow[]
}

/** Reads `run.record` for each run in the filtered list and formats the export. */
export async function exportRuns(
  owner: OwnerClient,
  runs: readonly RunSummary[],
  filter: RunFilter,
  format: ExportFormat,
): Promise<ExportResult> {
  const entries = await Promise.all(
    runs.map(async (run) => ({
      run,
      record: await owner.rpc('run.record', { run: run.id }),
    })),
  )
  const rows = buildExportRows(entries)
  const isJsonl = format === 'jsonl'
  return {
    format,
    filename: `collide-runs-${filter}.${format}`,
    mimeType: isJsonl ? 'application/x-ndjson;charset=utf-8' : 'text/csv;charset=utf-8',
    content: isJsonl ? runsToJsonl(rows) : runsToCsv(rows),
    rows,
  }
}

/** Delay before revoking a browser download blob URL so the browser can finish reading it. */
export const BLOB_REVOKE_DELAY_MS = 60_000

function inTauriShell(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

/**
 * Saves an export result using the shell's native save dialog inside the Tauri desktop app (where `<a download>` is
 * cancelled by WKWebView), or falls back to a browser blob download otherwise.
 */
export async function saveExport(
  result: Pick<ExportResult, 'content' | 'filename' | 'mimeType'>,
  owner?: OwnerClient,
  options?: { readonly shell?: boolean },
): Promise<{ readonly path: string | null } | null> {
  const useShell = options?.shell ?? (owner !== undefined && inTauriShell())
  if (useShell) {
    if (owner === undefined) throw new Error('cannot save in desktop shell without an owner client')
    return owner.rpc('shell.save_file', { filename: result.filename, content: result.content })
  }
  downloadExport(result)
  return null
}

/** Saves an export result through a browser blob download, deferring URL revocation so reads complete. */
export function downloadExport(result: Pick<ExportResult, 'content' | 'filename' | 'mimeType'>): void {
  const blob = new Blob([result.content], { type: result.mimeType })
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = result.filename
  document.body.append(link)
  link.click()
  link.remove()
  setTimeout(() => URL.revokeObjectURL(url), BLOB_REVOKE_DELAY_MS)
}
