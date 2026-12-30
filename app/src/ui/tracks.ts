// Pure helpers for Tracks over the in-app agent's UI state (0.11; ts-0429-af): run query rows, filtering, clock
// window matching, sorting (with `phase:<name>` and missing values always last), lens bands with each row's sort value,
// and saving a Tracks view with its filter and sort (and never its clock window). No React import.
import { clockWords } from '../lib/format.ts'
import { dollarsWords } from '../loop/budget.ts'
import type { RunSummary } from '../loop/types.ts'
import type { UsageQueryResultOutput } from '../owner/generated.ts'
import { durationWords } from '../runs/track.ts'
import type { FoldStore } from '../tasks/folds.ts'
import type { Chip, ClockWindow, Lens, Sort, TracksFilter, TracksSortKey, TracksView } from './state.ts'

/** The keys of a `query(subject: 'runs')` row that `fields` may name (0.11). `id` is always returned. */
export const RUN_QUERY_FIELDS = [
  'id',
  'task',
  'status',
  'workflow',
  'started',
  'total_seconds',
  'wait_seconds',
  'spend_usd',
  'phases',
] as const
export type RunQueryField = (typeof RUN_QUERY_FIELDS)[number]

export interface RunQueryOptions {
  readonly nowMs?: number
  /** Total wait time in ms per run id, e.g. summed from `run.usage`. Absent or null means unknown (`null`). */
  readonly waitMsByRun?: ReadonlyMap<string, number | null>
}

export interface RunQueryRow {
  readonly id: string
  readonly task: string | null
  readonly status: string
  readonly workflow: string
  /** Local ISO 8601 start time with explicit offset (`Z` on UTC), matching `set_view`'s local `HH:MM` window. */
  readonly started: string
  readonly total_seconds: number | null
  readonly wait_seconds: number | null
  readonly spend_usd: number | null
  /** Seconds per phase from the run's spans. A phase with no span has value `null`; absent phases have no key. */
  readonly phases: Record<string, number | null>
}

function localIsoString(ms: number): string {
  const date = new Date(ms)
  const offsetMin = -date.getTimezoneOffset()
  if (offsetMin === 0) return date.toISOString()
  const sign = offsetMin >= 0 ? '+' : '-'
  const abs = Math.abs(offsetMin)
  const pad = (n: number, width = 2) => String(n).padStart(width, '0')
  return (
    `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}` +
    `T${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}.${pad(date.getMilliseconds(), 3)}` +
    `${sign}${pad(Math.floor(abs / 60))}:${pad(abs % 60)}`
  )
}

/** Unique phase names across `runs`, in first-seen order. */
export function phasesOfRuns(runs: readonly Pick<RunSummary, 'phases'>[]): string[] {
  const seen = new Set<string>()
  for (const run of runs) {
    for (const phase of run.phases) seen.add(phase.name)
  }
  return [...seen]
}

/**
 * Total wait time in milliseconds per run id from `run.usage`, or an empty map when usage is absent. A run whose steps
 * carry no numeric `wait_ms` maps to `null` (unknown, never zero).
 */
export function waitMsByRunFromUsage(usage: UsageQueryResultOutput | null): Map<string, number | null> {
  const out = new Map<string, number | null>()
  if (usage === null) return out
  for (const step of usage.steps) {
    const prev = out.get(step.run) ?? null
    if (typeof step.wait_ms === 'number') out.set(step.run, (prev ?? 0) + step.wait_ms)
    else if (!out.has(step.run)) out.set(step.run, null)
  }
  return out
}

/**
 * Wall-clock seconds for `phaseName` across a run's spans (0.13). Sums multiple rounds of the same phase. Returns
 * `null` when the phase has no span (`started_ms == null`) or no end when `nowMs` is omitted.
 */
export function phaseSecondsOf(run: RunSummary, phaseName: string, nowMs?: number): number | null {
  let total = 0
  let found = false
  for (const phase of run.phases) {
    if (phase.name !== phaseName || phase.started_ms == null) continue
    const end = phase.ended_ms ?? run.ended_ms ?? nowMs
    if (end == null) continue
    total += Math.max(0, (end - phase.started_ms) / 1000)
    found = true
  }
  return found ? total : null
}

