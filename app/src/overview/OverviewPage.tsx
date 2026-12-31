// The Overview (ts-0540-ov, ts-0566-rw): what runs and what waits on every open board, as rows in a section for each
// board. One row is open at a time, where it is, with its decision first. A decision is the Queue's own card, and the
// rest is the run's detail, so there is one way to answer and one way to look at a run.
import { Fragment, useEffect, useReducer, useRef, useState, useSyncExternalStore } from 'react'
import { Callout } from '@/components/callout'
import { ChoiceGroup } from '@/components/choice-group'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { TooltipProvider } from '@/components/ui/tooltip'
import { useKeptStore } from '../defaults/mode.ts'
import type { SavedCommsSession } from '../comms/kept.ts'
import { Drawer, type DrawerProps } from '../drawer/Drawer.tsx'
import { QUEUE_KIND_WORDS } from '../components/words.ts'
import { boardName } from '../frame/boards.ts'
import { isTyping } from '../frame/tabs.ts'
import { Chips } from '../loop/Chips.tsx'
import { PromptBox } from '../loop/PromptBox.tsx'
import { Queue, answersInList, queueListState, type QueueActions } from '../loop/Queue.tsx'
import { parseBudget } from '../loop/budget.ts'
import { shownFlags, shownGuard } from '../loop/guard.ts'
import type { Loop } from '../loop/loop.ts'
import type { LoopState } from '../loop/state.ts'
import type { QueueItem } from '../loop/types.ts'
import { versionChips } from '../loop/words.ts'
import type { OwnerClient } from '../owner/index.ts'
import { type ExportFormat, exportRuns, saveExport } from '../runs/export.ts'
import type { OptimizeDiscussNote } from '../runs/OptimizeDialog.tsx'
import { type RunFilter, runIsOver, runsShown } from '../runs/runFilter.ts'
import { isQuiet } from '../runs/working.ts'
import { type UiState, type UiStore, arrangeTracks, tracksBandsOf } from '../ui/index.ts'
import { LinesControl } from './LinesControl.tsx'
import {
  itemMatchesLines,
  lineTag,
  linesReducer,
  linesSummary,
  loadLinesState,
  resolveItemLine,
  runMatchesLines,
  saveLinesChoice,
} from './lines.ts'
import { Row } from './Row.tsx'
import { RunPane } from './RunPane.tsx'
import { RunRow } from './RunRow.tsx'
import { TracksChip } from './TracksChip.tsx'
import {
  type OverviewSection,
  discussItemBoard,
  discussRunBoard,
  hostSettingsBoard,
  longestWaiting,
  overviewSections,
} from './model.ts'
import { useTitles } from './useTitles.ts'

export interface OpenRunRequest {
  readonly id: string
  readonly n: number
  /** Where the request came from; agent opens follow `ui.screen.selection.tracks` instead of `openedRuns`. */
  readonly source?: 'user' | 'agent'
}

export type AgentOpenEffect =
  | { readonly kind: 'ignore' }
  | { readonly kind: 'open_run'; readonly chipId: string; readonly id: string }
  | { readonly kind: 'open_item'; readonly chipId: string; readonly id: string }
  | { readonly kind: 'show_overview'; readonly chipId: string; readonly clearAgentRun: boolean }

/** Maps the newest `open` chip in `ui` to the Overview navigation effect, skipping handled or undone chips. */
export function resolveAgentOpenChip(state: UiState | null, seenChipId: string | null): AgentOpenEffect {
  const chip = state?.chips.at(-1)
  if (chip === undefined || chip.undone || chip.tool !== 'open' || chip.id === seenChipId) {
    return { kind: 'ignore' }
  }
  const { surface, selection } = state!.screen
  if (surface !== 'tracks' && surface !== 'queue') return { kind: 'ignore' }
  const hasId = chip.statement.startsWith(`open: ${surface}, `)
  if (hasId && surface === 'tracks' && selection.tracks !== null) {
    return { kind: 'open_run', chipId: chip.id, id: selection.tracks }
  }
  if (hasId && surface === 'queue' && selection.queue !== null) {
    return { kind: 'open_item', chipId: chip.id, id: selection.queue }
  }
  return { kind: 'show_overview', chipId: chip.id, clearAgentRun: surface === 'tracks' }
}

/** Updates user-opened runs for a run request; agent opens stay tied to `ui.screen.selection.tracks`. */
export function nextOpenedRuns(
  prev: ReadonlySet<string>,
  request: OpenRunRequest,
  hidden: boolean,
): ReadonlySet<string> {
  if (!hidden || request.source === 'agent' || prev.has(request.id)) return prev
  return new Set(prev).add(request.id)
}

/** Whether a run stays visible outside a lens or `tracksView.filter` via user open or agent `open`. */
export function isRunPinnedOpen(
  runId: string,
  openedRuns: ReadonlySet<string>,
  uiState: UiState | null,
): boolean {
  if (openedRuns.has(runId)) return true
  return uiState?.screen.surface === 'tracks' && uiState.screen.selection.tracks === runId
}

