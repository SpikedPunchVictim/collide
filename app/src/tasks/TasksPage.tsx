// The Tasks page (ts-0181-ft; 0.11; notes 3 to 7 of the board mock): the board's tasks as columns over the selected
// view, a line for what the view says of itself, and a place for the drawer, which `ts-0184-hv` fills. The columns come
// from the sources' declared statuses (`model.ts`); a fold is kept per board and view (`folds.ts`).
import type { PlanTarget } from '../planning/session.ts'
import { Callout } from '@/components/callout'
import { type KeyboardEvent, type ReactNode, useEffect, useMemo, useRef, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card as Panel } from '@/components/ui/card'
import { cn } from '@/lib/utils'
import { Drawer } from '../drawer/Drawer.tsx'
import { Crumbs, type CrumbInfo } from '../drawer/Crumbs.tsx'
import { EpicDrawer } from '../drawer/EpicDrawer.tsx'
import { GoneDrawer } from '../drawer/GoneDrawer.tsx'
import { NO_TRAIL, type Target, type Trail, crumb as crumbOf, open as openOnTrail, unfold } from '../drawer/trail.ts'
import type { BoardNote } from '../drawer/types.ts'
import { EpicStrip } from '../epics/EpicStrip.tsx'
import { LitLine } from '../epics/LitLine.tsx'
import { boardLit, boardWords, epicsOf, litIds, outsideView, walkWords } from '../epics/model.ts'
import { FilterBar } from '../filters/FilterBar.tsx'
import { NO_FILTERS, filterCount, headingOf, summaryOf } from '../filters/model.ts'
import { FilterEpicsPills } from './FilterEpicsPills.tsx'
import { useCardMotion } from './card-motion.ts'
import { GroupBuildBar } from './GroupBuildBar.tsx'
import { GroupBuildDialog } from './GroupBuildDialog.tsx'
import { type SelectableTask, rangeSelection, toggleSelection } from './selection.ts'
import { DeskPill } from '../desk/DeskPill.tsx'
import { FocusChips } from '../desk/FocusChips.tsx'
import { type FocusState, addFocusTask, clearFocus, removeFocusTask, undoFocus } from '../desk/focus.ts'
import { actionForKey, hasModifier } from '../frame/actions.ts'
import { isTyping } from '../frame/tabs.ts'
import type { OwnerClient } from '../owner/client.ts'
import { CardButton } from './CardButton.tsx'
import { ColumnsMenu } from './ColumnsMenu.tsx'
import { MarkedContext, NOT_MARKED } from './marked.ts'
import { columnDot } from './colours.ts'
import { COLUMN_SUB, COLUMN_WORDS, type ColumnListState, columnCount, columnStateOf } from './column-state.ts'
import { ListState } from '../components/list-state.tsx'
import type { Clock } from './live.ts'
import { agoWords } from './live.ts'
import { useKeptStore } from '../defaults/mode.ts'
import { type FoldStore, isShut, readFolds, toggleFold } from './folds.ts'
import { type LayoutKind, layoutOf, writeLayout } from './layout.ts'
import { LayoutSwitch, WalkView } from './Layouts.tsx'
import { LensBoard } from './LensBoard.tsx'
import { lensBoardOf } from './lens.ts'
import {
  type CardSort,
  type Column,
  type Lane,
  cardIdOf,
  lanesOf,
  reportLines,
  shortIdOf,
  shortIdOfKey,
  tailOf,
} from './model.ts'
import { type Direction, neighbour } from './navigation.ts'
import type { TasksData, ViewEntry } from './types.ts'
import type { TasksState } from './useTasks.ts'
import { ALL_TASKS } from './ViewPicker.tsx'
import { goalTitle, goalsOf, stepsOf } from './walk.ts'
import { countOf, countWords } from '../lib/format.ts'
import type { Lens } from '../ui/index.ts'
import type { ColumnsChoice } from '../ui/state.ts'

/** What the Tasks page shows, as the Desk may be told it. */
export interface TasksScreen {
  /** The board it was read from. */
  readonly board: string
  readonly view: string | null
  readonly tasks: readonly string[]
  readonly openTask: string | null
}

