// What the output pane holds of one phase's log (0.11, Agent output): a window of at most `MAX_SHOWN` entries with no
// gap in it, joined from `run.output` pages and live notices. `total` is how many entries the log is known to have, so
// a window that ends short of it has newer output to load, and one whose first index is over 0 has older.
import type { OutputEntry } from '../components/types.ts'

/** The most entries held, and so drawn. What is over is dropped from the far end and loads again when asked for. */
export const MAX_SHOWN = 1000

export interface OutputState {
  /** Null until the first page arrives. */
  readonly entries: readonly OutputEntry[] | null
  readonly total: number
}

export type OutputAction =
  | { type: 'reset' }
  /** A window opened in the middle of the log, in place of what is held. `more` says entries follow it. */
  | { type: 'open'; entries: readonly OutputEntry[]; more: boolean }
  /** A page, newer or older than the window, or the first one. */
  | { type: 'page'; entries: readonly OutputEntry[] }
  /** One entry of a `run.output` notice. */
  | { type: 'live'; entry: OutputEntry }

export const emptyOutput: OutputState = { entries: null, total: 0 }

export const atEnd = (state: OutputState): boolean =>
  (state.entries?.at(-1)?.index ?? -1) + 1 >= state.total

export const hasOlder = (state: OutputState): boolean => (state.entries?.[0]?.index ?? 0) > 0

export function reduceOutput(state: OutputState, action: OutputAction): OutputState {
  if (action.type === 'reset') return emptyOutput
  if (action.type === 'open') {
    const end = action.entries.at(-1)?.index ?? -1
    return { entries: action.entries, total: end + (action.more ? 2 : 1) }
  }
  if (action.type === 'live') return joinLive(state, action.entry)
  const held = state.entries ?? []
  const first = held[0]?.index ?? Infinity
  const last = held.at(-1)?.index ?? -1
  // Nothing came: the log ends where the window does, whatever a notice said, so it is not asked for again.
  if (action.entries.length === 0) return { entries: held, total: last + 1 }
  const older = action.entries.filter((entry) => entry.index < first)
  const newer = action.entries.filter((entry) => held.length > 0 && entry.index > last)
  let entries = [...older, ...held, ...newer]
  if (entries.length > MAX_SHOWN) {
    entries = older.length > 0 && held.length > 0 ? entries.slice(0, MAX_SHOWN) : entries.slice(-MAX_SHOWN)
  }
  const end = action.entries.at(-1)?.index ?? -1
  return { entries, total: Math.max(state.total, end + 1) }
}

function joinLive(state: OutputState, entry: OutputEntry): OutputState {
  // An index of 0 again is a new attempt at the phase: its log starts over.
  if (entry.index === 0 && state.total > 0) return { entries: [entry], total: 1 }
  const total = Math.max(state.total, entry.index + 1)
  const { entries } = state
  if (entries === null || entry.index !== (entries.at(-1)?.index ?? -1) + 1) return { entries, total }
  return { entries: [...entries, entry].slice(-MAX_SHOWN), total }
}

/**
 * An agent's text with its control characters written out, so an ANSI code or a text-direction mark reads as text and
 * changes nothing on screen. Tabs and line breaks stay.
 */
export function shownText(text: string): string {
  return text.replace(
    /(?![\t\n])[\p{Cc}\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/gu,
    (mark) => `\\u${mark.codePointAt(0)!.toString(16).padStart(4, '0')}`,
  )
}

/** Whether an event is the tool's own bookkeeping, and not something the agent said, did or was refused. */
export function isBookkeeping(event: OutputEntry['event']): boolean {
  switch (event.type) {
    case 'other':
    case 'session_bound':
    case 'tool_result_size':
    case 'usage':
      return true
    case 'hook_call':
      return event.outcome === 'success' && (event.decision ?? 'allow') === 'allow'
    default:
      return false
  }
}

/** The entries in order, each unbroken run of bookkeeping as one group. */
export function grouped(
  entries: readonly OutputEntry[],
): { readonly quiet: boolean; readonly entries: readonly OutputEntry[] }[] {
  const groups: { quiet: boolean; entries: OutputEntry[] }[] = []
  for (const entry of entries) {
    const quiet = isBookkeeping(entry.event)
    const last = groups.at(-1)
    if (quiet && last?.quiet) last.entries.push(entry)
    else groups.push({ quiet, entries: [entry] })
  }
  return groups
}