/** Seconds for every phase declared on `run`. A phase with no span maps to `null`. */
export function phasesSecondsOf(run: RunSummary, nowMs?: number): Record<string, number | null> {
  const names = [...new Set(run.phases.map((phase) => phase.name))]
  const out: Record<string, number | null> = {}
  for (const name of names) out[name] = phaseSecondsOf(run, name, nowMs)
  return out
}

/** Total wall-clock seconds for `run`, or `null` while running without `nowMs`. */
export function totalSecondsOf(run: RunSummary, nowMs?: number): number | null {
  const end = run.ended_ms ?? nowMs
  if (end == null) return null
  return Math.max(0, (end - run.started_ms) / 1000)
}

/** Total spend across `run`'s phases in USD, or `null` when no phase reports a figure. */
export function runSpendOf(run: RunSummary): number | null {
  const known = run.phases.flatMap((phase) => (phase.spend_usd == null ? [] : [phase.spend_usd]))
  return known.length === 0 ? null : known.reduce((a, b) => a + b, 0)
}

/** Wait seconds for `run`, or `null` when unknown. */
export function waitSecondsOf(run: RunSummary, waitMsByRun?: ReadonlyMap<string, number | null>): number | null {
  const ms = waitMsByRun?.get(run.id)
  return typeof ms === 'number' ? Math.max(0, ms / 1000) : null
}

/** One run as `query(subject: 'runs')` returns it (0.11). */
export function runRowOf(run: RunSummary, options: RunQueryOptions = {}): RunQueryRow {
  return {
    id: run.id,
    task: run.tasks[0]?.key ?? null,
    status: run.state.state,
    workflow: run.workflow,
    started: localIsoString(run.started_ms),
    total_seconds: totalSecondsOf(run, options.nowMs),
    wait_seconds: waitSecondsOf(run, options.waitMsByRun),
    spend_usd: runSpendOf(run),
    phases: phasesSecondsOf(run, options.nowMs),
  }
}

/** Whether `run` matches a Tracks filter (`status`, `task`, `workflow`, `ids`). */
export function matchesRun(run: RunSummary, filter: TracksFilter): boolean {
  if (filter.status !== undefined && filter.status.length > 0 && !filter.status.includes(run.state.state)) {
    return false
  }
  if (
    filter.task !== undefined &&
    filter.task.length > 0 &&
    !run.tasks.some((task) => filter.task!.includes(task.key))
  ) {
    return false
  }
  if (filter.workflow !== undefined && filter.workflow.length > 0 && !filter.workflow.includes(run.workflow)) {
    return false
  }
  if (filter.ids !== undefined && filter.ids.length > 0 && !filter.ids.includes(run.id)) {
    return false
  }
  return true
}

function clockMinutes(hhmm: string): number {
  return Number(hhmm.slice(0, 2)) * 60 + Number(hhmm.slice(3, 5))
}

/** Whether `run` overlaps the local clock window `{ from, to }` (`HH:MM`). Handles windows that wrap midnight. */
export function inClockWindow(run: RunSummary, window: ClockWindow, nowMs?: number): boolean {
  const start = new Date(run.started_ms)
  const year = start.getFullYear()
  const month = start.getMonth()
  const day = start.getDate()
  const at = (dayOffset: number, mins: number) =>
    new Date(year, month, day + dayOffset, Math.floor(mins / 60), mins % 60).getTime()
  const fromMins = clockMinutes(window.from)
  const toMins = clockMinutes(window.to)
  const endMs = run.ended_ms ?? nowMs ?? run.started_ms
  if (toMins >= fromMins) {
    return run.started_ms <= at(0, toMins) && endMs >= at(0, fromMins)
  }
  return (
    (run.started_ms <= at(1, toMins) && endMs >= at(0, fromMins)) ||
    (run.started_ms <= at(0, toMins) && endMs >= at(-1, fromMins))
  )
}

/** The numeric value a Tracks sort compares for `run`, or `null` when the value is missing. */
export function sortValueOf(run: RunSummary, by: TracksSortKey, options: RunQueryOptions = {}): number | null {
  if (by.startsWith('phase:')) return phaseSecondsOf(run, by.slice('phase:'.length), options.nowMs)
  switch (by) {
    case 'total':
      return totalSecondsOf(run, options.nowMs)
    case 'start':
      return run.started_ms
    case 'end':
      return run.ended_ms ?? null
    case 'spend':
      return runSpendOf(run)
    case 'wait':
      return waitSecondsOf(run, options.waitMsByRun)
    default:
      return null
  }
}