export interface TasksPageProps {
  /** The way to the daemon, which the drawer reads its task by. */
  readonly owner: OwnerClient
  /** The board the Tasks page reads, or null when none is open. */
  readonly boardId: string | null
  /** How the drawer's details name the board. */
  readonly board?: BoardNote | null
  readonly tasksPage: TasksState
  /** Where folds are kept. The webview's own, unless a test gives another. */
  readonly store?: FoldStore | null
  /** The banners above the board: Share with team and the trust notice (`ts-0194-qp`). */
  readonly notices?: ReactNode
  /** Describe what to show, which the filter bar holds (`ts-0206-nf`). */
  readonly describe?: ReactNode
  /** What the page shows in place of the board when the board has no task at all (`ts-0194-qp`). */
  readonly empty?: ReactNode
  /** A decision in the drawer asks to answer in the Queue: the frame shows that tab. */
  readonly onShowQueue?: () => void
  /** Launch a ready task from the drawer (Stage 9a). */
  readonly onLaunchTask?: (task: { readonly key: string; readonly title: string; readonly status: string }) => void
  /** Plan… on a task, a proposal or an epic (ts-0433-fz): the Planning tab opens its session. */
  readonly onPlan?: (target: PlanTarget) => void
  /** Discuss with the Desk on the task shown in the drawer (ts-0462-ap). */
  readonly onDiscuss?: (line: string) => void
  /** Opens the shared Desk session beside the board (ts-0498-hb). */
  readonly onOpenDesk?: () => void
  /** Told what the page shows, for the Desk (ts-0498-hb). */
  readonly onScreen?: (screen: TasksScreen | null) => void
  /** Optional active Desk focus chip state (ts-0498-hb). */
  readonly focus?: FocusState
  readonly onFocusChange?: (next: FocusState) => void
  /** Controlled screen-context sharing toggle kept in sync with DeskDock (ts-0498-hb). */
  readonly includeContext?: boolean
  readonly onToggleContext?: (next: boolean) => void
  /** Request to open a specific task's drawer from outside the page (e.g., command palette, ts-0431-nc). */
  readonly openTaskRequest?: { readonly key: string; readonly n: number } | null
  readonly onOpenTaskRequestTaken?: () => void
  /** Request to open the Filters panel and focus its search input (e.g., command palette, ts-0431-nc). */
  readonly openFiltersRequest?: number | null
  readonly onOpenFiltersRequestTaken?: () => void
  /** The clock of the loading delay, and the delay (ts-0309-ga); a test passes 0 to draw the bars at once. */
  readonly clock?: Clock
  readonly loadingDelayMs?: number
}

/** The Tasks page's own read in words (note 106): its loading words, and its error's. */
export const TASKS_WORDS = {
  loading: 'Loading the board',
  error: 'The board could not be read.',
} as const

const NO_LIT: ReadonlyMap<string, number> = new Map()
const NO_IDS: ReadonlySet<string> = new Set()
const noSelect = () => {}
const noColumns = () => {}
const noRetry = () => {}

const ARROWS: Record<string, Direction> = {
  'card-down': 'down',
  'card-up': 'up',
  'card-right': 'right',
  'card-left': 'left',
}

export function TasksPage({
  owner,
  boardId,
  board = null,
  tasksPage,
  store,
  notices,
  describe,
  empty,
  onShowQueue,
  onLaunchTask,
  onPlan,
  onDiscuss,
  onOpenDesk,
  onScreen,
  focus,
  onFocusChange,
  includeContext,
  onToggleContext,
  openTaskRequest,
  onOpenTaskRequestTaken,
  openFiltersRequest,
  onOpenFiltersRequestTaken,
  clock,
  loadingDelayMs,
}: TasksPageProps) {
  if (boardId === null) {
    return (
      <Panel aria-label="Tasks" className="mx-auto w-full max-w-xl items-center px-6 text-center">
        <h1 className="text-xl font-semibold">No board is open</h1>
        <p className="text-muted-foreground">Open a folder from the board menu to see its tasks.</p>
      </Panel>
    )
  }
  // A first read that failed has no board to keep: the error alone, with Retry.
  if (tasksPage.data === null && tasksPage.problem !== null) {
    return (
      <section aria-label="Tasks">
        <ListState kind="error" title={TASKS_WORDS.error} reason={tasksPage.problem} onRetry={tasksPage.reload} />
      </section>
    )
  }
  if (tasksPage.data === null) {
    return (
      <section aria-label="Tasks">
        <ListState kind="loading" label={TASKS_WORDS.loading} clock={clock} delayMs={loadingDelayMs} />
      </section>
    )
  }
  if (empty !== undefined && tasksPage.data.corpus.length === 0 && !tasksPage.data.settling) {
    return (
      <section aria-label="Tasks" className="flex flex-col gap-3">
        {notices}
        {empty}
      </section>
    )
  }
  const shown = (
    <MarkedContext.Provider value={tasksPage.marked ?? NOT_MARKED}>
    <Board
      key={boardId}
      notices={notices}
      describe={describe}
      owner={owner}
      boardId={boardId}
      board={board}
      view={tasksPage.view}
      entry={tasksPage.views.find((each) => each.view.name === tasksPage.view)}
      views={tasksPage.views}
      goal={tasksPage.goal}
      onGoal={tasksPage.chooseGoal}
      filters={tasksPage.filters}
      onFilters={tasksPage.setFilters}
      onSave={tasksPage.saveView}
      data={tasksPage.data}
      lens={tasksPage.lens ?? null}
      selectedIds={tasksPage.selectedIds ?? NO_IDS}
      onSelectGroup={tasksPage.selectIds ?? noSelect}
      groupBy={groupByOf(tasksPage)}
      columns={(tasksPage.groupBy ?? null) as ColumnsChoice | null}
      onColumns={tasksPage.setGroupBy}
      sort={sortOfField(tasksPage)}
      flashed={tasksPage.flashed}
      updatedAt={tasksPage.updatedAt}
      store={store}
      onShowQueue={onShowQueue}
      onLaunchTask={onLaunchTask}
      onPlan={onPlan}
      onDiscuss={onDiscuss}
      onOpenDesk={onOpenDesk}
      onScreen={onScreen}
      focus={focus}
      onFocusChange={onFocusChange}
      includeContext={includeContext}
      onToggleContext={onToggleContext}
      openTaskRequest={openTaskRequest}
      onOpenTaskRequestTaken={onOpenTaskRequestTaken}
      openFiltersRequest={openFiltersRequest}
      onOpenFiltersRequestTaken={onOpenFiltersRequestTaken}
      onRetry={tasksPage.reload}
    />
    </MarkedContext.Provider>
  )
  // A later read that failed keeps the board, under the error line, as of the last read that worked.
  if (tasksPage.problem === null) return shown
  return (
    <ListState kind="error" title={TASKS_WORDS.error} reason={tasksPage.problem} onRetry={tasksPage.reload} asOf={tasksPage.updatedAt}>
      {shown}
    </ListState>
  )
}

