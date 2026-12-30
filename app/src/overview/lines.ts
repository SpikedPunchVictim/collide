// Which lines Tracks and the Queue show (0.11; revision 22; ts-0417-gj): the selected line, all lines, or a
// hand-picked set grouped by board. Both start on all lines so no decision on another line is missed, and each
// remembers its own choice. Pure functions and reducer over plain data, so its tests need no browser.
import { boardName, defaultLine, isMissing } from '../frame/boards.ts'
import { boardOfQuestionsKeep, boardOfSourceCheck, boardOfStatusCheck } from '../loop/source-facts.ts'
import type { BoardSummary, QueueItem, RunSummary } from '../loop/types.ts'
import type { FoldStore } from '../tasks/folds.ts'

export interface LineRef {
  readonly board: string
  readonly line: string
}

export type LinesChoice =
  | { readonly mode: 'all' }
  | { readonly mode: 'selected' }
  | { readonly mode: 'picked'; readonly lines: readonly LineRef[] }

export type LinesSurface = 'tracks' | 'queue'

export interface LinesState {
  readonly tracks: LinesChoice
  readonly queue: LinesChoice
  /** Waiting item ids temporarily shown via `o` or the hidden-items link, without changing either choice. */
  readonly revealed: readonly string[]
  /** Whether the hidden-items list is expanded. */
  readonly showHidden: boolean
}

export const ALL_LINES: LinesChoice = { mode: 'all' }
export const SELECTED_LINE: LinesChoice = { mode: 'selected' }
export const TRACKS_LINES_KEY = 'collide.tracks.lines'
export const QUEUE_LINES_KEY = 'collide.queue.lines'

export function lineKey(board: string, line: string): string {
  return JSON.stringify([board, line])
}

export function sameLine(a: LineRef, b: LineRef): boolean {
  return a.board === b.board && a.line === b.line
}

/** Every line across open, non-missing boards, in board order. */
export function availableLines(boards: readonly BoardSummary[]): LineRef[] {
  const result: LineRef[] = []
  for (const board of boards) {
    if (isMissing(board)) continue
    for (const line of board.lines) {
      result.push({ board: board.id, line: line.ref_name })
    }
  }
  return result
}

/** The currently selected board's default line, or null when no board or line is selected. */
export function selectedLineOf(boards: readonly BoardSummary[], boardId: string | null): LineRef | null {
  if (boardId === null) return null
  const board = boards.find((each) => each.id === boardId)
  if (board === undefined || isMissing(board)) return null
  const line = defaultLine(board)
  return line === null ? null : { board: board.id, line }
}

export function initialLinesState(tracks: LinesChoice = ALL_LINES, queue: LinesChoice = ALL_LINES): LinesState {
  return { tracks, queue, revealed: [], showHidden: false }
}

export type LinesAction =
  | { readonly type: 'set_choice'; readonly surface: LinesSurface; readonly choice: LinesChoice }
  | { readonly type: 'set_both'; readonly choice: LinesChoice }
  | {
      readonly type: 'toggle_line'
      readonly surface: LinesSurface
      readonly target: LineRef
      readonly boards: readonly BoardSummary[]
      readonly boardId: string | null
    }
  | {
      readonly type: 'toggle_both_line'
      readonly target: LineRef
      readonly boards: readonly BoardSummary[]
      readonly boardId: string | null
    }
  | { readonly type: 'sync_boards'; readonly boards: readonly BoardSummary[] }
  | { readonly type: 'reveal_item'; readonly id: string }
  | { readonly type: 'hide_revealed'; readonly id: string }
  | { readonly type: 'clear_revealed'; readonly items: readonly Pick<QueueItem, 'id'>[] }
  | { readonly type: 'toggle_hidden' }
  | { readonly type: 'set_show_hidden'; readonly show: boolean }

function effectivePickedSet(
  choice: LinesChoice,
  boards: readonly BoardSummary[],
  boardId: string | null,
): LineRef[] {
  if (choice.mode === 'picked') return [...choice.lines]
  if (choice.mode === 'selected') {
    const selected = selectedLineOf(boards, boardId)
    return selected === null ? [] : [selected]
  }
  return availableLines(boards)
}

function toggleInChoice(
  choice: LinesChoice,
  target: LineRef,
  boards: readonly BoardSummary[],
  boardId: string | null,
): LinesChoice {
  const current = effectivePickedSet(choice, boards, boardId)
  const exists = current.some((each) => sameLine(each, target))
  const next = exists ? current.filter((each) => !sameLine(each, target)) : [...current, target]
  return { mode: 'picked', lines: next }
}

