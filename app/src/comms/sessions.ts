// Comms sessions helpers (ts-0411-kt): converts a session's normalized transcript entries into turns for the shared
// `<Chat>` component, groups sessions by day, and classifies each session's status (live, finished, not seen) with
// words and non-colour markers.
import type { ChatTurn } from '../chat/turns.ts'
import type { OutputEntry } from '../components/types.ts'
import type { RunSummary } from '../loop/types.ts'
import { runIsOver } from '../runs/runFilter.ts'
import { isSessionUnseen } from '../runs/seen.ts'

export type SessionStatus = 'live' | 'unseen' | 'finished'

export interface SessionItem {
  readonly run: RunSummary
  readonly title: string
  readonly status: SessionStatus
  /** Non-colour glyph distinguishing live, unseen and finished. */
  readonly marker: string
  /** Plain-word status label. */
  readonly statusLabel: string
  readonly dayKey: string
  readonly dayLabel: string
  readonly turnsCount: number
}

export interface SessionDayGroup {
  readonly dayKey: string
  readonly label: string
  readonly sessions: readonly SessionItem[]
}

/**
 * Converts normalized `run.output` entries into `ChatTurn[]` for the shared `<Chat>` component.
 * Groups user messages with the assistant messages and tool steps that follow them.
 */
export function transcriptToTurns(entries: readonly OutputEntry[]): ChatTurn[] {
  const turns: ChatTurn[] = []
  let current: {
    id: string
    mine: string | null
    replies: string[]
    steps: string[]
    costUsd?: number
  } | null = null

  const flush = () => {
    if (current === null) return
    const reply = current.replies.length > 0 ? current.replies.join('\n\n') : null
    turns.push({
      id: current.id,
      mine: current.mine,
      reply,
      ...(current.steps.length > 0 || current.costUsd !== undefined
        ? {
            work: {
              steps: current.steps,
              ...(current.costUsd !== undefined ? { costUsd: current.costUsd } : {}),
            },
          }
        : {}),
    })
    current = null
  }

  for (const entry of entries) {
    const event = entry.event
    if (event.type === 'user_message') {
      flush()
      current = { id: `turn-${entry.index}`, mine: event.text, replies: [], steps: [] }
    } else if (event.type === 'message' || event.type === 'final_report') {
      if (current === null) {
        current = { id: `turn-${entry.index}`, mine: null, replies: [], steps: [] }
      }
      current.replies.push(event.text)
    } else if (event.type === 'tool_call') {
      if (current === null) {
        current = { id: `turn-${entry.index}`, mine: null, replies: [], steps: [] }
      }
      current.steps.push(event.tool ?? event.kind)
    } else if (event.type === 'usage' && event.usage.cost != null && event.usage.cost.currency === 'USD') {
      if (current !== null) {
        current.costUsd = (current.costUsd ?? 0) + event.usage.cost.amount
      }
    }
  }
  flush()
  return turns
}

/** Counts completed turns of a run (at least 1 once the run has finished). */
export function sessionTurnsOf(run: RunSummary): number {
  return runIsOver(run) ? Math.max(1, run.phases.length) : 0
}

/** Classifies a session as live, unseen (finished since you looked), or finished. */
export function sessionStatusOf(run: RunSummary, seenTurn: number): SessionStatus {
  if (!runIsOver(run)) return 'live'
  return isSessionUnseen(sessionTurnsOf(run), seenTurn) ? 'unseen' : 'finished'
}

const STATUS_META: Record<SessionStatus, { marker: string; label: string }> = {
  live: { marker: '●', label: 'Live' },
  unseen: { marker: '◆', label: 'Not seen' },
  finished: { marker: '✓', label: 'Finished' },
}

function localDayKey(ms: number): string {
  const d = new Date(ms)
  const y = d.getFullYear()
  const m = String(d.getMonth() + 1).padStart(2, '0')
  const day = String(d.getDate()).padStart(2, '0')
  return `${y}-${m}-${day}`
}

function dayHeading(ms: number, nowMs: number): string {
  const key = localDayKey(ms)
  if (key === localDayKey(nowMs)) return 'Today'
  const yesterday = localDayKey(nowMs - 86_400_000)
  if (key === yesterday) return 'Yesterday'
  return new Date(ms).toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })
}

/** Groups a board's sessions by day, newest first, tagging live / not seen / finished with words and markers. */
export function sessionsByDay(
  runs: readonly RunSummary[],
  seenTurns: Readonly<Record<string, number>>,
  nowMs: number,
): SessionDayGroup[] {
  const sorted = [...runs].sort((a, b) => b.started_ms - a.started_ms)
  const groups: SessionDayGroup[] = []
  const byKey = new Map<string, SessionItem[]>()
  for (const run of sorted) {
    const dayKey = localDayKey(run.started_ms)
    const seenTurn = seenTurns[run.id] ?? 0
    const status = sessionStatusOf(run, seenTurn)
    const meta = STATUS_META[status]
    const item: SessionItem = {
      run,
      title: run.tasks[0]?.key ?? run.task_file ?? run.id,
      status,
      marker: meta.marker,
      statusLabel: meta.label,
      dayKey,
      dayLabel: dayHeading(run.started_ms, nowMs),
      turnsCount: sessionTurnsOf(run),
    }
    let list = byKey.get(dayKey)
    if (list === undefined) {
      list = []
      byKey.set(dayKey, list)
      groups.push({ dayKey, label: item.dayLabel, sessions: list })
    }
    list.push(item)
  }
  return groups
}