/**
 * How the columns are made: what an agent set (`set_view`'s `group_by`), else the `layout.groupBy` of the selected
 * view, which overrides how the sources would group.
 */
function groupByOf(tasksPage: TasksState): string | null {
  const entry = tasksPage.views.find((each) => each.view.name === tasksPage.view)
  return tasksPage.groupBy ?? entry?.view.layout?.groupBy ?? null
}

/**
 * How the cards of a column are ordered: what an agent set (`set_view`'s `sort`), else the `layout.sort` of the
 * selected view, so a view saved from an ask's chip reopens as the ask left the Tasks page (ts-0203-xn).
 */
export function sortOfField(tasksPage: TasksState): CardSort | null {
  const entry = tasksPage.views.find((each) => each.view.name === tasksPage.view)
  return tasksPage.sort ?? entry?.view.layout?.sort ?? null
}

interface BoardProps {
  readonly owner: OwnerClient
  readonly boardId: string
  readonly board: BoardNote | null
  readonly view: string | null
  /** The selected view as the board lists it, which says its layout and its goal. Undefined for the whole board. */
  readonly entry: ViewEntry | undefined
  /** The board's views, which the save box looks a name up in. */
  readonly views: readonly ViewEntry[]
  /** The goal picked for the run order and graph of a view with none of its own. */
  readonly goal: string | null
  readonly onGoal: (goal: string | null) => void
  readonly filters: TasksState['filters']
  readonly onFilters: TasksState['setFilters']
  readonly onSave: TasksState['saveView']
  readonly data: TasksData
  /** Reads the board again: a column's Retry (ts-0309-ga). */
  readonly onRetry?: () => void
  /** The lens an agent made, which is drawn in place of the columns, or null. */
  readonly lens: Lens | null
  readonly selectedIds: ReadonlySet<string>
  readonly onSelectGroup: (ids: readonly string[], on: boolean) => void
  readonly groupBy: string | null
  /** What the person picked in the Columns menu, or null when they have not; the view says the rest. */
  readonly columns: ColumnsChoice | null
  readonly onColumns?: (choice: ColumnsChoice) => void
  readonly sort: CardSort | null
  readonly flashed: ReadonlySet<string>
  readonly updatedAt: number | null
  readonly store?: FoldStore | null
  readonly notices?: ReactNode
  readonly describe?: ReactNode
  readonly onShowQueue?: () => void
  readonly onLaunchTask?: (task: { readonly key: string; readonly title: string; readonly status: string }) => void
  /** Plan… on a task, a proposal or an epic (ts-0433-fz): the Planning tab opens its session. */
  readonly onPlan?: (target: PlanTarget) => void
  readonly onDiscuss?: (line: string) => void
  readonly onOpenDesk?: () => void
  /** Told what the page shows, for the Desk (ts-0498-hb). */
  readonly onScreen?: (screen: TasksScreen | null) => void
  readonly focus?: FocusState
  readonly onFocusChange?: (next: FocusState) => void
  readonly includeContext?: boolean
  readonly onToggleContext?: (next: boolean) => void
  readonly openTaskRequest?: { readonly key: string; readonly n: number } | null
  readonly onOpenTaskRequestTaken?: () => void
  readonly openFiltersRequest?: number | null
  readonly onOpenFiltersRequestTaken?: () => void
}