function pruneChoice(choice: LinesChoice, liveKeys: ReadonlySet<string>): LinesChoice {
  if (choice.mode !== 'picked') return choice
  const kept = choice.lines.filter((each) => liveKeys.has(lineKey(each.board, each.line)))
  return kept.length === choice.lines.length ? choice : { mode: 'picked', lines: kept }
}

export function linesReducer(state: LinesState, action: LinesAction): LinesState {
  switch (action.type) {
    case 'set_choice':
      return action.surface === 'tracks'
        ? { ...state, tracks: action.choice, revealed: [] }
        : { ...state, queue: action.choice, revealed: [] }
    case 'set_both':
      return { ...state, tracks: action.choice, queue: action.choice, revealed: [] }
    case 'toggle_line': {
      const current = action.surface === 'tracks' ? state.tracks : state.queue
      const next = toggleInChoice(current, action.target, action.boards, action.boardId)
      return action.surface === 'tracks'
        ? { ...state, tracks: next, revealed: [] }
        : { ...state, queue: next, revealed: [] }
    }
    case 'toggle_both_line': {
      const next = toggleInChoice(state.tracks, action.target, action.boards, action.boardId)
      return { ...state, tracks: next, queue: next, revealed: [] }
    }
    case 'sync_boards': {
      // A line that disappeared or whose board is missing leaves hand-picked sets; `all` and `selected` stay as set.
      const liveKeys = new Set(availableLines(action.boards).map((each) => lineKey(each.board, each.line)))
      const tracks = pruneChoice(state.tracks, liveKeys)
      const queue = pruneChoice(state.queue, liveKeys)
      return tracks === state.tracks && queue === state.queue ? state : { ...state, tracks, queue }
    }
    case 'reveal_item':
      return state.revealed.includes(action.id) ? state : { ...state, revealed: [...state.revealed, action.id] }
    case 'hide_revealed': {
      const next = state.revealed.filter((id) => id !== action.id)
      return next.length === state.revealed.length ? state : { ...state, revealed: next }
    }
    case 'clear_revealed': {
      const present = new Set(action.items.map((item) => item.id))
      const next = state.revealed.filter((id) => present.has(id))
      return next.length === state.revealed.length ? state : { ...state, revealed: next }
    }
    case 'toggle_hidden':
      return { ...state, showHidden: !state.showHidden }
    case 'set_show_hidden':
      return state.showHidden === action.show ? state : { ...state, showHidden: action.show }
  }
}

export function lineMatches(
  target: LineRef | null,
  choice: LinesChoice,
  selected: LineRef | null,
): boolean {
  if (choice.mode === 'all') return true
  if (target === null) return false
  if (choice.mode === 'selected') return selected !== null && sameLine(target, selected)
  return choice.lines.some((each) => sameLine(each, target))
}

export function runMatchesLines(
  run: Pick<RunSummary, 'board' | 'line'>,
  choice: LinesChoice,
  selected: LineRef | null,
): boolean {
  if (choice.mode === 'all') return true
  if (run.board == null) return false
  return lineMatches({ board: run.board, line: run.line }, choice, selected)
}

export interface ResolvedItemLine {
  readonly board: string | null
  readonly boardName: string | null
  readonly line: string | null
}

/** Resolves the board and line a waiting item belongs to. */
export function resolveItemLine(
  item: QueueItem,
  runs: readonly Pick<RunSummary, 'id' | 'board' | 'line'>[],
  boards: readonly BoardSummary[],
): ResolvedItemLine {
  const nameOf = (id: string | null | undefined) => {
    if (id == null) return null
    const found = boards.find((each) => each.id === id)
    return found === undefined ? null : boardName(found)
  }
  if (item.run != null) {
    const matched = runs.find((each) => each.id === item.run)
    if (matched !== undefined) {
      const board = matched.board ?? null
      return { board, boardName: nameOf(board), line: matched.line }
    }
    return { board: null, boardName: null, line: null }
  }
  const board = boardOfSourceCheck(item) ?? boardOfStatusCheck(item) ?? boardOfQuestionsKeep(item)
  if (board !== null) {
    const found = boards.find((each) => each.id === board)
    return { board, boardName: found === undefined ? null : boardName(found), line: found === undefined ? null : defaultLine(found) }
  }
  return { board: null, boardName: null, line: null }
}

/**
 * Whether a waiting item matches `choice`. Board-level checks with no run match when any line of their board matches.
 */
