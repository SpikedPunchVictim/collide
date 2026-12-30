// Notes and pins kept beside a session on this machine (ts-0412-vj; 0.11, Comms). Stored only in the webview's
// local store under `collide.comms.*`, so nothing is ever written to the repository. Pins copy the reply's text at
// pin time, so they survive `/compact` and any transcript trim until the person unpins them or confirms deleting
// them when ending the session.
import type { FoldStore } from '../tasks/folds.ts'

export interface SessionNote {
  /** One-line description of what the session is for. */
  readonly purpose: string
  /** Free notes in Markdown. */
  readonly body: string
  /** Epoch ms when last saved (0 if never saved). */
  readonly savedAt: number
}

export interface SessionPin {
  readonly id: string
  readonly turnId: string
  /** Copied reply Markdown, independent of the transcript. */
  readonly text: string
  /** When the reply was written, if known. */
  readonly turnAt?: string
  /** Epoch ms when pinned. */
  readonly pinnedAt: number
}

/** A non-run context session kept locally in Comms (for example, opened from Optimize). */
export interface SavedCommsSession {
  readonly id: string
  readonly title: string
  readonly createdAt: number
  readonly origin: {
    readonly what: 'optimize'
    readonly run: string
    readonly phase: string | null
    readonly step: string
    readonly facts: string
    readonly summary?: string
  }
  /** Plain-word prompt shown as the opening line of the session chat. */
  readonly initialPrompt?: string
  /** Initial assistant reply shown in the shared Chat view (copyable and pinnable). */
  readonly initialReply: string
}

const EMPTY_NOTE: SessionNote = { purpose: '', body: '', savedAt: 0 }

/** The local storage key for a session's notes. */
export function notesKey(sessionId: string): string {
  return `collide.comms.notes:${sessionId}`
}

/** The local storage key for a session's pins. */
export function pinsKey(sessionId: string): string {
  return `collide.comms.pins:${sessionId}`
}

/** The local storage key for saved non-run sessions on a board. */
export function savedSessionsKey(boardId: string): string {
  return `collide.comms.sessions:${boardId}`
}

/** The session id used for a board's Desk in notes and pins storage. */
export function deskSessionKey(boardId: string): string {
  return `desk:${boardId}`
}

function isString(value: unknown): value is string {
  return typeof value === 'string'
}

function isFiniteNumber(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value)
}

function writeJson(store: FoldStore | null, key: string, value: unknown): void {
  try {
    store?.setItem(key, JSON.stringify(value))
  } catch {
    // Storage that cannot be written leaves the state in memory for this session only.
  }
}

/** Reads the person's notes for `sessionId`, returning an empty note when absent or malformed. */
export function readNote(store: FoldStore | null, sessionId: string): SessionNote {
  try {
    const raw = store?.getItem(notesKey(sessionId)) ?? null
    if (raw === null) return EMPTY_NOTE
    const parsed: unknown = JSON.parse(raw)
    if (typeof parsed !== 'object' || parsed === null) return EMPTY_NOTE
    const record = parsed as Record<string, unknown>
    return {
      purpose: isString(record.purpose) ? record.purpose : '',
      body: isString(record.body) ? record.body : '',
      savedAt: isFiniteNumber(record.savedAt) ? record.savedAt : 0,
    }
  } catch {
    return EMPTY_NOTE
  }
}

/** Merges and persists updates to a session's notes, stamping `savedAt`. */
export function writeNote(
  store: FoldStore | null,
  sessionId: string,
  update: { readonly purpose?: string; readonly body?: string },
  nowMs = Date.now(),
): SessionNote {
  const current = readNote(store, sessionId)
  const next: SessionNote = {
    purpose: update.purpose ?? current.purpose,
    body: update.body ?? current.body,
    savedAt: nowMs,
  }
  writeJson(store, notesKey(sessionId), next)
  return next
}

function isValidPin(value: unknown): value is SessionPin {
  if (typeof value !== 'object' || value === null) return false
  const record = value as Record<string, unknown>
  return (
    isString(record.id) &&
    isString(record.turnId) &&
    isString(record.text) &&
    isFiniteNumber(record.pinnedAt) &&
    (record.turnAt === undefined || isString(record.turnAt))
  )
}