function Board(props: BoardProps) {
  const { owner, boardId, board, view, entry, goal, onGoal, data, groupBy, sort, flashed, updatedAt, store, notices } =
    props
  const { describe, onShowQueue, onLaunchTask, onPlan, onDiscuss, onOpenDesk, onScreen, focus, onFocusChange, includeContext, onToggleContext, openTaskRequest, onOpenTaskRequestTaken, openFiltersRequest, onOpenFiltersRequestTaken, onRetry } = props
  const { lens, selectedIds, onSelectGroup, columns, onColumns } = props
  const { views, filters, onFilters, onSave } = props
  const kept = useKeptStore(store)
  // The folds are read each time, so a change to them is seen with no state of their own to keep in step.
  const [, remember] = useState(0)
  const folds = readFolds(kept, boardId, view)
  const layout = layoutOf(kept, boardId, view, entry)
  const ownGoal = entry?.view.closure?.goal ?? null
  const goals = goalsOf(data)
  // The epic that is picked: a collection the board lists. It is the goal of the run order and graph, and its cards are
  // lit. It stays picked while a task of it is open in the drawer, and goes with Clear or another pick.
  const [picked, setPicked] = useState<string | null>(null)
  const pickedEpic = data.collections.find((each) => each.id === picked) ?? null
  // The drawer shows the picked epic, or the task that was selected; opening a task leaves the epic picked.
  const [epicOpen, setEpicOpen] = useState(false)
  const epicShown = epicOpen && pickedEpic !== null
  // A view with no goal of its own is walked toward a collection: the epic picked, else the goal picked in the goal
  // bar, else the first collection that has open tasks.
  const walking = layout !== 'board' && ownGoal === null
  const goalIds = goals.map((each) => each.id).join('\n')
  const isGoal = (id: string | null) => id !== null && goals.some((each) => each.id === id)
  const walkGoal = isGoal(picked) ? picked : isGoal(goal) ? goal : null
  const fallback = goals[0]?.id ?? null
  const wanted = walkGoal ?? fallback
  useEffect(() => {
    if (walking && goal !== wanted) onGoal(wanted)
    // The goals are compared by what they name, since they are made again at each draw.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [walking, goal, wanted, goalIds])
  // Choosing a goal in the goal bar picks that epic.
  const chooseGoal = (next: string) => {
    setPicked(next)
    onGoal(next)
  }
  const report = ownGoal === null ? data.walked : data.report
  const [selected, setSelected] = useState<string | null>(null)
  const [multiSelected, setMultiSelected] = useState<ReadonlySet<string>>(() => new Set())
  const [anchorKey, setAnchorKey] = useState<string | null>(null)
  const [groupOpen, setGroupOpen] = useState(false)
  const [openFiltersSignal, setOpenFiltersSignal] = useState(0)
  // The path back through the drawer (ts-0284-xk): only the drawer's own links add to it; anything else ends it.
  const [trail, setTrail] = useState<Trail>(NO_TRAIL)
  const [wantHeading, setWantHeading] = useState(false)
  const show = (target: Target) => {
    if (target.kind === 'epic') {
      setPicked(target.id)
      setEpicOpen(true)
      setSelected(null)
    } else {
      setSelected(target.id)
      setEpicOpen(false)
    }
  }
  // A card, the Queue or a search opens a task: the path starts again.
  const select = (id: string | null) => {
    setTrail(NO_TRAIL)
    setSelected(id)
    if (id !== null) setEpicOpen(false)
  }
  const shownData = useMemo(() => {
    if (focus === undefined || focus.entries.length === 0) return data
    const allowed = new Set(focus.entries.map((e) => e.key))
    return { ...data, tasks: data.tasks.filter((task) => allowed.has(task.key)) }
  }, [data, focus])
  const { lanes, extra } = lanesOf(shownData, groupBy, sort)
  const lensBoard = useMemo(() => (lens === null ? null : lensBoardOf(lens, shownData)), [lens, shownData])
  const lines = reportLines(data.report)
  const count = shownData.tasks.length
  // The drawer's task is on the board, or else one a link in the drawer named that the view leaves out.
  const everyTask = data.corpus.length > 0 ? data.corpus : data.tasks
  const chosen =
    selected === null
      ? null
      : (data.tasks.find((task) => cardIdOf(task) === selected) ??
        everyTask.find((task) => cardIdOf(task) === selected) ??
        null)
  const screenTasks = JSON.stringify(shownData.tasks.map((t) => t.key))
  const shownKey = chosen?.key ?? null
  useEffect(() => {
    onScreen?.({ board: boardId, view, tasks: JSON.parse(screenTasks), openTask: shownKey })
    // A board that is no longer drawn, as when it turns empty, is not on screen.
    return () => onScreen?.(null)
  }, [onScreen, boardId, view, screenTasks, shownKey])
  // What the drawer shows now: the epic picked, else the task selected. A target that left the board is still shown.
  const gone = epicOpen && picked !== null && pickedEpic === null
  const here: Target | null =
    epicOpen && picked !== null
      ? { kind: 'epic', id: picked }
      : selected !== null
        ? { kind: 'task', id: selected }
        : null
  const taskOf = (id: string) =>
    data.tasks.find((each) => cardIdOf(each) === id) ?? everyTask.find((each) => cardIdOf(each) === id)
  const infoOf = (target: Target): CrumbInfo => {
    if (target.kind === 'epic') {
      const epic = data.collections.find((each) => each.id === target.id)
      return { short: tailOf(target.id), title: epic?.title ?? tailOf(target.id), gone: epic === undefined }
    }
    const task = taskOf(target.id)
    if (task !== undefined) return { short: shortIdOf(task, data.sources), title: task.title, gone: false }
    const short = shortIdOfKey(target.id.slice(0, target.id.indexOf('|')), data.sources)
    return { short, title: short, gone: true }
  }
  const path = trail.path.map(infoOf)
  const backIndex = path.findLastIndex((each) => !each.gone)
  const hereInfo = here === null ? null : infoOf(here)
  // Every link in the drawer that opens another task comes here, and so adds the one it leaves to the path.
  const openTask = (key: string) => {
    const task = data.tasks.find((each) => each.key === key) ?? everyTask.find((each) => each.key === key)
    if (task === undefined) return
    const next: Target = { kind: 'task', id: cardIdOf(task) }
    setTrail(openOnTrail(trail, here, next))
    show(next)
  }
  const goTo = (index: number) => {
    const step = crumbOf(trail, index)
    if (step === null) return
    setTrail(step.trail)
    show(step.target)
    setWantHeading(true)
  }
  const goBack = () => {
    if (backIndex >= 0) goTo(backIndex)
  }
  // Opening the Filters pill requested from outside the page (command palette `filter-search`).
  const takenFiltersReq = useRef<number | null>(null)
  useEffect(() => {
    if (openFiltersRequest == null || takenFiltersReq.current === openFiltersRequest) return
    takenFiltersReq.current = openFiltersRequest
    onOpenFiltersRequestTaken?.()
    setOpenFiltersSignal((n) => n + 1)
  }, [openFiltersRequest, onOpenFiltersRequestTaken])
  // Opening a task requested from the command palette starts a fresh drawer trail.
  const takenTaskReq = useRef<number | null>(null)
  useEffect(() => {
    if (openTaskRequest == null || takenTaskReq.current === openTaskRequest.n) return
    const target =
      data.tasks.find((each) => each.key === openTaskRequest.key) ??
      everyTask.find((each) => each.key === openTaskRequest.key)
    takenTaskReq.current = openTaskRequest.n
    onOpenTaskRequestTaken?.()
    if (target !== undefined) select(cardIdOf(target))
  })
  // After a crumb or back the focus is on the drawer's heading, which the button that was clicked may have left.
  useEffect(() => {
    if (!wantHeading) return
    document.querySelector<HTMLElement>('[data-drawer-heading]')?.focus()
    setWantHeading(false)
  }, [wantHeading, selected, picked, epicOpen])
  // Command-[ (Ctrl+[ off macOS) goes one back while the drawer is open and has an earlier target on the board.
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.defaultPrevented || actionForKey(event.key, 'drawer', hasModifier(event)) !== 'drawer-back') return
      if (backIndex < 0 || document.querySelector('dialog[open]') !== null) return
      event.preventDefault()
      goTo(backIndex)
    }
    document.addEventListener('keydown', onKey)
    return () => document.removeEventListener('keydown', onKey)
  })
  // Closing hands the focus back to the card, as the drawer's own button would otherwise lose it.
  const closeDrawer = () => {
    if (epicOpen) {
      setTrail(NO_TRAIL)
      setEpicOpen(false)
      if (gone) setPicked(null)
      return
    }
    // A card a second label draws twice has two of them: the first, which is the home when it is the first column.
    const cards = [...document.querySelectorAll<HTMLElement>('[data-card]')]
    cards.find((card) => card.dataset.card === selected)?.focus()
    select(null)
  }
  // A click on a card picks the epic and opens it in the drawer; a second click ends the pick.
  const pick = (id: string) => {
    if (picked === id) {
      clearPick()
      return
    }
    setTrail(NO_TRAIL)
    setPicked(id)
    setEpicOpen(true)
    setSelected(null)
  }
  const clearPick = () => {
    setTrail(NO_TRAIL)
    setPicked(null)
    setEpicOpen(false)
  }
  const [layoutMoved, setLayoutMoved] = useState(false)
  const layoutKey = lens !== null ? 'lens' : layout
  const initialLayout = useRef(layoutKey)
  useEffect(() => {
    if (layoutKey !== initialLayout.current) setLayoutMoved(true)
  }, [layoutKey])
  const choose = (next: LayoutKind) => {
    setLayoutMoved(true)
    writeLayout(kept, boardId, view, next)
    remember((count) => count + 1)
  }
  const flip = (column: Column) => {
    toggleFold(kept, boardId, view, column)
    remember((count) => count + 1)
  }
  const cards = useMemo(() => epicsOf(data), [data])
  const selectableTasks = useMemo<readonly SelectableTask[]>(
    () =>
      everyTask.map((task) => ({
        key: task.key,
        title: task.title,
        category: task.state.category,
        blockedBy: task.links
          .filter((link) => link.type === 'blocked-by')
          .map((link) => link.to),
      })),
    [everyTask],
  )
  const orderedKeys = useMemo(
    () => lanes.flatMap((lane) => lane.cards.map((card) => card.key)),
    [lanes],
  )
  const onMultiSelect = (key: string, shift: boolean) => {
    setMultiSelected((prev) =>
      shift ? rangeSelection(orderedKeys, prev, anchorKey, key) : toggleSelection(prev, key),
    )
    setAnchorKey(key)
  }
  useEffect(() => {
    if (multiSelected.size === 0 && !groupOpen) return
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key === 'Escape' && !groupOpen) setMultiSelected(new Set())
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [multiSelected.size, groupOpen])
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key !== '/' || event.metaKey || event.ctrlKey || event.altKey) return
      if (isTyping(event.target as HTMLElement | null)) return
      event.preventDefault()
      setOpenFiltersSignal((n) => n + 1)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])
  const activeFilterCount = filterCount(filters)
  const activeFilterWords = useMemo(() => summaryOf(filters, data.collections), [filters, data.collections])
  const lit = useMemo(() => litIds(data, pickedEpic?.id ?? null), [data, pickedEpic])
  const walkSteps = stepsOf(report, data)
  const onBoard = layout === 'board'
  const onLit = onBoard ? boardLit(lanes, folds, lit) : null
  const litWords =
    pickedEpic === null
      ? ''
      : onLit !== null
        ? boardWords(onLit, outsideView(data, pickedEpic.id))
        : report === null
          ? ''
          : walkWords(walkSteps, pickedEpic.id)
  const crumbs =
    hereInfo === null ? null : (
      <Crumbs
        trail={trail}
        path={path}
        here={hereInfo.short}
        backTo={backIndex < 0 ? null : backIndex}
        onCrumb={goTo}
        onUnfold={() => setTrail(unfold(trail))}
      />
    )
  return (
    <section aria-label="Tasks" className="flex flex-col gap-3">
      {notices}
      {lines.length === 0 ? null : (
        <Callout tone="warning" role="status" aria-label="About this view" className="px-3.5 py-2.5">
          {lines.map((line) => (
            <p key={line}>{line}</p>
          ))}
        </Callout>
      )}
      <div className="sticky top-[var(--header-h,0px)] z-20 flex flex-wrap items-center gap-2 bg-background py-1">
        <FilterEpicsPills
          filterCount={activeFilterCount}
          epicCount={pickedEpic === null ? 0 : 1}
          hasEpics={cards.length > 0 && lens === null}
          openFiltersSignal={openFiltersSignal}
          filtersPanel={
            <FilterBar
              boardId={boardId}
              data={data}
              entry={entry}
              views={views}
              filters={filters}
              onFilters={onFilters}
              onSave={onSave}
              columns={columns}
              store={kept}
              describe={describe}
            />
          }
          epicsPanel={
            <EpicStrip
              key={view ?? ''}
              boardId={boardId}
              view={view}
              cards={cards}
              picked={pickedEpic?.id ?? null}
              drawerOpen={epicShown}
              onPick={pick}
              filters={filters}
              onFilters={onFilters}
              store={kept}
            />
          }
        />
        {onOpenDesk === undefined ? null : (
          <DeskPill
            contextInput={{
              page: 'tasks',
              boardId,
              viewName: view,
              visibleTaskKeys: shownData.tasks.map((t) => t.key),
              openTaskKey: chosen?.key ?? null,
            }}
            includeContext={includeContext}
            onToggleContext={onToggleContext}
            onOpenDesk={onOpenDesk}
          />
        )}
        {focus === undefined || onFocusChange === undefined ? null : (
          <FocusChips
            focus={focus}
            candidates={data.tasks.filter((task) => !focus.entries.some((e) => e.key === task.key))}
            onAdd={(entry) => onFocusChange(addFocusTask(focus, entry))}
            onRemove={(key) => onFocusChange(removeFocusTask(focus, key))}
            onClear={() => onFocusChange(clearFocus(focus))}
            onUndo={() => onFocusChange(undoFocus(focus))}
          />
        )}
        <h1 className="text-xl font-semibold">{view === null ? ALL_TASKS : headingOf(view, filters)}</h1>
        <span className="text-muted-foreground">
          {`${countOf(count, 'task')}${extra > 0 ? ` · ${countWords(extra)} shown twice` : ''}`}
        </span>
        {activeFilterWords.map((word) => (
          <Badge key={word} variant="outline" className="text-xs">
            {word}
          </Badge>
        ))}
        {activeFilterCount > 0 ? (
          <Button type="button" variant="ghost" size="sm" onClick={() => onFilters(NO_FILTERS)}>
            Clear filters
          </Button>
        ) : null}
        {updatedAt === null ? null : <LiveStamp updatedAt={updatedAt} />}
        <div className="ml-auto flex items-center gap-2">
          {lens === null ? <LayoutSwitch layout={layout} onChoose={choose} /> : null}
          {lens === null && layout === 'board' ? (
            <ColumnsMenu data={data} groupBy={groupBy} onPick={onColumns ?? noColumns} />
          ) : null}
        </div>
      </div>
      {pickedEpic === null || lens !== null ? null : (
        <LitLine
          title={pickedEpic.title}
          words={litWords}
          drawerOpen={epicShown}
          onOpen={() => {
            setTrail(NO_TRAIL)
            setEpicOpen(true)
            setSelected(null)
          }}
          onClear={clearPick}
        />
      )}
      <div className="flex items-start gap-3">
        <div key={layoutKey} className={cn(layoutMoved && 'layout-in', 'flex min-w-0 flex-1 items-start gap-3')}>
          {lens !== null && lensBoard !== null ? (
            <LensBoard
              lens={lens}
              board={lensBoard}
              selectedIds={selectedIds}
              selected={selected}
              flashed={flashed}
              onSelect={select}
              onSelectGroup={onSelectGroup}
            />
          ) : layout === 'board' ? (
            <Columns
              scopeKey={`${boardId}|${view ?? ''}|${groupBy ?? ''}`}
              lanes={lanes}
              stateOf={(lane) => columnStateOf(lane, data)}
              updatedAt={updatedAt}
              onRetry={onRetry ?? noRetry}
              folds={folds}
              selected={selected}
              flashed={flashed}
              lit={lit}
              litShut={onLit?.byFolded ?? NO_LIT}
              multiSelected={multiSelected}
              onMultiSelect={onMultiSelect}
              onSelect={select}
              onFlip={flip}
            />
          ) : (
            <WalkView
              layout={layout}
              data={shownData}
              steps={stepsOf(report, shownData)}
              cycle={report?.cycle ?? []}
              own={ownGoal === null ? null : goalTitle(data, ownGoal)}
              goals={goals}
              goal={walkGoal}
              lit={lit}
              onGoal={chooseGoal}
              problem={ownGoal === null ? data.walkProblem : null}
              read={report !== null}
              selected={selected}
              onSelect={select}
            />
          )}
        </div>
        {gone && here !== null ? (
          <GoneDrawer kind="epic" short={hereInfo!.short} store={store} onClose={closeDrawer} crumbs={crumbs} />
        ) : pickedEpic !== null && epicOpen ? (
          <EpicDrawer
            owner={owner}
            boardId={boardId}
            collection={pickedEpic}
            onPlan={onPlan}
            data={data}
            stamp={updatedAt}
            store={store}
            onOpenTask={openTask}
            onLayout={choose}
            onClose={closeDrawer}
            crumbs={crumbs}
          />
        ) : chosen === null ? (
          selected === null ? null : (
            <GoneDrawer kind="task" short={hereInfo!.short} store={store} onClose={closeDrawer} crumbs={crumbs} />
          )
        ) : (
          <Drawer
            owner={owner}
            boardId={boardId}
            shown={chosen}
            data={data}
            board={board}
            stamp={updatedAt}
            store={store}
            onShowQueue={onShowQueue}
            onLaunch={onLaunchTask}
            onPlan={onPlan}
            onDiscuss={onDiscuss}
            onOpenTask={openTask}
            onClose={closeDrawer}
            crumbs={crumbs}
          />
        )}
      </div>
      <GroupBuildBar
        count={multiSelected.size}
        onBuild={() => setGroupOpen(true)}
        onClear={() => setMultiSelected(new Set())}
      />
      {groupOpen ? (
        <GroupBuildDialog
          owner={owner}
          boardId={boardId}
          selectedKeys={multiSelected}
          allTasks={selectableTasks}
          onAddBlocker={(key) => setMultiSelected((prev) => new Set([...prev, key]))}
          onStarted={() => {
            setGroupOpen(false)
            setMultiSelected(new Set())
          }}
          onClosed={() => setGroupOpen(false)}
        />
      ) : null}
    </section>
  )
}

