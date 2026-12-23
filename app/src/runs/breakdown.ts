// The time breakdown of a run's tool calls (0.11, Tool-call time breakdown): the filters as `run.calls` takes them and
// as CEL, the table's rows and the timeline's. Plain functions over data, so each rule is tested with no page.
import { secondWords } from '../lib/format.ts'
import type * as G from '../owner/generated.ts'

export type Calls = G.RunCallsResultOutput
export type Call = Calls['calls'][number]

export interface CallFilters {
  readonly tool: string | null
  readonly minMs: number | null
  readonly fromMs: number | null
  readonly toMs: number | null
}

export const NO_FILTERS: CallFilters = { tool: null, minMs: null, fromMs: null, toMs: null }

export function callParams(run: string, phase: string | null, filters: CallFilters): G.RunCallsParamsInput {
  return {
    run,
    ...(phase === null ? {} : { phase }),
    ...(filters.tool === null ? {} : { tool: filters.tool }),
    ...(filters.minMs === null ? {} : { min_duration_ms: filters.minMs }),
    ...(filters.fromMs === null ? {} : { from_ms: filters.fromMs }),
    ...(filters.toMs === null ? {} : { to_ms: filters.toMs }),
  }
}

/** The filters as one CEL expression over a call, or null with none. It says what `run.calls` matches. */
export function callCel(phase: string | null, filters: CallFilters): string | null {
  const terms: string[] = []
  if (phase !== null) terms.push(`phase == ${JSON.stringify(phase)}`)
  if (filters.tool !== null) terms.push(`tool == ${JSON.stringify(filters.tool)}`)
  if (filters.minMs !== null) terms.push(`duration_ms >= ${filters.minMs}`)
  // A call is in the window when it overlaps it.
  if (filters.toMs !== null) terms.push(`started_ms <= ${filters.toMs}`)
  if (filters.fromMs !== null) terms.push(`ended_ms >= ${filters.fromMs}`)
  return terms.length === 0 ? null : terms.join(' && ')
}

export const toolName = (call: Call): string => call.tool ?? 'unnamed tool'

/** The table's row of a call: its tool, and for Bash each executable of the line too, since only the line is timed. */
export function rowName(call: Call): string {
  if (call.tool !== 'Bash' || call.command == null) return toolName(call)
  const executables = new Set(call.command.split('; ').map((command) => command.split(' ')[0]))
  return `Bash · ${[...executables].join(', ')}`
}

export interface BreakdownRow {
  readonly name: string
  /** The tool the row filters to, absent for calls the agent did not name. */
  readonly tool: string | null
  readonly calls: number
  readonly totalMs: number
  /** Of the sum of all rows, 0 to 1. */
  readonly share: number
  /** Over whole calls; null when none has ended. */
  readonly medianMs: number | null
  readonly maxMs: number | null
  readonly errors: number
  readonly phases: readonly string[]
}

function median(sorted: readonly number[]): number | null {
  if (sorted.length === 0) return null
  const half = sorted.length >> 1
  return sorted.length % 2 === 1 ? sorted[half]! : Math.round((sorted[half - 1]! + sorted[half]!) / 2)
}

function groupBy(calls: readonly Call[], name: (call: Call) => string): Map<string, Call[]> {
  const groups = new Map<string, Call[]>()
  for (const call of calls) {
    const group = groups.get(name(call))
    if (group === undefined) groups.set(name(call), [call])
    else group.push(call)
  }
  return groups
}

/** The rows, the one that took longest first. */
export function breakdownRows(calls: readonly Call[]): BreakdownRow[] {
  const sum = calls.reduce((total, call) => total + (call.counted_ms ?? 0), 0)
  return [...groupBy(calls, rowName)]
    .map(([name, own]) => {
      const totalMs = own.reduce((total, call) => total + (call.counted_ms ?? 0), 0)
      const durations = own.flatMap((call) => (call.duration_ms == null ? [] : [call.duration_ms])).sort((a, b) => a - b)
      return {
        name,
        tool: own[0]!.tool ?? null,
        calls: own.length,
        totalMs,
        share: sum === 0 ? 0 : totalMs / sum,
        medianMs: median(durations),
        maxMs: durations.at(-1) ?? null,
        errors: own.filter((call) => call.result === 'failed' || call.result === 'refused').length,
        phases: [...new Set(own.map((call) => call.phase))],
      }
    })
    .sort((a, b) => b.totalMs - a.totalMs || a.name.localeCompare(b.name))
}

export function durationWords(ms: number | null | undefined): string {
  if (ms == null) return 'not reported'
  if (ms < 1000) return `${ms} ms`
  if (ms < 60_000) return `${(ms / 1000).toFixed(1)} s`
  const seconds = Math.round(ms / 1000)
  return `${Math.floor(seconds / 60)} m ${seconds % 60} s`
}

const RESULT_WORDS = { ok: 'succeeded', failed: 'failed', refused: 'refused' } as const

export interface Bar {
  readonly call: Call
  /** Percent of the axis. */
  readonly left: number
  readonly width: number
  readonly failed: boolean
  readonly words: readonly string[]
}

export interface Timeline {
  readonly startMs: number
  readonly endMs: number
  readonly rows: readonly { readonly tool: string; readonly bars: readonly Bar[] }[]
  readonly marks: readonly { readonly phase: string; readonly left: number }[]
}

/**
 * One row for each tool of `shown`, on the clock of everything in `all` (the run or the phase with no filter), so a
 * filter moves no bar. A call's number, k of n, counts the calls of its tool in `all`.
 */
export function timeline(all: Calls, shown: readonly Call[]): Timeline {
  const starts = [...all.calls.map((call) => call.started_ms), ...all.phases.map((phase) => phase.started_ms)]
  const ends = [
    ...all.calls.map((call) => call.ended_ms ?? call.started_ms),
    ...all.phases.map((phase) => phase.ended_ms ?? phase.started_ms),
  ]
  const startMs = starts.length === 0 ? 0 : Math.min(...starts)
  const endMs = Math.max(startMs + 1, ...ends)
  const at = (ms: number) => ((ms - startMs) / (endMs - startMs)) * 100
  const numbers = new Map<string, { k: number; n: number }>()
  for (const own of groupBy(all.calls, toolName).values()) {
    own.forEach((call, index) => numbers.set(`${call.phase}/${call.call_id}`, { k: index + 1, n: own.length }))
  }
  const bar = (call: Call): Bar => {
    const number = numbers.get(`${call.phase}/${call.call_id}`)
    const result = call.result == null ? 'no result reported' : RESULT_WORDS[call.result]
    return {
      call,
      left: at(call.started_ms),
      width: at(call.ended_ms ?? call.started_ms) - at(call.started_ms),
      failed: call.result === 'failed' || call.result === 'refused',
      words: [
        [toolName(call), call.command].filter(Boolean).join(': '),
        ...(number === undefined ? [] : [`Call ${number.k} of ${number.n}, ${call.phase}`]),
        `${secondWords(call.started_ms)} to ${call.ended_ms == null ? 'not reported' : secondWords(call.ended_ms)}`,
        `${durationWords(call.duration_ms)}, ${result}`,
      ],
    }
  }
  return {
    startMs,
    endMs,
    rows: [...groupBy(shown, toolName)].map(([tool, own]) => ({ tool, bars: own.map(bar) })),
    marks: all.phases.map((phase) => ({ phase: phase.phase, left: at(phase.started_ms) })),
  }
}