/** Reads pinned replies for `sessionId`, dropping any malformed entries. */
export function readPins(store: FoldStore | null, sessionId: string): SessionPin[] {
  try {
    const raw = store?.getItem(pinsKey(sessionId)) ?? null
    if (raw === null) return []
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed.filter(isValidPin)
  } catch {
    return []
  }
}

/** Finds the pin matching `turnId`, if any. */
export function pinOfTurn(pins: readonly SessionPin[], turnId: string): SessionPin | undefined {
  return pins.find((pin) => pin.turnId === turnId)
}

/**
 * Copies a reply into the session's pins. Idempotent per `turnId`: pinning a turn that is already pinned leaves the
 * existing snapshot untouched. Because `text` is copied, the pin survives `/compact` or transcript clearing.
 */
export function addPin(
  store: FoldStore | null,
  sessionId: string,
  input: { readonly turnId: string; readonly text: string; readonly turnAt?: string },
  nowMs = Date.now(),
): SessionPin[] {
  const current = readPins(store, sessionId)
  if (pinOfTurn(current, input.turnId) !== undefined) return current
  const pin: SessionPin = {
    id: `${input.turnId}-${nowMs}`,
    turnId: input.turnId,
    text: input.text,
    ...(input.turnAt !== undefined ? { turnAt: input.turnAt } : {}),
    pinnedAt: nowMs,
  }
  const next = [...current, pin]
  writeJson(store, pinsKey(sessionId), next)
  return next
}

/** Removes a pin by its id. */
export function removePin(store: FoldStore | null, sessionId: string, pinId: string): SessionPin[] {
  const next = readPins(store, sessionId).filter((pin) => pin.id !== pinId)
  writeJson(store, pinsKey(sessionId), next)
  return next
}

/** Removes a pin by the turn id it was pinned from. */
export function removePinByTurn(store: FoldStore | null, sessionId: string, turnId: string): SessionPin[] {
  const next = readPins(store, sessionId).filter((pin) => pin.turnId !== turnId)
  writeJson(store, pinsKey(sessionId), next)
  return next
}

/** Deletes all pins for `sessionId` (used when ending a session with "Delete its pins" ticked). Notes are kept. */
export function clearPins(store: FoldStore | null, sessionId: string): void {
  writeJson(store, pinsKey(sessionId), [])
}

function isValidSavedSession(value: unknown): value is SavedCommsSession {
  if (typeof value !== 'object' || value === null) return false
  const record = value as Record<string, unknown>
  if (
    !isString(record.id) ||
    !isString(record.title) ||
    !isFiniteNumber(record.createdAt) ||
    !isString(record.initialReply) ||
    (record.initialPrompt !== undefined && !isString(record.initialPrompt))
  ) {
    return false
  }
  const origin = record.origin
  if (typeof origin !== 'object' || origin === null) return false
  const o = origin as Record<string, unknown>
  return (
    o.what === 'optimize' &&
    isString(o.run) &&
    (o.phase === null || isString(o.phase)) &&
    isString(o.step) &&
    isString(o.facts) &&
    (o.summary === undefined || isString(o.summary))
  )
}

/** Reads saved non-run Comms sessions for `boardId`, newest first, dropping malformed entries. */
export function readSavedSessions(store: FoldStore | null, boardId: string): SavedCommsSession[] {
  try {
    const raw = store?.getItem(savedSessionsKey(boardId)) ?? null
    if (raw === null) return []
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed.filter(isValidSavedSession).sort((a, b) => b.createdAt - a.createdAt)
  } catch {
    return []
  }
}

/** Adds (or replaces by `id`) a saved non-run Comms session for `boardId`. */
export function addSavedSession(
  store: FoldStore | null,
  boardId: string,
  session: SavedCommsSession,
): SavedCommsSession[] {
  const rest = readSavedSessions(store, boardId).filter((each) => each.id !== session.id)
  const next = [session, ...rest].sort((a, b) => b.createdAt - a.createdAt)
  writeJson(store, savedSessionsKey(boardId), next)
  return next
}