/** How often the stamp's words are looked at again. */
const STAMP_TICK_MS = 5000

/** The Live stamp (note 14): the board follows the files, and when it last changed. It is a status, not an alert. */
function LiveStamp({ updatedAt }: { updatedAt: number }) {
  const [, tick] = useState(0)
  useEffect(() => {
    const timer = setInterval(() => tick((count) => count + 1), STAMP_TICK_MS)
    return () => clearInterval(timer)
  }, [])
  return (
    <span
      className="inline-flex items-center gap-1.5 text-sm text-muted-foreground"
      title="The board follows the files as they change"
    >
      <span aria-hidden="true" className="text-done motion-safe:animate-pulse">
        ●
      </span>
      {`Live · updated ${agoWords(updatedAt, Date.now())}`}
    </span>
  )
}

interface ColumnsProps {
  readonly scopeKey: string
  readonly lanes: readonly Lane[]
  /** Which of the four list states each column is in (ts-0309-ga). */
  readonly stateOf: (lane: Lane) => ColumnListState
  /** When the board was last read, which a column that could not be read marks its cards with. */
  readonly updatedAt: number | null
  readonly onRetry: () => void
  readonly folds: ReturnType<typeof readFolds>
  readonly selected: string | null
  readonly flashed: ReadonlySet<string>
  /** The ids of the cards of the picked epic, which are lit. */
  readonly lit: ReadonlySet<string>
  /** How many lit cards each folded column holds, by its key. */
  readonly litShut: ReadonlyMap<string, number>
  readonly multiSelected: ReadonlySet<string>
  readonly onMultiSelect: (key: string, shift: boolean) => void
  readonly onSelect: (id: string) => void
  readonly onFlip: (column: Column) => void
}

