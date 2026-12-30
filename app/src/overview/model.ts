// What the Overview lists (ts-0540-ov): every open board's runs and what waits for the person, in one order. It knows
// no kind of work: a run is its steps, its state and what waits on it, whatever its workflow is.
import { boardName, isMissing } from '../frame/boards.ts'
import { boardOfQuestionsKeep, boardOfSourceCheck, boardOfStatusCheck } from '../loop/source-facts.ts'
import type { BoardSummary, QueueItem, RunSummary } from '../loop/types.ts'
import { runIsOver } from '../runs/runFilter.ts'
import { isQuiet } from '../runs/working.ts'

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
  readonly failed: number
  readonly stuck: number
}

/** Runs that need the person first, the longest wait at the top; then those going; then those over, newest first. */
function inOrder(a: OverviewRun, b: OverviewRun): number {
  const rank = (each: OverviewRun) => (each.needs.length > 0 ? 0 : runIsOver(each.run) ? 2 : 1)
  if (rank(a) !== rank(b)) return rank(a) - rank(b)
  if (rank(a) === 0) return oldest(a.needs) - oldest(b.needs)
  return b.run.started_ms - a.run.started_ms
}
const boardOf = (item: QueueItem) =>
  boardOfSourceCheck(item) ?? boardOfStatusCheck(item) ?? boardOfQuestionsKeep(item)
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
    const failed = own.filter((each) => each.run.state.state === 'failed').length
    const stuck = own.filter((each) => each.quiet).length
    return { id, name, missing, runs: own, items: loose, waiting, failed, stuck }
  }
  const rest = section(null, 'No project', false)
  return [
    ...boards.map((board) => section(board.id, boardName(board), isMissing(board))),
    ...(rest.runs.length + rest.items.length > 0 ? [rest] : []),
  ]
}

/** The models of a run: the one it is on now, or each one it used once it is over. Empty until an agent named one. */
export function runModels(run: Pick<RunSummary, 'state' | 'phases'>): string[] {
  const all = run.phases.flatMap((phase) => phase.instances.flatMap((each) => each.model ?? []))
  return runIsOver(run) ? [...new Set(all)] : all.slice(-1)
}

/**
 * A model's id as words: `claude-sonnet-5-6` is "Claude Sonnet 5.6". It knows no vendor: a date at the end is left out,
 * numbers that follow each other are one version, and each word gets a capital.
 */
export function modelWords(id: string): string {
  return id
    .replace(/-20\d{6}$/, '')
    .replace(/(\d)-(?=\d)/g, '$1.')
    .split('-')
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join(' ')
}

/**
 * What has waited longest on a run, which an answer goes on to. A card of no run, such as a source that could not be
 * checked, stays in the list: it is no reason to leave the run the person is on.
 */
export function longestWaiting(items: readonly QueueItem[]): QueueItem | null {
  return items.filter((item) => item.run != null).sort((a, b) => a.since_ms - b.since_ms)[0] ?? null
}

/**
 * The board whose `run.hosts` settings a host card opens: the board of the run matching `item.run`, falling back to
 * `activeBoardId` when no run or run board matches.
 */
export function hostSettingsBoard(
  runs: readonly Pick<RunSummary, 'id' | 'board'>[],
  item: Pick<QueueItem, 'run'>,
  activeBoardId: string | null,
): string | null {
  if (item.run == null) return activeBoardId
  return runs.find((each) => each.id === item.run)?.board ?? activeBoardId
}

/**
 * The board whose Desk a Discuss line for a finished run should target: prefers `run.board`, falling back to
 * `followed.board` only when `followed` is tracking that same run. Never falls back to an unrelated active board.
 */
export function discussRunBoard(
  run: Pick<RunSummary, 'id' | 'board'>,
  followed: { readonly run: string; readonly board: string | null } | null,
): string | null {
  return run.board ?? (followed?.run === run.id ? followed.board : null)
}

/**
 * The board whose Desk a Discuss line for a review item's follow-up should target: prefers the matching run's `board`,
 * falling back to `followed.board` only when `followed` is tracking that same run.
 */
export function discussItemBoard(
  runs: readonly Pick<RunSummary, 'id' | 'board'>[],
  item: Pick<QueueItem, 'run'> | null,
  followed: { readonly run: string; readonly board: string | null } | null,
): string | null {
  if (item?.run == null) return null
  const matched = runs.find((each) => each.id === item.run)
  if (matched !== undefined) return discussRunBoard(matched, followed)
  return followed?.run === item.run ? followed.board : null
}
