// Comms sessions helpers (ts-0411-kt): converts a session's normalized transcript entries into turns for the shared
// `<Chat>` component, groups sessions by day, and classifies each session's status (live, finished, not seen) with
// words and non-colour markers.
import {
  type ChatAttachment,
  estimateInterveneBytes,
  formatBytes,
  MAX_RPC_BYTES,
  readAttachmentBase64,
} from '../chat/attachments.ts'
import type { ChatTurn } from '../chat/turns.ts'
import type { OutputEntry } from '../components/types.ts'
import type { RunSummary } from '../loop/types.ts'
import { dayWords } from '../lib/format.ts'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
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
      dayLabel: dayWords(run.started_ms, nowMs),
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

/** Returns the newest live session on `boardId`, or `null` when no run is currently live. */
export function newestLiveSession(runs: readonly RunSummary[], boardId: string | null): RunSummary | null {
  if (boardId === null) return null
  let best: RunSummary | null = null
  for (const run of runs) {
    if (run.board !== boardId || runIsOver(run)) continue
    if (best === null || run.started_ms > best.started_ms) best = run
  }
  return best
}

/** Returns the board's run sessions for the dock picker: live sessions first, then ended, each newest first. */
export function dockSessionsForBoard(runs: readonly RunSummary[], boardId: string | null): RunSummary[] {
  if (boardId === null) return []
  return runs
    .filter((run) => run.board === boardId)
    .sort((a, b) => {
      const aLive = runIsOver(a) ? 0 : 1
      const bLive = runIsOver(b) ? 0 : 1
      if (aLive !== bLive) return bLive - aLive
      return b.started_ms - a.started_ms
    })
}

/** Short human-readable label for a run session. */
export function sessionTitleOf(run: RunSummary): string {
  return run.tasks[0]?.key ?? run.task_file ?? run.id
}

export type SendSessionResult = { readonly ok: true } | { readonly ok: false; readonly error: string }

/** Sends a `run.intervene` message with optional base64-encoded attachments, enforcing `MAX_RPC_BYTES`. */
export async function sendSessionMessage(
  owner: OwnerClient,
  run: string,
  phase: string,
  text: string,
  attachments: readonly ChatAttachment[] = [],
): Promise<SendSessionResult> {
  try {
    const encoded = await Promise.all(
      attachments.map(async (attachment) => ({
        name: attachment.name,
        mime_type: attachment.mimeType,
        data_base64: await readAttachmentBase64(attachment),
      })),
    )
    const params = {
      run,
      phase,
      note: text,
      ...(encoded.length > 0 ? { attachments: encoded } : {}),
    }
    const wireBytes = estimateInterveneBytes(params)
    if (wireBytes > MAX_RPC_BYTES) {
      return {
        ok: false,
        error: `This message (${formatBytes(wireBytes)} encoded) is over the ${formatBytes(MAX_RPC_BYTES)} limit. Remove an attachment or shorten the text before sending.`,
      }
    }
    await owner.rpc('run.intervene', params)
    return { ok: true }
  } catch (failure: unknown) {
    return { ok: false, error: toOwnerError(failure).message }
  }
}