function Columns({
  scopeKey,
  lanes,
  stateOf,
  updatedAt,
  onRetry,
  folds,
  selected,
  flashed,
  lit,
  litShut,
  multiSelected,
  onMultiSelect,
  onSelect,
  onFlip,
}: ColumnsProps) {
  const columnsRef = useRef<HTMLDivElement>(null)
  const [foldedKey, setFoldedKey] = useState<string | null>(null)
  const motionScope = `${scopeKey}|${[...folds.open].sort().join(',')}|${[...folds.shut].sort().join(',')}`
  useCardMotion(columnsRef, motionScope, lanes)
  const flipColumn = (column: Column) => {
    setFoldedKey(column.key)
    onFlip(column)
  }
  /** Arrow keys between cards, and Enter on one, are the Tasks page's named actions (`../frame/actions.ts`). */
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return
    const card = (event.target as HTMLElement).closest<HTMLElement>('[data-card]')
    const action = actionForKey(event.key, 'tasks')
    if (card === null || action === null) return
    event.preventDefault()
    if (action === 'card-open') {
      onSelect(card.dataset.card!)
      return
    }
    const columns = [...event.currentTarget.querySelectorAll<HTMLElement>('[data-column]')]
    const cards = columns.map((column) => [...column.querySelectorAll<HTMLElement>('[data-card]')])
    const column = columns.findIndex((each) => each.contains(card))
    const row = cards[column]?.indexOf(card) ?? 0
    const to = neighbour(
      cards.map((each) => each.length),
      { column, row },
      ARROWS[action]!,
    )
    cards[to.column]?.[to.row]?.focus()
  }
  return (
    // The keys are heard on the board as a whole, from the card that has the focus.
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions
    <div
      ref={columnsRef}
      aria-label="Columns"
      data-board-columns="true"
      className="flex min-w-0 flex-1 items-start gap-3 overflow-x-auto pb-2"
      onKeyDown={onKeyDown}
    >
      {lanes.map((lane) =>
        isShut(lane.column, folds) ? (
          <ShutColumn
            key={lane.column.key}
            lane={lane}
            lit={litShut.get(lane.column.key) ?? 0}
            ease={foldedKey === lane.column.key}
            onOpen={() => flipColumn(lane.column)}
          />
        ) : (
          <OpenColumn
            key={lane.column.key}
            lane={lane}
            state={stateOf(lane)}
            updatedAt={updatedAt}
            onRetry={onRetry}
            selected={selected}
            flashed={flashed}
            lit={lit}
            multiSelected={multiSelected}
            onMultiSelect={onMultiSelect}
            onSelect={onSelect}
            ease={foldedKey === lane.column.key}
            onFold={() => flipColumn(lane.column)}
          />
        ),
      )}
    </div>
  )
}

