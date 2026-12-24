// What the Overview lists (ts-0540-ov): every open board's runs and what waits for the person, in one order. It knows
// no kind of work: a run is its steps, its state and what waits on it, whatever its workflow is.
import { boardName, isMissing } from '../frame/boards.ts'
import { boardOfSourceCheck, boardOfStatusCheck } from '../loop/source-facts.ts'
import type { BoardSummary, QueueItem, RunSummary } from '../loop/types.ts'
import { runIsOver } from '../runs/runFilter.ts'

/** An agent that has written nothing for this long may be stuck. */
export const QUIET_MS = 10 * 60_000

export interface OverviewRun {
  readonly run: RunSummary
  readonly needs: readonly QueueItem[]
  readonly quiet: boolean
}

export interface OverviewSection {
  /** The board's id, or null for what belongs to no open board. */
  readonly id: string | null
  readonly name: string
  readonly missing: boolean
  readonly runs: readonly OverviewRun[]
  /** What waits and belongs to no run. */
  readonly items: readonly QueueItem[]
  readonly waiting: number
}

/** Whether the run says it works and its agent has been silent. A run with no output yet is counted from its start. */
export function isQuiet(run: RunSummary, nowMs: number): boolean {
  return run.state.state === 'running' && nowMs - (run.last_output_ms ?? run.started_ms) >= QUIET_MS
}

/** Runs that need the person first, the longest wait at the top; then those going; then those over, newest first. */
function inOrder(a: OverviewRun, b: OverviewRun): number {
  const rank = (each: OverviewRun) => (each.needs.length > 0 ? 0 : runIsOver(each.run) ? 2 : 1)
  if (rank(a) !== rank(b)) return rank(a) - rank(b)
  if (rank(a) === 0) return oldest(a.needs) - oldest(b.needs)
  return b.run.started_ms - a.run.started_ms
}
const boardOf = (item: QueueItem) => boardOfSourceCheck(item) ?? boardOfStatusCheck(item)
const oldest = (items: readonly QueueItem[]) => Math.min(...items.map((item) => item.since_ms))

/**
 * The sections, in the boards' order. An item whose run is not in the list is kept too, as an item: nothing that waits
 * is ever left out.
 */
export function overviewSections(
  boards: readonly BoardSummary[],
  runs: readonly RunSummary[],
  items: readonly QueueItem[],
  nowMs: number,
): OverviewSection[] {
  const open = new Set(boards.map((board) => board.id))
  const listed = new Set(runs.map((run) => run.id))
  const place = (board: string | null | undefined) => (board != null && open.has(board) ? board : null)
  const section = (id: string | null, name: string, missing: boolean): OverviewSection => {
    const own = runs
      .filter((run) => place(run.board) === id)
      .map((run) => ({ run, needs: items.filter((item) => item.run === run.id), quiet: isQuiet(run, nowMs) }))
      .sort(inOrder)
    const loose = items.filter((item) => (item.run == null || !listed.has(item.run)) && place(boardOf(item)) === id)
    const waiting = loose.length + own.reduce((sum, each) => sum + each.needs.length, 0)
    return { id, name, missing, runs: own, items: loose, waiting }
  }
  const rest = section(null, 'No project', false)
  return [
    ...boards.map((board) => section(board.id, boardName(board), isMissing(board))),
    ...(rest.runs.length + rest.items.length > 0 ? [rest] : []),
  ]
}

/** What has waited longest, which an answer goes on to. */
export function longestWaiting(items: readonly QueueItem[]): QueueItem | null {
  return [...items].sort((a, b) => a.since_ms - b.since_ms)[0] ?? null
}