/** Sorts runs by `sort`. A missing value (`null`) always sorts last, for both ascending and descending. */
export function sortRuns<R extends RunSummary>(
  runs: readonly R[],
  sort: Sort<TracksSortKey>,
  options: RunQueryOptions = {},
): R[] {
  return [...runs].sort((a, b) => {
    const va = sortValueOf(a, sort.by, options)
    const vb = sortValueOf(b, sort.by, options)
    if (va === null && vb === null) return 0
    if (va === null) return 1
    if (vb === null) return -1
    return sort.dir === 'asc' ? va - vb : vb - va
  })
}

/** Applies a Tracks view's filter, clock window, and sort to `runs`. */
export function arrangeTracks<R extends RunSummary>(
  runs: readonly R[],
  view: TracksView,
  options: RunQueryOptions = {},
): R[] {
  const filtered = runs.filter(
    (run) => matchesRun(run, view.filter) && (view.window === null || inClockWindow(run, view.window, options.nowMs)),
  )
  return view.sort === null ? filtered : sortRuns(filtered, view.sort, options)
}

/** A Tracks sort value in words for a band row. */
export function formatSortValue(by: TracksSortKey, value: number | null): string {
  if (value === null) return '—'
  if (by === 'spend') return dollarsWords(value)
  if (by === 'start' || by === 'end') return clockWords(value)
  return durationWords(Math.round(value * 1000))
}

export interface TracksBandRow {
  readonly run: RunSummary
  readonly sortValue: number | null
  /** Formatted sort value for display on the row, or null when no sort is active. */
  readonly sortLabel: string | null
  readonly dimmed: boolean
}

export interface TracksBand {
  readonly name: string
  readonly reason: string | null
  readonly notGrouped: boolean
  readonly rows: readonly TracksBandRow[]
}

/**
 * Arranges `runs` into bands for a Tracks lens (`show_groups`), writing the active sort value on each row.
 * Runs left out of every group appear in a trailing "Not grouped" band when `lens.rest === 'dim'`, or are omitted
 * when `lens.rest === 'hide'`.
 */
export function tracksBandsOf(
  runs: readonly RunSummary[],
  lens: Lens,
  sort: Sort<TracksSortKey> | null,
  options: RunQueryOptions = {},
): TracksBand[] {
  const byId = new Map(runs.map((run) => [run.id, run]))
  const grouped = new Set<string>()
  const toRow = (run: RunSummary, dimmed: boolean): TracksBandRow => {
    const sortValue = sort === null ? null : sortValueOf(run, sort.by, options)
    return {
      run,
      sortValue,
      sortLabel: sort === null ? null : formatSortValue(sort.by, sortValue),
      dimmed,
    }
  }
  const bands: TracksBand[] = lens.groups.map((group) => {
    const members: RunSummary[] = []
    for (const id of group.ids) {
      grouped.add(id)
      const found = byId.get(id)
      if (found !== undefined) members.push(found)
    }
    const ordered = sort === null ? members : sortRuns(members, sort, options)
    return {
      name: group.name,
      reason: group.reason,
      notGrouped: false,
      rows: ordered.map((run) => toRow(run, false)),
    }
  })
  if (lens.rest === 'dim') {
    const rest = runs.filter((run) => !grouped.has(run.id))
    if (rest.length > 0) {
      const ordered = sort === null ? rest : sortRuns(rest, sort, options)
      bands.push({
        name: 'Not grouped',
        reason: null,
        notGrouped: true,
        rows: ordered.map((run) => toRow(run, true)),
      })
    }
  }
  return bands
}

/** A personal Tracks view: keeps its filter and sort, and never its clock window (0.11). */
export interface SavedTracksView {
  readonly name: string
  readonly surface: 'tracks'
  readonly filter: TracksFilter
  readonly sort: Sort<TracksSortKey> | null
}