function ShutColumn({ lane, lit, ease, onOpen }: { lane: Lane; lit: number; ease: boolean; onOpen: () => void }) {
  const { column, cards } = lane
  return (
    <button
      type="button"
      data-column
      title={`Show ${column.label}`}
      aria-expanded={false}
      onClick={onOpen}
      className={cn(
        'flex w-[52px] shrink-0 cursor-pointer flex-col items-center rounded-lg border bg-muted px-1 py-2.5',
        ease && 'fold-in',
      )}
    >
      <span className="flex rotate-180 items-center gap-2 font-semibold whitespace-nowrap [writing-mode:vertical-rl]">
        <span className={cn('size-2 rounded-full', columnDot(column))} />
        {column.label}
        <span className="font-normal text-muted-foreground">{countWords(cards.length)}</span>
        {lit === 0 ? null : <span className="font-semibold text-primary">{`${lit} lit`}</span>}
      </span>
    </button>
  )
}

interface OpenColumnProps {
  readonly lane: Lane
  readonly state: ColumnListState
  readonly updatedAt: number | null
  readonly onRetry: () => void
  readonly selected: string | null
  readonly flashed: ReadonlySet<string>
  readonly lit: ReadonlySet<string>
  readonly multiSelected: ReadonlySet<string>
  readonly onMultiSelect: (key: string, shift: boolean) => void
  readonly onSelect: (id: string) => void
  readonly ease: boolean
  readonly onFold: () => void
}