export interface OverviewPageProps {
  readonly owner: OwnerClient
  readonly state: LoopState
  readonly actions: QueueActions &
    Pick<
      Loop,
      | 'refreshBoards'
      | 'selectRun'
      | 'stopRun'
      | 'pauseRun'
      | 'resumeRun'
      | 'messageAgent'
      | 'answerText'
      | 'rewind'
      | 'revokeHost'
      | 'holdChosen'
      | 'followsChosen'
      | 'setBudget'
      | 'setGuardMode'
      | 'setPresence'
      | 'startRun'
    >
  readonly nowMs: number
  /** Which runs are listed. The app holds it, so it lasts when the person goes to another page and back. */
  readonly filter: RunFilter
  readonly onFilter: (filter: RunFilter) => void
  readonly onTrust?: (() => void) | null
  readonly onShowTasks: () => void
  /** Opens Settings on the Hosts tab for the host card's run's board (`run.hosts`, ts-0486-hk). */
  readonly onOpenHosts?: (boardId: string | null) => void
  /** Puts a Discuss reference line in the Desk without sending (ts-0462-ap). */
  readonly onDiscuss?: (line: string, boardId?: string | null) => void
  /** Opens a Comms session named for the step, run, and phase with the Optimize notes pre-filled. */
  readonly onDiscussOptimize?: (session: SavedCommsSession, note: OptimizeDiscussNote, boardId?: string | null) => void
  /** What the task's panel reads. It is of the board of the run picked, which picking a run shows. */
  readonly drawer: Pick<DrawerProps, 'boardId' | 'data' | 'board' | 'stamp'> | null
  /** Incremented when key 3 (`show-waiting`) is pressed on the Overview (`ts-0569-wk`). */
  readonly waitingSignal?: number
  /** Request to open a specific run from outside the page (e.g., command palette, ts-0431-nc). */
  readonly openRunRequest?: OpenRunRequest | null
  readonly onOpenRunRequestTaken?: () => void
  /** Request to open a specific Queue item (including runless items) from outside the page (ts-0415-he). */
  readonly openItemRequest?: { readonly id: string; readonly n: number } | null
  readonly onOpenItemRequestTaken?: () => void
  /** The window's UI store, for agent Tracks view, lens bands, and highlights (ts-0429-af). */
  readonly ui?: UiStore
  /** Wait time in ms per run id (e.g. from `run.usage`), for `wait` sort values. */
  readonly waitMsByRun?: ReadonlyMap<string, number | null>
  /** The delay before the loading bars show; a test passes 0 to draw them at once. */
  readonly loadingDelayMs?: number
  /** Starts with Full view enabled; used by SSR tests. */
  readonly defaultFull?: boolean
  /** Runs initially pinned open outside a lens; used by SSR tests. */
  readonly defaultOpenedRuns?: ReadonlySet<string>
}

const itemsOf = (sections: readonly OverviewSection[]) => sections.flatMap((section) => section.items)
const NOOP_SUBSCRIBE = () => () => {}
const EMPTY_UI = () => null