export type SaveTracksViewResult =
  | { readonly view: SavedTracksView; readonly droppedWindow: boolean }
  | { readonly why: string }

function cloneTracksFilter(filter: TracksFilter): TracksFilter {
  const out: Record<string, string[]> = {}
  for (const key of ['status', 'task', 'workflow', 'ids'] as const) {
    const values = filter[key]
    if (values !== undefined) out[key] = [...values]
  }
  return out
}

function hasFilter(filter: TracksFilter): boolean {
  return Object.values(filter).some((values) => values !== undefined && values.length > 0)
}

/**
 * Builds the saved personal view from a Tracks `set_view` chip: keeps its filter and sort, drops its clock window,
 * and says whether a window was dropped (0.11).
 */
export function savedTracksViewOf(chip: Chip, name: string): SaveTracksViewResult {
  const title = name.trim()
  if (title === '') return { why: 'Give the view a name.' }
  if (chip.tool !== 'set_view' || chip.tracksView === undefined) {
    return { why: 'Only a change of the Tracks view can be saved as one.' }
  }
  const { filter, sort, window } = chip.tracksView
  if (!hasFilter(filter) && sort === null) {
    return {
      why:
        window !== null
          ? 'This change sets only a window, which a saved Tracks view does not keep.'
          : 'This change sets nothing a view could keep.',
    }
  }
  return {
    view: {
      name: title,
      surface: 'tracks',
      filter: cloneTracksFilter(filter),
      sort: sort === null ? null : { by: sort.by, dir: sort.dir },
    },
    droppedWindow: window !== null,
  }
}

export function tracksViewsKey(boardId: string): string {
  return `collide.tracks.views:${boardId}`
}

/** Reads saved personal Tracks views for `boardId`. Invalid entries are skipped. */
export function readSavedTracksViews(store: FoldStore | null, boardId: string): SavedTracksView[] {
  try {
    const raw = store?.getItem(tracksViewsKey(boardId)) ?? null
    if (raw === null) return []
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    const out: SavedTracksView[] = []
    for (const entry of parsed) {
      if (typeof entry !== 'object' || entry === null) continue
      const record = entry as { name?: unknown; surface?: unknown; filter?: unknown; sort?: unknown }
      if (typeof record.name !== 'string' || record.name.trim() === '' || record.surface !== 'tracks') continue
      const filter =
        typeof record.filter === 'object' && record.filter !== null && !Array.isArray(record.filter)
          ? cloneTracksFilter(record.filter as TracksFilter)
          : {}
      const sortRaw = record.sort as { by?: unknown; dir?: unknown } | null | undefined
      const sort: Sort<TracksSortKey> | null =
        sortRaw != null &&
        typeof sortRaw === 'object' &&
        typeof sortRaw.by === 'string' &&
        (sortRaw.dir === 'asc' || sortRaw.dir === 'desc')
          ? { by: sortRaw.by as TracksSortKey, dir: sortRaw.dir }
          : null
      out.push({ name: record.name, surface: 'tracks', filter, sort })
    }
    return out
  } catch {
    return []
  }
}

/** Saves (or overwrites by name) a personal Tracks view in `store`, never persisting any window. */
export function saveTracksView(
  store: FoldStore | null,
  boardId: string,
  view: SavedTracksView,
): SavedTracksView[] {
  const existing = readSavedTracksViews(store, boardId).filter((each) => each.name !== view.name)
  const sanitized: SavedTracksView = {
    name: view.name.trim(),
    surface: 'tracks',
    filter: cloneTracksFilter(view.filter),
    sort: view.sort === null ? null : { by: view.sort.by, dir: view.sort.dir },
  }
  const next = [...existing, sanitized]
  try {
    store?.setItem(tracksViewsKey(boardId), JSON.stringify(next))
  } catch {
    // Storage that cannot be written leaves the save for this session only.
  }
  return next
}

/** Deletes a saved personal Tracks view by name. */
export function deleteSavedTracksView(
  store: FoldStore | null,
  boardId: string,
  name: string,
): SavedTracksView[] {
  const next = readSavedTracksViews(store, boardId).filter((each) => each.name !== name)
  try {
    store?.setItem(tracksViewsKey(boardId), JSON.stringify(next))
  } catch {
    // Ignore write failure.
  }
  return next
}