/** What the Not mapped chip means (ts-0300-rw; mock note 108). */
const NOT_MAPPED_TITLE = 'board.yaml does not list this Status option, so its cards count as backlog'

function OpenColumn({
  lane,
  state,
  updatedAt,
  onRetry,
  selected,
  flashed,
  lit,
  multiSelected,
  onMultiSelect,
  onSelect,
  ease,
  onFold,
}: OpenColumnProps) {
  const { column, cards } = lane
  const sub = state.kind === 'read' ? column.sub : COLUMN_SUB[state.kind]
  const count = columnCount(state, cards.length) ?? countWords(cards.length)
  const rows = cards.map((card) => (
    <CardButton
      key={card.slot}
      card={card}
      selected={card.id === selected}
      flash={flashed.has(card.id)}
      lit={lit.has(card.id)}
      multiSelected={multiSelected.has(card.key)}
      onMultiSelect={onMultiSelect}
      onSelect={onSelect}
    />
  ))
  return (
    <section
      data-column
      aria-label={column.label}
      className={cn(
        'flex w-[280px] shrink-0 flex-col gap-2 rounded-lg border p-2.5',
        ease && 'fold-in',
        column.category === 'review' ? 'bg-review-column' : 'bg-muted',
      )}
    >
      <div className={cn('flex items-start gap-2 px-1 pb-1', column.unmapped === true && 'border-b border-dashed')}>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-1.5 font-semibold">
            <span className={cn('size-2 rounded-full', columnDot(column))} />
            {column.label}
            {column.unmapped === true ? (
              <Badge variant="outline" title={NOT_MAPPED_TITLE}>
                Not mapped
              </Badge>
            ) : null}
          </div>
          <div className="text-xs text-muted-foreground">{sub}</div>
        </div>
        <span className="text-sm font-medium text-muted-foreground">{count}</span>
        <Button variant="ghost" size="sm" title="Fold this column" aria-label={`Fold ${column.label}`} onClick={onFold}>
          –
        </Button>
      </div>
      {state.kind === 'read' ? (
        rows
      ) : state.kind === 'loading' ? (
        <ListState kind="loading" label={COLUMN_WORDS.loading(column.label)} />
      ) : state.kind === 'empty' ? (
        <ListState kind="empty" title={COLUMN_WORDS.empty} hint={state.hint} />
      ) : (
        <ListState
          kind="error"
          title={COLUMN_WORDS.error(state.source)}
          reason={COLUMN_WORDS.errorWhy}
          onRetry={onRetry}
          asOf={cards.length === 0 ? null : updatedAt}
        >
          {cards.length === 0 ? null : rows}
        </ListState>
      )}
    </section>
  )
}