export function OverviewPage(props: OverviewPageProps) {
  const {
    owner,
    state,
    actions,
    nowMs,
    filter,
    onFilter,
    onTrust = null,
    onShowTasks,
    onOpenHosts,
    onDiscuss,
    onDiscussOptimize,
    drawer,
    waitingSignal = 0,
    openRunRequest = null,
    onOpenRunRequestTaken,
    openItemRequest = null,
    onOpenItemRequestTaken,
    ui,
    waitMsByRun,
    loadingDelayMs,
    defaultFull = false,
    defaultOpenedRuns,
  } = props
  const uiState = useSyncExternalStore(
    ui === undefined ? NOOP_SUBSCRIBE : ui.subscribe,
    ui === undefined ? EMPTY_UI : ui.get,
    ui === undefined ? EMPTY_UI : ui.get,
  )
  const tracksView = uiState?.screen.tracks ?? null
  const tracksLens = uiState?.screen.lens.tracks ?? null
  const markedRunIds = new Set(uiState?.screen.highlight.tracks?.ids ?? [])
  const markedItemIds = new Set(uiState?.screen.highlight.queue?.ids ?? [])
  const runIsMarked = (runId: string, runNeeds: readonly QueueItem[]) =>
    markedRunIds.has(runId) || runNeeds.some((need) => markedItemIds.has(need.id))
  const { run } = state
  const kept = useKeptStore(null)
  const [linesState, dispatchLines] = useReducer(linesReducer, kept, loadLinesState)
  const [openedRuns, setOpenedRuns] = useState<ReadonlySet<string>>(() => defaultOpenedRuns ?? new Set())
  useEffect(() => {
    if (state.loading || state.readAt === null) return
    dispatchLines({ type: 'sync_boards', boards: state.boards })
  }, [state.loading, state.readAt, state.boards])
  useEffect(() => {
    saveLinesChoice(kept, 'tracks', linesState.tracks)
    saveLinesChoice(kept, 'queue', linesState.queue)
  }, [kept, linesState.tracks, linesState.queue])
  useEffect(() => {
    dispatchLines({ type: 'clear_revealed', items: state.items })
  }, [state.items])
  const lastBoardId = useRef(state.boardId)
  useEffect(() => {
    if (lastBoardId.current === state.boardId) return
    lastBoardId.current = state.boardId
    if (linesState.tracks.mode === 'selected' || linesState.queue.mode === 'selected') {
      for (const id of linesState.revealed) dispatchLines({ type: 'hide_revealed', id })
      setOpenedRuns(new Set())
    }
  }, [state.boardId, linesState.tracks.mode, linesState.queue.mode, linesState.revealed])
  const lastTracksChoice = useRef(linesState.tracks)
  useEffect(() => {
    if (lastTracksChoice.current === linesState.tracks) return
    lastTracksChoice.current = linesState.tracks
    setOpenedRuns(new Set())
  }, [linesState.tracks])
  // The run that is followed has its row, though the list stops at the newest runs.
  const runs = run === null || state.runs.some((each) => each.id === run.id) ? state.runs : [...state.runs, run]
  const sections = overviewSections(state.boards, runs, state.items, nowMs)
  const { selected: selectedLine, hiddenItems, nextHiddenItem } = linesSummary(
    linesState,
    state.boards,
    runs,
    state.items,
    state.boardId,
  )
  const revealedSet = new Set(linesState.revealed)
  const revealedRunIds = new Set(
    state.items.filter((each) => revealedSet.has(each.id) && each.run != null).map((each) => each.run!),
  )
  const lineMatchedRuns = state.runs.filter((each) => runMatchesLines(each, linesState.tracks, selectedLine))
  const [promptOpen, setPromptOpen] = useState(false)
  const chips = versionChips(state.versions, nowMs)
  const board = state.boards.find((each) => each.id === state.boardId)
  const count = (each: RunFilter) => runsShown(lineMatchedRuns, each).length
  const filters = [
    { id: 'all', word: `All ${count('all')}` },
    { id: 'running', word: `Running ${count('running')}` },
    { id: 'finished', word: `Finished ${count('finished')}` },
  ] as const
  const filtered = runsShown(lineMatchedRuns, filter)
  const arranged =
    tracksView === null ? filtered : arrangeTracks(filtered, tracksView, { nowMs, waitMsByRun })
  const listed = new Set(arranged.map((each) => each.id))
  const arrangedIndex = new Map(arranged.map((each, index) => [each.id, index]))
  const bands =
    tracksLens === null
      ? null
      : tracksBandsOf(arranged, tracksLens, tracksView?.sort ?? null, { nowMs, waitMsByRun })
  const bandedRunIds = new Set(
    bands === null ? [] : bands.flatMap((band) => band.rows.map((row) => row.run.id)),
  )
  const [exporting, setExporting] = useState(false)
  const [exportError, setExportError] = useState<string | null>(null)
  const handleExport = async (format: ExportFormat) => {
    setExporting(true)
    setExportError(null)
    try {
      const result = await exportRuns(owner, filtered, filter, format)
      await saveExport(result, owner)
    } catch (error) {
      setExportError(error instanceof Error ? error.message : String(error))
    } finally {
      setExporting(false)
    }
  }
  const titleOf = useTitles(owner, state.runs)
  const [folded, setFolded] = useState<ReadonlySet<string | null>>(new Set())
  /** An item with no run that is open in place of a run. */
  const [loose, setLoose] = useState<string | null>(null)
  /** The open row was closed, and no other was opened. */
  const [shut, setShut] = useState(false)
  /** The open run has the page to itself. */
  const [full, setFull] = useState(defaultFull)
  const [taskOpen, setTaskOpen] = useState(false)
  /** What the last answer did, kept while the page goes on to the next thing that waits. */
  const [said, setSaid] = useState<{ run: string; words: string } | null>(null)
  /** Status message from key 3 (`show-waiting`) when nothing waits or the filter hides it. */
  const [waitingNote, setWaitingNote] = useState<string | null>(null)
  const lastWaitingSignal = useRef(waitingSignal)

  useEffect(() => {
    actions.holdChosen(true)
    return () => actions.holdChosen(false)
  }, [actions])

  const pickRun = (id: string) => {
    setLoose(null)
    setShut(false)
    void actions.selectRun(id)
  }
  const pickItem = (item: QueueItem) => {
    if (item.run != null && state.runs.some((each) => each.id === item.run)) pickRun(item.run)
    else {
      setLoose(item.id)
      setShut(false)
    }
  }
  /** Opens a row the person did not press, so what hides it is undone. */
  const goTo = (item: QueueItem) => {
    if (item.run != null && !listed.has(item.run)) onFilter('all')
    const holds = sections.find((each) => each.runs.some((one) => one.run.id === item.run))
    if (holds !== undefined && folded.has(holds.id)) fold(holds.id)
    pickItem(item)
  }

  const needs = state.items.filter((each) => run !== null && each.run === run.id)
  const items = itemsOf(sections)
  const visibleItems = state.items.filter((each) =>
    itemMatchesLines(each, runs, state.boards, linesState.queue, selectedLine),
  )
  // With no run to show, what waits is shown without being picked.
  const item = items.find((each) => each.id === loose) ?? (run === null ? (visibleItems[0] ?? null) : null)

  // An answer that leaves nothing on the run goes on to the run that has waited longest.
  const waited = useRef<string | null>(null)
  const next = longestWaiting(visibleItems)
  const shownId = run?.id ?? null
  const openId = shut ? null : (item?.id ?? shownId)

  const revealHiddenItem = (target: QueueItem) => {
    dispatchLines({ type: 'reveal_item', id: target.id })
    const holds = sections.find(
      (each) => each.items.some((one) => one.id === target.id) || each.runs.some((one) => one.run.id === target.run),
    )
    if (holds !== undefined && folded.has(holds.id)) fold(holds.id)
    setFull(false)
    pickItem(target)
  }

  // `o` shows the next waiting item hidden by the Lines control without changing the selector or the control.
  useEffect(() => {
    if (nextHiddenItem === null) return
    const onKey = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return
      if (event.key !== 'o' && event.key !== 'O') return
      if (isTyping(event.target as HTMLElement | null)) return
      const above = document.querySelector('dialog[open], [role="dialog"], [role="menu"]') !== null
      if (above) return
      event.preventDefault()
      revealHiddenItem(nextHiddenItem)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  })

  // An explicit run request (e.g. from the command palette) clears obscuring state and wins over the arrival effect.
  const arrived = useRef(false)
  const takenRunReq = useRef<number | null>(null)
  useEffect(() => {
    if (openRunRequest == null || takenRunReq.current === openRunRequest.n) return
    takenRunReq.current = openRunRequest.n
    arrived.current = true
    onOpenRunRequestTaken?.()
    const hiddenByLens = bands !== null && !bandedRunIds.has(openRunRequest.id)
    if (!listed.has(openRunRequest.id) || hiddenByLens) {
      if (!listed.has(openRunRequest.id)) onFilter('all')
      setOpenedRuns((prev) => nextOpenedRuns(prev, openRunRequest, true))
    }
    const holds = sections.find((each) => each.runs.some((one) => one.run.id === openRunRequest.id))
    if (holds !== undefined && folded.has(holds.id)) fold(holds.id)
    setFull(false)
    pickRun(openRunRequest.id)
  })

  // An explicit Queue item request (e.g. clicking a runless item in the tray) clears obscuring state and selects
  // that specific item — both on reopen mount (once items load) and when Overview is already mounted.
  const takenItemReq = useRef<number | null>(null)
  useEffect(() => {
    if (openItemRequest == null || takenItemReq.current === openItemRequest.n) return
    const target = state.items.find((each) => each.id === openItemRequest.id)
    if (target === undefined) {
      if (state.loading || state.readAt === null) return
      takenItemReq.current = openItemRequest.n
      arrived.current = true
      onOpenItemRequestTaken?.()
      return
    }
    takenItemReq.current = openItemRequest.n
    arrived.current = true
    onOpenItemRequestTaken?.()
    setWaitingNote(null)
    const hiddenByLens = target.run != null && bands !== null && !bandedRunIds.has(target.run)
    if (target.run != null && (!listed.has(target.run) || hiddenByLens)) {
      if (!listed.has(target.run)) onFilter('all')
      setOpenedRuns((prev) => (prev.has(target.run!) ? prev : new Set(prev).add(target.run!)))
    }
    dispatchLines({ type: 'reveal_item', id: target.id })
    const holds = sections.find(
      (each) => each.items.some((one) => one.id === target.id) || each.runs.some((one) => one.run.id === target.run),
    )
    if (holds !== undefined && folded.has(holds.id)) fold(holds.id)
    setFull(false)
    pickItem(target)
    requestAnimationFrame(() => {
      const btn = rows.current?.querySelector<HTMLElement>('[data-row="open"] button')
      btn?.focus()
    })
  })

  // The page opens on the run the person chose while it goes or waits, else on what has waited longest.
  useEffect(() => {
    if (arrived.current || state.loading || run === null) return
    arrived.current = true
    if (actions.followsChosen() && (needs.length > 0 || !runIsOver(run))) return
    if (next !== null) goTo(next)
    else pickRun(run.id)
  })

  // A row that opens or closes moves the ones under it, so the open one is brought into view if it is off-screen.
  const rows = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const row = rows.current?.querySelector('[data-row="open"]')
    if (row == null) return
    const { top, bottom } = row.getBoundingClientRect()
    if (bottom < 0 || top > window.innerHeight * 0.6) row.scrollIntoView({ block: 'start' })
  }, [openId, full])

  useEffect(() => {
    if (!full) return
    const onKey = (event: KeyboardEvent) => {
      // What lies above the page takes its own Escape, and so does a box that is typed in.
      const typing = event.target instanceof HTMLElement && event.target.closest('input, textarea, select') !== null
      const above = document.querySelector('dialog[open], aside, [role="dialog"], [role="menu"]') !== null
      if (event.key === 'Escape' && !typing && !above) setFull(false)
    }
    document.addEventListener('keydown', onKey, true)
    return () => document.removeEventListener('keydown', onKey, true)
  }, [full])
  useEffect(() => {
    if (state.sending) return
    if (needs.length > 0) waited.current = shownId
    else if (waited.current === shownId && shownId !== null && state.notice !== null) {
      waited.current = null
      if (next === null) return
      setSaid({ run: shownId, words: state.notice })
      setFull(false)
      goTo(next)
    }
  })

  useEffect(() => {
    if (waitingSignal === lastWaitingSignal.current) return
    lastWaitingSignal.current = waitingSignal
    const target = longestWaiting(state.items) ?? state.items[0] ?? null
    if (target === null) {
      setWaitingNote('Nothing is waiting for you.')
      return
    }
    setFull(false)
    const holds = sections.find((each) => each.runs.some((one) => one.run.id === target.run))
    if (holds !== undefined && folded.has(holds.id)) fold(holds.id)
    if (!itemMatchesLines(target, runs, state.boards, linesState.queue, selectedLine)) {
      const tag = lineTag(resolveItemLine(target, runs, state.boards))
      setWaitingNote(
        `What has waited longest is hidden by the Lines filter${tag === '' ? '' : ` (${tag})`}. Press o to show it.`,
      )
      return
    }
    if (target.run != null && !listed.has(target.run)) {
      // Per ts-0569-wk: say which filter hides it, and do not clear the filter.
      setWaitingNote(`What has waited longest is hidden by the "${filter}" filter.`)
      return
    }
    setWaitingNote(null)
    pickItem(target)
    requestAnimationFrame(() => {
      const btn = rows.current?.querySelector<HTMLElement>('[data-row="open"] button')
      btn?.focus()
    })
  })

  const waiting = state.items.length
  // An empty list is only called clear once it was read.
  const listState = queueListState(state, () => void actions.refreshBoards(), onTrust)
  const unread = waiting === 0 && listState.kind !== 'read'
  const quiet = sections.flatMap((section) => section.runs).filter((each) => each.quiet).length
  const going = state.runs.filter((each) => !runIsOver(each)).length
  const fold = (id: string | null) =>
    setFolded((now) => {
      const then = new Set(now)
      if (!then.delete(id)) then.add(id)
      return then
    })
  // The whole board, so a filter on the Tasks page does not hide the task here.
  const taskOf = (key: string | undefined) =>
    [...(drawer?.data.corpus ?? []), ...(drawer?.data.tasks ?? [])].find((each) => each.key === key)
  const task = taskOf(run?.tasks[0]?.key)
  // Words about a card that answers in a list are said at that card, while it shows; else in the banner.
  const shownItems = item !== null ? [item] : needs
  const about = shownItems.find((each) => each.id === state.refusalItem)
  const refusal =
    state.refusal !== null &&
    about !== undefined &&
    about.id !== (item === null ? needs[0]?.id : undefined) &&
    answersInList(about)
      ? { item: about.id, message: state.refusal }
      : null
  const queue = (open: QueueItem | null, others: readonly QueueItem[]) => (
    <Queue
      refusal={refusal}
      open={open}
      others={others}
      diff={open?.kind === 'review' ? state.diff : null}
      diffProblem={open?.kind === 'review' ? state.diffProblem : null}
      followUps={open?.kind === 'review' ? state.followUps : []}
      followUpsProblem={open?.kind === 'review' ? state.followUpsProblem : null}
      foldedAfterStart={open?.kind === 'review' ? state.foldedAfterStart : []}
      askingAccept={state.askingAccept}
      picked={state.picked}
      patch={state.patch}
      sending={state.sending}
      answering={state.answering}
      opening={state.opening}
      hostRefusal={state.hostRefusal}
      onOpenHosts={
        onOpenHosts === undefined ? undefined : (target) => onOpenHosts(hostSettingsBoard(runs, target, state.boardId))
      }
      sourceFacts={state.sourceFacts}
      confirmingDiscard={state.confirmingDiscard}
      budget={parseBudget(state.budget)}
      record={state.record}
      onDiscuss={
        onDiscuss === undefined ? undefined : (line) => onDiscuss(line, discussItemBoard(runs, open, state.followed))
      }
      actions={actions}
      listState={listState}
      loadingDelayMs={loadingDelayMs}
    />
  )
  const open = item === null && run !== null && state.followed !== null && !shut ? run : null
  const visibleLooseItems =
    full && open !== null
      ? []
      : sections.flatMap((section) =>
          section.items.filter(
            (each) =>
              itemMatchesLines(each, runs, state.boards, linesState.queue, selectedLine) ||
              revealedSet.has(each.id),
          ),
        )
  const visibleBands =
    bands === null
      ? null
      : full && open !== null
        ? bands
            .map((band) => ({ ...band, rows: band.rows.filter((row) => row.run.id === open.id) }))
            .filter((band) => band.rows.length > 0)
        : bands
  const openedOutsideLens =
    bands === null
      ? []
      : runs.filter(
          (each) =>
            !bandedRunIds.has(each.id) &&
            (isRunPinnedOpen(each.id, openedRuns, uiState) || revealedRunIds.has(each.id)) &&
            (!full || open === null || each.id === open.id),
        )
  /** The open row is drawn: no filter, lens, or folded project hides it. */
  const openShows =
    bands !== null
      ? (open !== null && (bandedRunIds.has(open.id) || openedOutsideLens.some((each) => each.id === open.id))) ||
        visibleLooseItems.some((each) => each.id === openId)
      : sections.some(
          (each) =>
            !folded.has(each.id) &&
            ((open !== null &&
              (full ||
                listed.has(open.id) ||
                revealedRunIds.has(open.id) ||
                isRunPinnedOpen(open.id, openedRuns, uiState)) &&
              each.runs.some((one) => one.run.id === open.id)) ||
              each.items.some(
                (one) =>
                  one.id === openId &&
                  (itemMatchesLines(one, runs, state.boards, linesState.queue, selectedLine) ||
                    revealedSet.has(one.id)),
              )),
        )
  // What the last thing done says is on the row it was done to, or above the rows when that one is not drawn.
  const words = (
    <>
      {state.refusal === null || refusal !== null ? null : (
        <Callout tone="error" role="alert" className="flex items-center justify-between gap-3 p-3 text-sm">
          <span className="whitespace-pre-wrap">{state.refusal}</span>
          <Button variant="ghost" size="sm" onClick={actions.dismissRefusal}>
            Dismiss the message
          </Button>
        </Callout>
      )}
      {state.notice === null ? null : (
        <Callout tone="info" role="status" className="p-3 text-sm">
          {state.notice}
        </Callout>
      )}
    </>
  )

  return (
    <TooltipProvider>
      <section aria-label="Overview" className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="text-lg font-semibold">Overview</h1>
          <span className="text-xs text-muted-foreground">
            {[
              ...(unread ? [] : [waiting === 0 ? 'Nothing needs you' : `${waiting} waiting for you`]),
              `${going} going`,
              ...(quiet === 0 ? [] : [`${quiet} may be stuck`]),
            ].join(' · ')}
          </span>
          <div className="ml-auto flex flex-wrap items-center gap-2">
            <LinesControl
              boards={state.boards}
              selected={selectedLine}
              choice={linesState.tracks}
              onChoose={(choice) => dispatchLines({ type: 'set_both', choice })}
              onToggleLine={(target) =>
                dispatchLines({ type: 'toggle_both_line', target, boards: state.boards, boardId: state.boardId })
              }
            />
            <ChoiceGroup label="Runs shown" choices={filters} chosen={filter} onChoose={onFilter} />
            <Button
              variant="outline"
              size="sm"
              disabled={exporting || filtered.length === 0}
              onClick={() => void handleExport('jsonl')}
            >
              Export JSONL
            </Button>
            <Button
              variant="outline"
              size="sm"
              disabled={exporting || filtered.length === 0}
              onClick={() => void handleExport('csv')}
            >
              Export CSV
            </Button>
            <Button variant="outline" size="sm" aria-expanded={promptOpen} onClick={() => setPromptOpen(!promptOpen)}>
              {promptOpen ? 'Hide quick prompt' : 'New quick prompt'}
            </Button>
          </div>
        </div>
        {exportError === null ? null : (
          <Callout tone="error" role="alert" className="p-3 text-sm">
            {`Could not export runs: ${exportError}`}
          </Callout>
        )}
        {state.connection === 'lost' ? (
          <Callout tone="warning" role="status" className="p-3 text-sm">
            Connection to Collide was lost. Reconnecting…
          </Callout>
        ) : null}
        {state.problem === null ? null : (
          <Callout tone="error" role="alert" className="p-3 text-sm">
            {state.problem}
          </Callout>
        )}
        {chips === null || chips.inUse.flag === null ? null : (
          <Chips inUse={chips.inUse} published={null} />
        )}
        {promptOpen ? (
          <section aria-label="Quick prompt" className="fold-in flex flex-col gap-2">
            {board === undefined ? null : (
              <p className="text-sm text-muted-foreground">
                The run starts in <b className="text-foreground">{boardName(board)}</b>. Choose another project in the menu
                above.
              </p>
            )}
            <PromptBox
              ready={state.boardId !== null}
              sending={state.sending}
              budget={state.budget}
              onBudget={actions.setBudget}
              guard={shownGuard(state.guardChoice, state.guard, state.boardId)}
              onGuard={actions.setGuardMode}
              flags={shownFlags(state.guardChoice, state.guard, state.boardId)}
              presence={state.presence}
              onPresence={actions.setPresence}
              onStart={async (prompt) => {
                const started = await actions.startRun(prompt)
                if (started) {
                  setPromptOpen(false)
                  setLoose(null)
                  setShut(false)
                }
                return started
              }}
            />
          </section>
        ) : null}
        {waitingNote === null ? null : (
          <Callout tone="info" role="status" className="p-3 text-sm">
            {waitingNote}
          </Callout>
        )}
        {hiddenItems.length === 0 ? null : (
          <div
            role="status"
            aria-label="Hidden waiting items"
            className="flex flex-col gap-2 rounded-md border border-ask-edge bg-ask-tint px-3 py-2 text-xs"
          >
            <div className="flex flex-wrap items-center gap-2">
              <span>
                {hiddenItems.length === 1
                  ? '1 waiting item hidden on another line'
                  : `${hiddenItems.length} waiting items hidden on other lines`}
              </span>
              <Button
                variant="link"
                size="sm"
                className="h-auto p-0 text-xs"
                onClick={() => dispatchLines({ type: 'toggle_hidden' })}
              >
                {linesState.showHidden ? 'Hide' : 'Show'}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                className="ml-auto h-auto px-2 py-0.5 text-xs"
                onClick={() => nextHiddenItem !== null && revealHiddenItem(nextHiddenItem)}
              >
                Open next (o)
              </Button>
            </div>
            {!linesState.showHidden ? null : (
              <ul className="flex flex-col gap-1.5 border-t border-ask-edge/60 pt-2">
                {hiddenItems.map((hidden) => {
                  const tag = lineTag(resolveItemLine(hidden, runs, state.boards))
                  return (
                    <li key={hidden.id} className="flex flex-wrap items-center gap-2">
                      <span className="font-medium text-foreground">{hidden.title}</span>
                      {tag === '' ? null : (
                        <Badge variant="outline" className="text-xs">
                          {tag}
                        </Badge>
                      )}
                      <span className="text-muted-foreground">{QUEUE_KIND_WORDS[hidden.kind]}</span>
                      <Button
                        variant="outline"
                        size="sm"
                        className="ml-auto h-6 px-2 text-xs"
                        onClick={() => revealHiddenItem(hidden)}
                      >
                        Open
                      </Button>
                    </li>
                  )
                })}
              </ul>
            )}
          </div>
        )}
        {unread ? queue(null, []) : null}
        {openShows ? null : words}
        {!unread && runs.length === 0 && items.length === 0 ? (
          <div className="flex flex-col items-start gap-3 text-sm text-muted-foreground">
            <p>Nothing has run yet. Open a ready task and press Launch, or start a quick prompt here.</p>
            <div className="flex gap-2">
              <Button size="sm" onClick={onShowTasks}>
                Open Tasks
              </Button>
              <Button variant="outline" size="sm" onClick={() => setPromptOpen(true)}>
                New quick prompt
              </Button>
            </div>
          </div>
        ) : null}
        {ui === undefined || uiState === null ? null : <TracksChip ui={ui} state={uiState} />}
        {bands !== null ? (
          <div ref={rows} className="flex flex-col gap-5">
            {visibleLooseItems.length === 0 ? null : (
              <section aria-label="Waiting items" className="flex flex-col gap-2">
                <h2 className="text-sm font-semibold">Waiting items</h2>
                {visibleLooseItems.map((each) => {
                  const tag = lineTag(resolveItemLine(each, runs, state.boards))
                  const hiddenByLines = !itemMatchesLines(each, runs, state.boards, linesState.queue, selectedLine)
                  return (
                    <Row
                      key={each.id}
                      name={each.title}
                      under={hiddenByLines && tag !== '' ? `Hidden line · ${tag}` : tag}
                      open={openId === each.id}
                      marked={markedItemIds.has(each.id)}
                      state={<span className="font-semibold text-waiting">{QUEUE_KIND_WORDS[each.kind]}</span>}
                      onToggle={() => (openId === each.id ? setShut(true) : pickItem(each))}
                    >
                      {words}
                      {queue(null, [each])}
                    </Row>
                  )
                })}
              </section>
            )}
            {visibleBands === null || (full && open !== null && visibleBands.length === 0) ? null : (
            <div role="region" aria-label={`Tracks lens: ${tracksLens?.title ?? ''}`} className="flex flex-col gap-4">
              {visibleBands.map((band) => (
                <section key={band.notGrouped ? '__not-grouped__' : band.name} aria-label={band.name} className="flex flex-col gap-2">
                  <div className="flex flex-wrap items-baseline gap-2">
                    <h2 className="text-sm font-semibold">{band.name}</h2>
                    <span className="text-xs text-muted-foreground">{`${band.rows.length} ${band.rows.length === 1 ? 'run' : 'runs'}`}</span>
                    {band.reason === null ? null : (
                      <span className="text-xs text-muted-foreground">{band.reason}</span>
                    )}
                  </div>
                  {band.rows.map((row) => {
                    const entry = {
                      run: row.run,
                      needs: state.items.filter((each) => each.run === row.run.id),
                      quiet: isQuiet(row.run, nowMs),
                    }
                    return (
                      <RunRow
                        key={row.run.id}
                        entry={entry}
                        title={titleOf(row.run)}
                        nowMs={nowMs}
                        open={open?.id === row.run.id}
                        sortLabel={row.sortLabel}
                        marked={runIsMarked(row.run.id, entry.needs)}
                        dimmed={row.dimmed}
                        onToggle={() => {
                          if (open?.id !== row.run.id) return pickRun(row.run.id)
                          setShut(true)
                          setFull(false)
                        }}
                      >
                        {open === null || state.followed === null ? null : (
                          <>
                            {words}
                            <RunPane
                              key={open.id}
                              owner={owner}
                              state={state}
                              run={open}
                              followed={state.followed}
                              needs={needs}
                              cards={queue(needs[0] ?? null, needs.slice(1))}
                              nowMs={nowMs}
                              full={full}
                              onFull={setFull}
                              onOpenTask={task === undefined ? null : () => setTaskOpen(true)}
                              onDiscuss={onDiscuss}
                              onDiscussOptimize={
                                onDiscussOptimize === undefined
                                  ? undefined
                                  : (session, note) => onDiscussOptimize(session, note, discussRunBoard(open, state.followed))
                              }
                              focusNeedsSignal={waitingSignal}
                              actions={actions}
                            />
                          </>
                        )}
                      </RunRow>
                    )
                  })}
                </section>
              ))}
            </div>
            )}
            {openedOutsideLens.length === 0 ? null : (
              <section aria-label="Opened outside lens" className="flex flex-col gap-2">
                <h2 className="text-sm font-semibold">Opened outside lens</h2>
                {openedOutsideLens.map((each) => {
                  const entry = {
                    run: each,
                    needs: state.items.filter((item) => item.run === each.id),
                    quiet: isQuiet(each, nowMs),
                  }
                  return (
                    <RunRow
                      key={each.id}
                      entry={entry}
                      title={titleOf(each)}
                      nowMs={nowMs}
                      open={open?.id === each.id}
                      marked={runIsMarked(each.id, entry.needs)}
                      onToggle={() => {
                        if (open?.id !== each.id) return pickRun(each.id)
                        setShut(true)
                        setFull(false)
                      }}
                    >
                      {open === null || state.followed === null ? null : (
                        <>
                          {words}
                          <RunPane
                            key={open.id}
                            owner={owner}
                            state={state}
                            run={open}
                            followed={state.followed}
                            needs={needs}
                            cards={queue(needs[0] ?? null, needs.slice(1))}
                            nowMs={nowMs}
                            full={full}
                            onFull={setFull}
                            onOpenTask={task === undefined ? null : () => setTaskOpen(true)}
                            onDiscuss={onDiscuss}
                            onDiscussOptimize={
                              onDiscussOptimize === undefined
                                ? undefined
                                : (session, note) => onDiscussOptimize(session, note, discussRunBoard(open, state.followed))
                            }
                            focusNeedsSignal={waitingSignal}
                            actions={actions}
                          />
                        </>
                      )}
                    </RunRow>
                  )
                })}
              </section>
            )}
          </div>
        ) : (
        <div ref={rows} role="group" aria-label="Runs by project" className="flex flex-col gap-5">
          {sections.map((section) => {
            const shownBase = section.runs.filter((each) =>
              full && open !== null
                ? each.run.id === open.id
                : listed.has(each.run.id) ||
                  revealedRunIds.has(each.run.id) ||
                  isRunPinnedOpen(each.run.id, openedRuns, uiState),
            )
            const shown =
              tracksView?.sort == null
                ? shownBase
                : [...shownBase].sort(
                    (a, b) =>
                      (arrangedIndex.get(a.run.id) ?? Infinity) - (arrangedIndex.get(b.run.id) ?? Infinity),
                  )
            const shownItems =
              full && open !== null
                ? []
                : section.items.filter(
                    (each) =>
                      itemMatchesLines(each, runs, state.boards, linesState.queue, selectedLine) ||
                      revealedSet.has(each.id),
                  )
            if (full && open !== null && shown.length === 0) return null
            if (
              linesState.tracks.mode !== 'all' &&
              shown.length === 0 &&
              shownItems.length === 0 &&
              !section.missing
            ) {
              return null
            }
            return (
              <section key={section.id ?? ''} aria-label={section.name} className="flex flex-col gap-2">
                <h2>
                  <button
                    type="button"
                    aria-expanded={!folded.has(section.id)}
                    onClick={() => fold(section.id)}
                    className="flex cursor-pointer items-center gap-2 text-left text-sm font-semibold"
                  >
                    <span aria-hidden="true">{folded.has(section.id) ? '▸' : '▾'}</span>
                    {section.name}
                    {section.waiting === 0 ? null : (
                      <Badge variant="destructive" className="text-xs">{`${section.waiting} waiting`}</Badge>
                    )}
                    {section.failed === 0 ? null : (
                      <Badge variant="outline" className="border-failed/50 text-xs text-failed">
                        {`${section.failed} failed`}
                      </Badge>
                    )}
                    {section.stuck === 0 ? null : (
                      <Badge variant="outline" className="border-waiting/50 text-xs text-waiting">
                        {`${section.stuck} may be stuck`}
                      </Badge>
                    )}
                  </button>
                </h2>
                {folded.has(section.id) ? null : (
                  <div className="fold-in flex flex-col gap-2">
                    {section.missing ? (
                      <p className="text-xs text-muted-foreground">
                        Its folder was not found. Choose the project in the menu above to locate it.
                      </p>
                    ) : section.runs.length + section.items.length === 0 ? (
                      <p className="text-xs text-muted-foreground">No runs yet.</p>
                    ) : null}
                    {shownItems.map((each) => {
                      const tag = lineTag(resolveItemLine(each, runs, state.boards))
                      const hiddenByLines = !itemMatchesLines(each, runs, state.boards, linesState.queue, selectedLine)
                      return (
                        <Row
                          key={each.id}
                          name={each.title}
                          under={hiddenByLines && tag !== '' ? `Hidden line · ${tag}` : tag}
                          open={openId === each.id}
                          marked={markedItemIds.has(each.id)}
                          state={<span className="font-semibold text-waiting">{QUEUE_KIND_WORDS[each.kind]}</span>}
                          onToggle={() => (openId === each.id ? setShut(true) : pickItem(each))}
                        >
                          {words}
                          {queue(null, [each])}
                        </Row>
                      )
                    })}
                    {section.runs.length > 0 && shown.length === 0 ? (
                      <p className="text-xs text-muted-foreground">
                        {filter === 'running'
                          ? 'No run is going.'
                          : filter === 'finished'
                            ? 'No run has finished.'
                            : 'No run on the shown lines.'}
                      </p>
                    ) : null}
                    {shown.map((each) => {
                      const hiddenByLines = !runMatchesLines(each.run, linesState.tracks, selectedLine)
                      const hiddenLineTag = hiddenByLines
                        ? `Hidden · ${lineTag({
                            board: each.run.board ?? null,
                            boardName: section.id === null ? null : section.name,
                            line: each.run.line,
                          })}`
                        : undefined
                      return (
                      <Fragment key={each.run.id}>
                        <RunRow
                          entry={each}
                          title={titleOf(each.run)}
                          nowMs={nowMs}
                          open={open?.id === each.run.id}
                          hiddenLineTag={hiddenLineTag}
                          marked={runIsMarked(each.run.id, each.needs)}
                          onToggle={() => {
                            if (open?.id !== each.run.id) return pickRun(each.run.id)
                            setShut(true)
                            setFull(false)
                          }}
                        >
                          {open === null || state.followed === null ? null : (
                            <>
                              {words}
                              <RunPane
                                key={open.id}
                                owner={owner}
                                state={state}
                                run={open}
                                followed={state.followed}
                                needs={needs}
                                cards={queue(needs[0] ?? null, needs.slice(1))}
                                nowMs={nowMs}
                                full={full}
                                onFull={setFull}
                                onOpenTask={task === undefined ? null : () => setTaskOpen(true)}
                                onDiscuss={onDiscuss}
                                onDiscussOptimize={
                                  onDiscussOptimize === undefined
                                    ? undefined
                                    : (session, note) => onDiscussOptimize(session, note, discussRunBoard(open, state.followed))
                                }
                                focusNeedsSignal={waitingSignal}
                                actions={actions}
                              />
                            </>
                          )}
                        </RunRow>
                        {said?.run === each.run.id ? (
                          <p role="status" className="px-3 text-sm text-muted-foreground">
                            {said.words}
                          </p>
                        ) : null}
                      </Fragment>
                      )
                    })}
                  </div>
                )}
              </section>
            )
          })}
        </div>
        )}
        {!taskOpen || drawer === null || task === undefined ? null : (
          <Drawer
            {...drawer}
            owner={owner}
            shown={task}
            onDiscuss={onDiscuss}
            onOpenTask={() => {}}
            onClose={() => setTaskOpen(false)}
          />
        )}
      </section>
    </TooltipProvider>
  )
}
