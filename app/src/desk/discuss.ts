import { isMissing } from '../frame/boards.ts'
import type { BoardSummary } from '../loop/types.ts'

// Builds the unsent line Discuss puts in the Desk's input (ts-0462-ap; 0.11, The Desk).
// It carries only ids and the run's handoff note path: never task text, and never a newline or terminal escape sequence
// that could submit the line or alter the terminal.

/**
 * Resolves the open, non-missing board whose Desk should receive a Discuss line.
 * - `targetBoardId === undefined` scopes to the caller's active board (`activeBoardId`).
 * - `targetBoardId === null` returns `null` so an unscoped run never leaks into another board's Desk.
 * - An explicit board id must match an open, non-missing board in `boards`.
 */
export function resolveDiscussBoard(
  boards: readonly BoardSummary[],
  activeBoardId: string | null,
  targetBoardId: string | null | undefined,
): string | null {
  if (targetBoardId === undefined) return activeBoardId
  if (targetBoardId === null) return null
  const target = boards.find((each) => each.id === targetBoardId)
  return target !== undefined && !isMissing(target) ? target.id : null
}

export type DiscussTarget =
  | {
      readonly kind: 'run'
      readonly runId: string
      readonly taskIds?: readonly string[]
      readonly handoffPath?: string | null
    }
  | {
      readonly kind: 'task'
      readonly taskId: string
    }
  | {
      readonly kind: 'follow_up'
      readonly taskId: string
      readonly runId?: string | null
      readonly handoffPath?: string | null
    }
  | {
      readonly kind: 'optimize'
      readonly runId: string
      readonly phase?: string | null
      readonly optionId?: string | null
      readonly handoffPath?: string | null
    }

// Strip terminal escape sequences (OSC, CSI) before control bytes so nothing inside an id or path can inject control
// codes or submit the Desk's input line.
// eslint-disable-next-line no-control-regex
const OSC_RE = /\u001b\][^\u0007\u001b]*(?:\u0007|\u001b\\)/g
// eslint-disable-next-line no-control-regex
const CSI_RE = /\u001b\[[0-?]*[ -/]*[@-~]/g
// eslint-disable-next-line no-control-regex
const CONTROL_RE = /[\u0000-\u001f\u007f-\u009f]/g

export function sanitizeDiscussToken(raw: string): string {
  return raw.replace(OSC_RE, '').replace(CSI_RE, '').replace(CONTROL_RE, '').trim()
}

function handoffSuffix(handoffPath: string | null | undefined): string {
  if (handoffPath == null) return ''
  const path = sanitizeDiscussToken(handoffPath)
  return path === '' ? '' : `, handoff note: ${path}`
}

/**
 * Formats a single unsent line for the Desk's input. Only explicit id fields and the handoff note path are read, so
 * task titles, bodies, briefs, or prompts attached to a caller's object are never included.
 */
export function buildDiscussLine(target: DiscussTarget): string {
  switch (target.kind) {
    case 'run': {
      const runId = sanitizeDiscussToken(target.runId)
      const taskIds = (target.taskIds ?? []).map(sanitizeDiscussToken).filter((id) => id !== '')
      const tasks =
        taskIds.length === 0
          ? ''
          : taskIds.length === 1
            ? ` (task ${taskIds[0]})`
            : ` (tasks ${taskIds.join(', ')})`
      return `Discuss run ${runId}${tasks}${handoffSuffix(target.handoffPath)}`
    }
    case 'task': {
      const taskId = sanitizeDiscussToken(target.taskId)
      return `Discuss task ${taskId}`
    }
    case 'follow_up': {
      const taskId = sanitizeDiscussToken(target.taskId)
      const runId = target.runId == null ? '' : sanitizeDiscussToken(target.runId)
      const fromRun = runId === '' ? '' : ` from run ${runId}`
      return `Discuss follow-up ${taskId}${fromRun}${handoffSuffix(target.handoffPath)}`
    }
    case 'optimize': {
      const runId = sanitizeDiscussToken(target.runId)
      const optionId = target.optionId == null ? '' : sanitizeDiscussToken(target.optionId)
      const phase = target.phase == null ? '' : sanitizeDiscussToken(target.phase)
      const opt = optionId === '' ? '' : ` option ${optionId}`
      const inPhase = phase === '' ? '' : ` (phase ${phase})`
      return `Discuss optimize${opt} for run ${runId}${inPhase}${handoffSuffix(target.handoffPath)}`
    }
  }
}