export function itemMatchesLines(
  item: QueueItem,
  runs: readonly Pick<RunSummary, 'id' | 'board' | 'line'>[],
  boards: readonly BoardSummary[],
  choice: LinesChoice,
  selected: LineRef | null,
): boolean {
  if (choice.mode === 'all') return true
  if (item.run != null) {
    const matched = runs.find((each) => each.id === item.run)
    if (matched === undefined || matched.board == null) return false
    return lineMatches({ board: matched.board, line: matched.line }, choice, selected)
  }
  const board = boardOfSourceCheck(item) ?? boardOfStatusCheck(item) ?? boardOfQuestionsKeep(item)
  if (board === null) return false
  if (choice.mode === 'selected') return selected !== null && selected.board === board
  return choice.lines.some((each) => each.board === board)
}

/** Human-readable line tag for an item, e.g. `beta · main`, or empty when unknown. */
export function lineTag(resolved: ResolvedItemLine): string {
  return [resolved.boardName, resolved.line].filter((part) => part !== null && part !== '').join(' · ')
}

/** Whether a specific line checkbox appears checked under `choice`. */
export function isLineChecked(target: LineRef, choice: LinesChoice, selected: LineRef | null): boolean {
  return lineMatches(target, choice, selected)
}

/** Computes counts and visibility over two or more boards. `totalWaiting` never hides any item. */
export function linesSummary(
  state: LinesState,
  boards: readonly BoardSummary[],
  runs: readonly RunSummary[],
  items: readonly QueueItem[],
  boardId: string | null,
) {
  const selected = selectedLineOf(boards, boardId)
  const visibleRuns = runs.filter((run) => runMatchesLines(run, state.tracks, selected))
  const hiddenItems = items
    .filter((item) => !itemMatchesLines(item, runs, boards, state.queue, selected))
    .sort((a, b) => a.since_ms - b.since_ms)
  const nextHiddenItem =
    hiddenItems.find((item) => !state.revealed.includes(item.id)) ?? hiddenItems[0] ?? null
  return {
    selected,
    totalWaiting: items.length,
    visibleRuns,
    hiddenItems,
    nextHiddenItem,
  }
}

export function linesChoiceLabel(
  choice: LinesChoice,
  selected: LineRef | null,
  boards: readonly BoardSummary[],
): string {
  const format = (ref: LineRef) => {
    const found = boards.find((each) => each.id === ref.board)
    return `${found === undefined ? ref.board : boardName(found)} · ${ref.line}`
  }
  if (choice.mode === 'all') return 'All lines'
  if (choice.mode === 'selected') return selected === null ? 'Selected line' : format(selected)
  if (choice.lines.length === 0) return 'None'
  if (choice.lines.length === 1) return format(choice.lines[0]!)
  return `${choice.lines.length} lines`
}

export function serializeLinesChoice(choice: LinesChoice): string {
  return JSON.stringify(choice)
}

export function parseLinesChoice(raw: string | null): LinesChoice {
  if (raw === null) return ALL_LINES
  try {
    const parsed: unknown = JSON.parse(raw)
    if (typeof parsed !== 'object' || parsed === null || !('mode' in parsed)) return ALL_LINES
    const mode = (parsed as { mode: unknown }).mode
    if (mode === 'all') return ALL_LINES
    if (mode === 'selected') return SELECTED_LINE
    if (mode === 'picked' && 'lines' in parsed && Array.isArray((parsed as { lines: unknown }).lines)) {
      const seen = new Set<string>()
      const lines: LineRef[] = []
      for (const entry of (parsed as { lines: unknown[] }).lines) {
        if (
          typeof entry === 'object' &&
          entry !== null &&
          typeof (entry as { board?: unknown }).board === 'string' &&
          typeof (entry as { line?: unknown }).line === 'string'
        ) {
          const ref: LineRef = {
            board: (entry as { board: string }).board,
            line: (entry as { line: string }).line,
          }
          const key = lineKey(ref.board, ref.line)
          if (!seen.has(key)) {
            seen.add(key)
            lines.push(ref)
          }
        }
      }
      return { mode: 'picked', lines }
    }
    return ALL_LINES
  } catch {
    return ALL_LINES
  }
}

export function loadLinesState(store: FoldStore): LinesState {
  return initialLinesState(
    parseLinesChoice(store.getItem(TRACKS_LINES_KEY)),
    parseLinesChoice(store.getItem(QUEUE_LINES_KEY)),
  )
}

export function saveLinesChoice(store: FoldStore, surface: LinesSurface, choice: LinesChoice): void {
  const key = surface === 'tracks' ? TRACKS_LINES_KEY : QUEUE_LINES_KEY
  store.setItem(key, serializeLinesChoice(choice))
}
