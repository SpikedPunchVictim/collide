import { ListState } from './components/list-state.tsx'
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { SourceDecl } from './tasks/types.ts'
import { Button } from '@/components/ui/button'
import { AskButton } from './ask/AskButton.tsx'
import { AskChipSlot } from './ask/AskChipSlot.tsx'
import { DescribeBox } from './ask/DescribeBox.tsx'
import { useAsk } from './ask/useAsk.ts'
import { DefaultsBanner, ResetNotice, ResetWindow } from './defaults/DefaultsBanner.tsx'
import {
  StateStoreProvider,
  clearStoredState,
  defaultsFromHash,
  hashForNormalStart,
  hashWithoutReset,
  resetFolderFromHash,
  useKeptStore,
} from './defaults/mode.ts'
import { followAppearance } from './lib/appearance.ts'
import { EmptyBoard } from './firstrun/EmptyBoard.tsx'
import { TasksPage } from './tasks/TasksPage.tsx'
import type { TasksScreen } from './tasks/TasksPage.tsx'
import { memoryStore } from './tasks/folds.ts'
import { githubSignedOutQuietly } from './tasks/model.ts'
import { EcosystemBanner } from './settings/EcosystemCaches.tsx'
import { FirstRunPage } from './firstrun/FirstRunPage.tsx'
import { RulingOffers } from './runs/ruling-offer.tsx'
import { FolderPresets } from './firstrun/StackPresetsBanner.tsx'
import { GitInitWindow } from './firstrun/GitInitWindow.tsx'
import type { Check } from './firstrun/model.ts'
import { makeScratch } from './firstrun/scratch.ts'
import { ShareBanner, ShareWindow, shareNotice } from './firstrun/Share.tsx'
import { TrustBanner, TrustWindow } from './firstrun/TrustWindow.tsx'
import { useTrust } from './firstrun/useTrust.ts'
import { tasksScopeOf, useTasks } from './tasks/useTasks.ts'
import { useSnapshots } from './tasks/useSnapshots.ts'
import { ALL_TASKS, ViewPicker } from './tasks/ViewPicker.tsx'
import { boardName, defaultLine, isMissing, missingReason } from './frame/boards.ts'
import { type ActionName, keyOf, tabOfAction } from './frame/actions.ts'
import { CommandPalette } from './frame/CommandPalette.tsx'
import type { ExtraCommandId, PaletteActionContext, PaletteRun, PaletteTask } from './frame/palette.ts'
import { shortIdOf } from './tasks/model.ts'
import { Frame } from './frame/Frame.tsx'
import { lookAtFolder } from './frame/look.ts'
import { LocateWindow } from './frame/LocateWindow.tsx'
import { MissingBoard } from './frame/MissingBoard.tsx'
import { RemoveBoardWindow } from './frame/RemoveBoardWindow.tsx'
import { TABS, type TabId } from './frame/tabs.ts'
import { shownGuard } from './loop/guard.ts'
import { ExternalLinks } from './markdown/ExternalLinks.tsx'
import { useLoop } from './loop/useLoop.ts'
import { OPEN_ITEM_EVENT, type OwnerClient, createTauriOwner, toOwnerError } from './owner/index.ts'
import { Peek } from './peek/Peek.tsx'
import { LaunchDialog, type LaunchTaskTarget } from './runs/LaunchDialog.tsx'
import { CommsPage } from './comms/CommsPage.tsx'
import { addSavedSession, type SavedCommsSession, writeNote } from './comms/kept.ts'
import type { OptimizeDiscussNote } from './runs/OptimizeDialog.tsx'
import { EventsFeed } from './events/EventsPage.tsx'
import { openPorts, useHostSample } from './frame/host-sample.ts'
import { StatusBar } from './frame/StatusBar.tsx'
import { usePhaseModels } from './frame/usePhaseModels.ts'
import { useUsage } from './frame/useUsage.ts'
import { DeskButton } from './desk/DeskButton.tsx'
import { DeskDock } from './desk/DeskDock.tsx'
import { newestLiveSession } from './comms/sessions.ts'
import { buildScreenContext, describeSharedContext } from './desk/context.ts'
import { resolveDiscussBoard } from './desk/discuss.ts'
import { type FocusState, WHOLE_BOARD, applyDeskFocus } from './desk/focus.ts'
import { useDeskSync } from './desk/useDeskSync.ts'
import { OverviewPage } from './overview/OverviewPage.tsx'
import { runIsOver } from './runs/runFilter.ts'
import { WorkingContext, keepBordersInTime, workingTasks } from './runs/working.ts'
import {
  type DrawerQuestionAnswer,
  NeedsYouContext,
  WaitingQuestionsContext,
  needsYouTasks,
} from './runs/questions.ts'
import type { QueueItem } from './loop/types.ts'
import type { RunFilter } from './runs/runFilter.ts'
import { createUiStore } from './ui/store.ts'
import { phasesOfRuns, waitMsByRunFromUsage } from './ui/tracks.ts'
import { useUiTools } from './ui/useUiTools.ts'
import type { PlanTarget } from './planning/session.ts'
import { SORT_REQUEST } from './planning/sort.ts'
import { PlanningPage } from './planning/PlanningPage.tsx'
import { AddPackWindow } from './settings/AddPackWindow.tsx'
import { resetShellNotificationPrefs } from './settings/NotificationsTab.tsx'
import { SettingsPage, type SettingsTabId } from './settings/SettingsPage.tsx'

// The window is the board's frame (Stage 6a): the top bar and the tabs. One loop serves the Overview and its count,
// so the board chosen in the frame's menu is the board a quick prompt runs on, and nothing about a run resets when the
// tab changes.
const shellOwner = createTauriOwner()
const NO_SOURCES: readonly SourceDecl[] = []

export interface AppProps {
  /** The way to the daemon. The shell's, unless a test gives another. */
  readonly owner?: OwnerClient
  /**
   * Whether the window runs in the shell, which has the system's folder picker. The default asks the page: Tauri puts
   * `__TAURI_INTERNALS__` on `window`. A browser page (the bridge's, the fake owner's) has no picker and keeps the
   * typed path. A test says which.
   */
  readonly shell?: boolean
  /**
   * Whether the window started with defaults (`ts-0215-gt`): the shell reloaded it with `defaults` in the fragment of
   * its address. The default asks the page. In defaults mode the window tells the shell before it asks the daemon
   * anything, reads and writes no stored state, and shows a banner.
   */
  readonly defaults?: boolean
}

const inShell = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
const currentHash = () => (typeof window === 'undefined' ? '' : window.location.hash)
const startedWithDefaults = () => defaultsFromHash(currentHash())

/** Reloads the page with the fragment `hash` and no other change to its address. */
function reloadWith(hash: string) {
  window.history.replaceState(null, '', `${window.location.pathname}${window.location.search}${hash}`)
  window.location.reload()
}

// A link in a task's text asks before it opens, wherever the text is shown, so the window that asks is provided once.
export function App({ owner = shellOwner, shell = inShell(), defaults = startedWithDefaults() }: AppProps) {
  return (
    <ExternalLinks owner={owner}>
      {defaults ? (
        <DefaultsMode owner={owner}>
          <Window owner={owner} shell={shell} defaults />
        </DefaultsMode>
      ) : (
        <Window owner={owner} shell={shell} defaults={false} />
      )}
    </ExternalLinks>
  )
}

/** How often the runs are read again while one goes on: a quiet run is told from a busy one by it. */
const RUNS_REREAD_MS = 30_000

/**
 * Tells the shell the window is in defaults mode before the window asks the daemon for anything, so the shell's
 * connection is made with the flag, and gives the window a store that lives as long as the page. A shell that cannot be
 * told is said, and the window is not shown: it would read the person's files after saying it did not.
 */
function DefaultsMode({ owner, children }: { readonly owner: OwnerClient; readonly children: ReactNode }) {
  const [told, setTold] = useState<true | string | null>(null)
  const store = useMemo(() => memoryStore(), [])
  useEffect(() => {
    let live = true
    owner.rpc('shell.set_defaults', { defaults: true }).then(
      () => live && setTold(true),
      (failure: unknown) => live && setTold(toOwnerError(failure).message),
    )
    return () => {
      live = false
    }
  }, [owner])
  if (told === null) return null
  if (told !== true) {
    return (
      <div className="mx-auto flex max-w-3xl flex-col gap-3 p-4">
        <p role="alert" className="whitespace-pre-wrap text-destructive">
          Could not start with defaults: {told}
        </p>
        <div>
          <Button variant="outline" size="sm" onClick={() => reloadWith(hashForNormalStart(currentHash(), null))}>
            Start with my settings
          </Button>
        </div>
      </div>
    )
  }
  return <StateStoreProvider value={store}>{children}</StateStoreProvider>
}

/** The folder the first-run page is looking at (`ts-0194-qp`): its checks while they are read, and what went wrong. */
interface FirstRun {
  readonly folder: string | null
  readonly checks: readonly Check[] | null
  readonly problem: string | null
  readonly busy: boolean
}

function Window({
  owner,
  shell,
  defaults,
}: {
  readonly owner: OwnerClient
  readonly shell: boolean
  readonly defaults: boolean
}) {
  const kept = useKeptStore(null)
  useEffect(() => followAppearance(kept), [kept])
  const { state, loop } = useLoop(owner, defaults)
  useEffect(() => keepBordersInTime(document), [])
  const going = state.runs.some((run) => !runIsOver(run))
  useEffect(() => {
    if (!going) return
    const timer = setInterval(() => void loop.refreshRuns(), RUNS_REREAD_MS)
    return () => clearInterval(timer)
  }, [going, loop])
  // Each read of the runs gives a new list, so this is as fresh as they are.
  const working = useMemo(
    () => workingTasks(state.boardId, state.runs, state.items, Date.now()),
    [state.boardId, state.runs, state.items],
  )
  const needsYou = useMemo(
    () => needsYouTasks(state.boardId, state.runs, state.items),
    [state.boardId, state.runs, state.items],
  )
  const answerQuestion = useCallback(
    async (item: QueueItem, answer: DrawerQuestionAnswer): Promise<string | null> => {
      switch (answer.type) {
        case 'text':
          return loop.answerText(item.id, answer.text)
        case 'proceed':
          await loop.proceed(item.id)
          break
        case 'dismiss':
          await loop.dismiss(item.id)
          break
        case 'stop':
          await loop.stopItem(item.id)
          break
        case 'raise_cap':
          await loop.raiseCap(item.id, answer.amountUsd)
          break
      }
      const after = loop.getState()
      return after.refusalItem === item.id ? after.refusal : null
    },
    [loop],
  )
  const waitingQuestions = useMemo(
    () => ({
      items: state.items,
      runs: state.runs,
      sending: state.sending,
      answering: state.answering,
      onAnswer: answerQuestion,
    }),
    [state.items, state.runs, state.sending, state.answering, answerQuestion],
  )
  const usage = useUsage(owner, state.runs)
  const waitMsByRun = useMemo(() => waitMsByRunFromUsage(usage), [usage])
  const runPhases = useMemo(() => phasesOfRuns(state.runs), [state.runs])
  const phaseModels = usePhaseModels(owner)
  const board = state.boards.find((each) => each.id === state.boardId)
  const missing = board !== undefined && isMissing(board)
  // A missing board has nothing to read: its page is the missing page, and no view or task is asked for.
  // The UI state an agent's tool calls change, which the Tasks page reads its filter, sort and grouping from.
  const ui = useMemo(() => createUiStore(), [])
  const tasksPage = useTasks(owner, missing ? null : state.boardId, ui)
  const ask = useAsk(owner, missing ? null : state.boardId)
  const boardId = missing ? null : state.boardId
  const snapshots = useSnapshots(owner, boardId, ui, tasksScopeOf(boardId, tasksPage.view))
  useUiTools(owner, ui, {
    ask: ask.controller.lookup,
    answered: ask.controller.answered,
    scope: tasksScopeOf(missing ? null : state.boardId, tasksPage.view),
    board: boardId,
    // The shown tasks stand in for the board until its read says the rest.
    tasks: tasksPage.data === null ? [] : tasksPage.data.corpus.length > 0 ? tasksPage.data.corpus : tasksPage.data.tasks,
    inView: tasksPage.data?.inView ?? [],
    runs: state.runs,
    queueItems: state.items,
    phases: runPhases,
    waitMsByRun,
  })
  // The view Describe what to show is scoped to: the Tasks page's, with the expression it holds of its own.
  const describedView = {
    name: tasksPage.view ?? ALL_TASKS,
    where: tasksPage.views.find((each) => each.view.name === tasksPage.view)?.view.where ?? null,
  }
  const [tab, setTab] = useState<TabId>('tasks')
  const [waitingSignal, setWaitingSignal] = useState(0)
  const host = useHostSample(owner)
  const [shareDeskContext, setShareDeskContext] = useState(true)
  // A focus is of one board: another board shows whole.
  const [focused, setFocused] = useState<{ board: string | null; focus: FocusState }>({
    board: null,
    focus: WHOLE_BOARD,
  })
  const deskFocus = focused.board === boardId ? focused.focus : WHOLE_BOARD
  const setDeskFocus = (focus: FocusState) => setFocused({ board: boardId, focus })
  const [tasksScreen, setTasksScreen] = useState<TasksScreen | null>(null)
  const [dockOpen, setDockOpen] = useState(false)
  const [dockSession, setDockSession] = useState<string>('desk')
  const [commsSession, setCommsSession] = useState<string>('desk')
  const [commsRevision, setCommsRevision] = useState(0)
  const newestLive = useMemo(() => newestLiveSession(state.runs, boardId), [state.runs, boardId])
  const [deskSay, setDeskSay] = useState<{ board: string | null; line: string } | null>(null)
  const pendingDeskSay = deskSay !== null && deskSay.board === boardId ? deskSay.line : null
  const clearDeskSay = useCallback(() => setDeskSay(null), [])
  // Whether the Settings page shows in place of the tab's. It is here, not in `Frame`, so opening a board closes it.
  const [settingsOpen, setSettingsOpen] = useState(false)
  const discuss = useCallback(
    (line: string, targetBoardId?: string | null) => {
      const target = resolveDiscussBoard(state.boards, boardId, targetBoardId)
      if (target === null) return
      if (target !== state.boardId) loop.chooseBoard(target)
      setDeskSay({ board: target, line })
      if (tab === 'comms' && !settingsOpen) {
        setCommsSession('desk')
      } else {
        setDockSession('desk')
        setDockOpen(true)
      }
    },
    [boardId, state.boards, state.boardId, loop, tab, settingsOpen],
  )
  const openOptimizeComms = useCallback(
    (session: SavedCommsSession, note: OptimizeDiscussNote, targetBoardId?: string | null) => {
      const target = resolveDiscussBoard(state.boards, boardId, targetBoardId)
      if (target === null) return
      if (target !== state.boardId) loop.chooseBoard(target)
      addSavedSession(kept, target, session)
      writeNote(kept, session.id, note)
      setCommsRevision((n) => n + 1)
      setCommsSession(session.id)
      setSettingsOpen(false)
      setTab('comms')
    },
    [boardId, state.boards, state.boardId, loop, kept],
  )
  const [runFilter, setRunFilter] = useState<RunFilter>('all')
  // A started run, and "Answer on the Overview" in the drawer: the frame's own action, not a second way there.
  const showOverview = () => setTab(tabOfAction('show-overview') ?? 'overview')
  const [planRequest, setPlanRequest] = useState<PlanTarget | null>(null)
  const plan = (target: PlanTarget) => {
    setPlanRequest(target)
    setTab('planning')
  }
  const showTasks = () => setTab(tabOfAction('show-tasks') ?? 'tasks')
  const [launching, setLaunching] = useState<LaunchTaskTarget | null>(null)
  // The tab something asked Settings to open on (the Ask box's Agents… button). Each request has its own number, so
  // a second one after the person moved to another tab makes a new page. The gear and Back clear it.
  const [settingsRequest, setSettingsRequest] = useState<{
    tab: SettingsTabId
    n: number
    boardId?: string | null
  } | null>(null)
  const openSettings = (open: boolean) => {
    setSettingsRequest(null)
    setSettingsOpen(open)
  }
  const openAgents = () => {
    setSettingsRequest((now) => ({ tab: 'agents', n: (now?.n ?? 0) + 1 }))
    setSettingsOpen(true)
  }
  const openHosts = (targetBoardId?: string | null) => {
    setSettingsRequest((now) => ({
      tab: 'hosts',
      n: (now?.n ?? 0) + 1,
      boardId: targetBoardId ?? state.boardId,
    }))
    setSettingsOpen(true)
  }
  const openDaemonLog = () => {
    setSettingsRequest((now) => ({ tab: 'log', n: (now?.n ?? 0) + 1 }))
    setSettingsOpen(true)
  }
  const [first, setFirst] = useState<FirstRun | null>(null)
  const [paletteOpen, setPaletteOpen] = useState(false)
  const [paletteLastFocus, setPaletteLastFocus] = useState<HTMLElement | null>(null)
  const boardLoaded = tasksPage.data !== null
  const boardEmpty = tasksPage.data !== null && tasksPage.data.corpus.length === 0 && !tasksPage.data.settling
  const [paletteCtx, setPaletteCtx] = useState<PaletteActionContext>({
    tab: 'tasks',
    settingsOpen: false,
    hasBoard: false,
    boardMissing: false,
    firstRunOpen: false,
    boardLoaded: false,
    boardEmpty: false,
    drawerOpen: false,
    drawerCanBack: false,
    drawerHasEdge: false,
    hasCards: false,
    boardLayout: false,
  })
  const [openTaskRequest, setOpenTaskRequest] = useState<{ key: string; n: number } | null>(null)
  const nextRunReq = useRef(0)
  const [openRunRequest, setOpenRunRequest] = useState<{ id: string; n: number } | null>(null)
  const nextItemReq = useRef(0)
  const [openItemRequest, setOpenItemRequest] = useState<{ id: string; n: number } | null>(null)
  const nextFiltersReq = useRef(0)
  const [openFiltersRequest, setOpenFiltersRequest] = useState<number | null>(null)
  const DRAWER_CLOSE_SELECTOR =
    'button[aria-label="Close the task drawer"], button[aria-label="Close the epic drawer"]'
  const isUsableButton = (btn: HTMLButtonElement | null): btn is HTMLButtonElement =>
    btn !== null && !btn.disabled && btn.getAttribute('aria-disabled') !== 'true'
  const openPalette = useCallback(() => {
    if (paletteOpen) return
    const active = document.activeElement instanceof HTMLElement ? document.activeElement : null
    const drawerHeading = document.querySelector<HTMLElement>('[data-drawer-heading]')
    const closeBtn = document.querySelector<HTMLButtonElement>(DRAWER_CLOSE_SELECTOR)
    const backBtn = document.querySelector<HTMLButtonElement>(
      'nav[aria-label="Back through the drawer"] button[aria-label^="Back to "]',
    )
    const edge = document.querySelector<HTMLElement>('[role="separator"][aria-label="Task drawer width"]')
    const boardLayout = document.querySelector('[data-board-columns]') !== null
    const hasCards = document.querySelector('[data-board-columns] [data-card]') !== null
    setPaletteLastFocus(active)
    setPaletteCtx({
      tab,
      settingsOpen,
      hasBoard: board !== undefined,
      boardMissing: missing,
      firstRunOpen: first !== null,
      boardLoaded,
      boardEmpty,
      drawerOpen: isUsableButton(closeBtn) || drawerHeading !== null,
      drawerCanBack: isUsableButton(backBtn),
      drawerHasEdge: edge !== null && edge.getAttribute('aria-disabled') !== 'true',
      hasCards,
      boardLayout,
    })
    setPaletteOpen(true)
  }, [paletteOpen, tab, settingsOpen, board, missing, first, boardLoaded, boardEmpty])
  const paletteTasks = useMemo<readonly PaletteTask[]>(() => {
    const data = tasksPage.data
    if (data === null) return []
    const all = data.corpus.length > 0 ? data.corpus : data.tasks
    return all.map((task) => ({
      key: task.key,
      shortId: shortIdOf(task, data.sources),
      title: task.title,
      status: task.state.status,
    }))
  }, [tasksPage.data])
  const paletteRuns = useMemo<readonly PaletteRun[]>(() => {
    const titles = new Map(paletteTasks.map((t) => [t.key, t.title]))
    return state.runs.map((run) => {
      const taskKey = run.tasks[0]?.key ?? null
      const title = run.tasks[0]?.title ?? (taskKey === null ? null : (titles.get(taskKey) ?? null))
      return {
        id: run.id,
        taskKey,
        title,
        workflow: run.workflow,
        state: run.state.state,
      }
    })
  }, [state.runs, paletteTasks])
  const runPaletteAction = (name: ActionName): boolean => {
    const nextTab = tabOfAction(name)
    if (nextTab !== null) {
      if (name === 'show-waiting' && !settingsOpen && tab === 'overview') setWaitingSignal((n) => n + 1)
      setSettingsOpen(false)
      setTab(nextTab)
      return true
    }
    if (name === 'open-palette') return true
    if (name === 'filter-search') {
      if (board === undefined || missing || first !== null || !boardLoaded || boardEmpty) return false
      setSettingsOpen(false)
      setTab('tasks')
      setOpenFiltersRequest(++nextFiltersReq.current)
      return true
    }
    if (name === 'drawer-close') {
      const closeBtn = document.querySelector<HTMLButtonElement>(DRAWER_CLOSE_SELECTOR)
      if (!isUsableButton(closeBtn)) return false
      setTimeout(() => closeBtn.click(), 0)
      return true
    }
    if (name === 'drawer-back') {
      const backBtn = document.querySelector<HTMLButtonElement>(
        'nav[aria-label="Back through the drawer"] button[aria-label^="Back to "]',
      )
      if (!isUsableButton(backBtn)) return false
      setTimeout(() => backBtn.click(), 0)
      return true
    }
    if (name === 'drawer-wider' || name === 'drawer-narrower') {
      const edge = document.querySelector<HTMLElement>('[role="separator"][aria-label="Task drawer width"]')
      if (edge === null || edge.getAttribute('aria-disabled') === 'true') return false
      setTimeout(() => {
        edge.focus()
        edge.dispatchEvent(new KeyboardEvent('keydown', { key: keyOf(name), bubbles: true, cancelable: true }))
      }, 0)
      return true
    }
    // Card navigation actions on the Tasks Board columns layout.
    if (settingsOpen || tab !== 'tasks') return false
    const targetCard =
      paletteLastFocus?.closest<HTMLElement>('[data-board-columns] [data-card]') ??
      document.querySelector<HTMLElement>('[data-board-columns] [data-card]')
    if (targetCard === null) return false
    setTimeout(() => {
      targetCard.focus()
      targetCard.dispatchEvent(new KeyboardEvent('keydown', { key: keyOf(name), bubbles: true, cancelable: true }))
    }, 0)
    return true
  }
  const onPaletteCommand = (command: ExtraCommandId) => {
    if (command === 'open-settings') openSettings(true)
    else if (command === 'show-daemon-log') openDaemonLog()
  }
  const onPaletteOpenTask = (key: string) => {
    if (board === undefined || missing || first !== null) return
    setSettingsOpen(false)
    setTab('tasks')
    setOpenTaskRequest((now) => ({ key, n: (now?.n ?? 0) + 1 }))
  }
  const onPaletteOpenRun = useCallback((runId: string) => {
    setSettingsOpen(false)
    setRunFilter('all')
    setOpenItemRequest(null)
    setOpenRunRequest({ id: runId, n: ++nextRunReq.current })
    setTab(tabOfAction('show-overview') ?? 'overview')
  }, [])
  const onOpenItem = useCallback((itemId: string) => {
    setSettingsOpen(false)
    setRunFilter('all')
    setOpenRunRequest(null)
    setOpenItemRequest({ id: itemId, n: ++nextItemReq.current })
    setTab(tabOfAction('show-overview') ?? 'overview')
  }, [])
  // Agent `open` tool calls targeting Tracks or Queue navigate to Overview and open the requested run or item.
  const seenOpenChip = useRef<string | null>(null)
  useEffect(() => {
    const sync = () => {
      const chip = ui.get().chips.at(-1)
      if (chip === undefined || chip.undone || chip.tool !== 'open' || chip.id === seenOpenChip.current) return
      const { surface, selection } = ui.get().screen
      if (surface !== 'tracks' && surface !== 'queue') return
      seenOpenChip.current = chip.id
      const hasId = chip.statement.startsWith(`open: ${surface}, `)
      if (hasId && surface === 'tracks' && selection.tracks !== null) onPaletteOpenRun(selection.tracks)
      else if (hasId && surface === 'queue' && selection.queue !== null) onOpenItem(selection.queue)
      else {
        setSettingsOpen(false)
        setTab(tabOfAction('show-overview') ?? 'overview')
      }
    }
    sync()
    return ui.subscribe(sync)
  }, [ui, onPaletteOpenRun, onOpenItem])
  // Tray icon reopen support (ts-0415-he): handle hash params when reopening a destroyed window, and live
  // `shell.open_item` events when the main window is already open.
  useEffect(() => {
    const applyTarget = (item: string | null | undefined, run: string | null | undefined) => {
      if (run != null && run !== '') {
        onPaletteOpenRun(run)
      } else if (item != null && item !== '') {
        onOpenItem(item)
      }
    }
    const keys = new URLSearchParams(currentHash().replace(/^#/, ''))
    const hashItem = keys.get('open_item')
    const hashRun = keys.get('open_run')
    if (hashItem !== null || hashRun !== null) {
      applyTarget(hashItem, hashRun)
      keys.delete('open_item')
      keys.delete('open_run')
      const rest = keys.toString()
      window.history.replaceState(
        null,
        '',
        `${window.location.pathname}${window.location.search}${rest === '' ? '' : `#${rest}`}`,
      )
    }
    let active = true
    let unsubscribe: (() => void) | null = null
    void owner.subscribe((event) => {
      if (event.method === OPEN_ITEM_EVENT) {
        applyTarget(event.params.item, event.params.run)
      }
    }).then((fn) => {
      if (active) unsubscribe = fn
      else fn()
    })
    return () => {
      active = false
      unsubscribe?.()
    }
  }, [owner, onPaletteOpenRun, onOpenItem])
  const [locating, setLocating] = useState(false)
  const [removing, setRemoving] = useState(false)
  const pickFolder = shell ? async () => (await owner.rpc('shell.pick_folder')).path : null
  const [makingRepo, setMakingRepo] = useState(false)
  const [sharing, setSharing] = useState(false)
  const [addingPack, setAddingPack] = useState(false)
  const [resetting, setResetting] = useState(false)
  const [leaveProblem, setLeaveProblem] = useState<string | null>(null)
  // The folder a Reset moved the files to, which the fragment of this start names until the person dismisses it.
  const [resetFolder, setResetFolder] = useState(() => resetFolderFromHash(currentHash()))
  // The boards whose `.collide/` this window wrote and the person has not committed yet.
  const [written, setWritten] = useState<readonly string[]>([])
  const trust = useTrust(
    owner,
    missing ? undefined : board,
    useCallback(() => {
      void loop.refreshBoards()
      tasksPage.reload()
    }, [loop, tasksPage.reload]),
  )
  // A folder opened from the menu, and a folder typed or chosen on the page, are looked at before they are opened.
  const look = (path: string) =>
    lookAtFolder(owner, path, {
      begin: (folder) => {
        setTab('tasks')
        setFirst({ folder, checks: null, problem: null, busy: false })
      },
      checked: (folder, checks) => setFirst((now) => (now?.folder === folder ? { ...now, checks } : now)),
      refused: (folder, problem) =>
        setFirst((now) => (now?.folder === folder ? { ...now, checks: [], problem } : now)),
      leaveSettings: () => setSettingsOpen(false),
    })
  const openFirst = async () => {
    if (first?.folder == null) return
    setFirst({ ...first, problem: null, busy: true })
    const outcome = await loop.openChecked(first.folder)
    setFirst(outcome.opened ? null : { ...first, problem: outcome.problems.join('\n'), busy: false })
  }
  const makeRepo = async (): Promise<string | null> => {
    if (first?.folder == null) return 'There is no folder to make a repository of.'
    const outcome = await loop.openChecked(first.folder, true)
    if (!outcome.opened) return outcome.problems.join('\n') || 'Collide could not make this folder a repository.'
    setFirst(null)
    return null
  }
  const deskPage = settingsOpen ? 'settings' : tab
  // Only for the board it was read from: this draw may come before that board's page has gone.
  const onTasks = deskPage === 'tasks' && tasksScreen?.board === boardId ? tasksScreen : null
  const screen = buildScreenContext({
    page: deskPage,
    boardId,
    viewName: onTasks?.view,
    visibleTaskKeys: onTasks?.tasks,
    openTaskKey: onTasks?.openTask,
    includeContext: shareDeskContext,
  })
  useDeskSync(owner, defaults ? null : boardId, screen, (asked, focus) => {
    setFocused((now) => ({
      board: asked,
      focus: applyDeskFocus(now.board === asked ? now.focus : WHOLE_BOARD, focus),
    }))
    setSettingsOpen(false)
    setTab('tasks')
  })
  // What a run's task opens in, on the Overview.
  const drawerOfRun =
    missing || state.boardId === null || tasksPage.data === null
      ? null
      : {
          boardId: state.boardId,
          data: tasksPage.data,
          board: board === undefined ? null : { name: boardName(board), line: defaultLine(board) },
          stamp: tasksPage.updatedAt,
        }
  const noBoards = !state.loading && state.boards.length === 0
  // Leaves defaults mode: the shell is told first, so the connection the next start makes is a normal one.
  const startNormally = async (folder: string | null): Promise<string | null> => {
    try {
      await owner.rpc('shell.set_defaults', { defaults: false })
    } catch (failure) {
      return toOwnerError(failure).message
    }
    reloadWith(hashForNormalStart(currentHash(), folder))
    return null
  }
  const reset = async (): Promise<string | null> => {
    try {
      const { folder } = await owner.rpc('config.reset', state.boardId === null ? {} : { board: state.boardId })
      // The files are moved. The stored state and shell notifications are cleared next, then the window starts normally.
      try {
        clearStoredState(window.localStorage)
      } catch {
        // Storage that cannot be used has no state of ours to clear.
      }
      await resetShellNotificationPrefs(owner)
      return (await startNormally(folder)) ?? null
    } catch (failure) {
      return toOwnerError(failure).message
    }
  }
  const top: ReactNode = defaults ? (
    <div className="flex flex-col gap-2 px-4 pt-4">
      <DefaultsBanner
        onNormal={() => void startNormally(null).then(setLeaveProblem)}
        onReset={() => setResetting(true)}
        canReset={!state.loading}
      />
      {leaveProblem === null ? null : (
        <p role="alert" className="whitespace-pre-wrap text-destructive">
          {leaveProblem}
        </p>
      )}
    </div>
  ) : resetFolder === null ? null : (
    <div className="px-4 pt-4">
      <ResetNotice
        folder={resetFolder}
        onDismiss={() => {
          window.history.replaceState(
            null,
            '',
            `${window.location.pathname}${window.location.search}${hashWithoutReset(currentHash())}`,
          )
          setResetFolder(null)
        }}
      />
    </div>
  )
  const page = (
    <Peek
      owner={owner}
      boardId={missing ? null : state.boardId}
      sources={tasksPage.data?.sources ?? NO_SOURCES}
      stamp={tasksPage.updatedAt}
    >
      <WorkingContext.Provider value={working}>
        <NeedsYouContext.Provider value={needsYou}>
        <WaitingQuestionsContext.Provider value={waitingQuestions}>
        {top}
        <Frame
          tab={tab}
          onTab={setTab}
          settingsOpen={settingsOpen}
          onSettingsOpen={openSettings}
          onShowWaiting={() => setWaitingSignal((n) => n + 1)}
          onOpenPalette={openPalette}
          boards={state.boards}
          boardId={state.boardId}
          folderProblems={state.folderProblems}
          onChooseBoard={(id) => {
            setFirst(null)
            setSettingsOpen(false)
            setOpenFiltersRequest(null)
            setDeskSay(null)
            setDockSession('desk')
            setCommsSession('desk')
            loop.chooseBoard(id)
          }}
          onOpenFolder={look}
          pickFolder={pickFolder}
          onMenuOpen={loop.refreshBoards}
          onRemoveBoard={board === undefined ? undefined : () => setRemoving(true)}
          dockButton={
            board === undefined || missing || newestLive === null || (tab === 'comms' && !settingsOpen) ? null : (
              <Button
                variant={dockOpen && dockSession !== 'desk' ? 'secondary' : 'ghost'}
                size="sm"
                aria-expanded={dockOpen && dockSession !== 'desk'}
                title="Open the dock on the newest live session"
                onClick={() => {
                  if (dockOpen && dockSession === newestLive.id) {
                    setDockOpen(false)
                  } else {
                    setDeskSay(null)
                    setDockSession(newestLive.id)
                    setDockOpen(true)
                  }
                }}
              >
                <span aria-hidden="true" className="mr-1 text-c-active">●</span>
                Dock
              </Button>
            )
          }
          ask={
            board === undefined || missing || (tab === 'comms' && !settingsOpen) ? null : (
              <DeskButton
                open={dockOpen && dockSession === 'desk'}
                ask={ask.state}
                onToggle={() => {
                  if (dockOpen && dockSession === 'desk') {
                    setDeskSay(null)
                    setDockOpen(false)
                  } else {
                    setDockSession('desk')
                    setDockOpen(true)
                  }
                }}
              />
            )
          }
          viewPicker={
            board === undefined || missing ? null : (
              <ViewPicker
                boardName={boardName(board)}
                views={tasksPage.views}
                view={tasksPage.view}
                filters={tasksPage.filters}
                onChoose={tasksPage.select}
                shared={tasksPage.shared}
                onShare={tasksPage.shareView}
                onOpen={() => {
                  tasksPage.reloadViews()
                  snapshots.reload()
                }}
                snapshots={snapshots.entries}
                snapshotProblems={snapshots.problems}
                snapshotWhy={snapshots.why}
                onOpenSnapshot={(name) => void snapshots.open(name).catch(() => snapshots.reload())}
                onDeleteSnapshot={snapshots.remove}
              />
            )
          }
          settings={(back) => {
            const settingsBoardId = settingsRequest?.boardId ?? state.boardId
            const settingsBoard = state.boards.find((each) => each.id === settingsBoardId)
            return (
              <SettingsPage
                key={`${settingsBoardId ?? ''}:${settingsRequest?.n ?? 0}`}
                initialTab={settingsRequest?.tab}
                owner={owner}
                boardId={settingsBoardId}
                boardName={settingsBoard === undefined ? null : boardName(settingsBoard)}
                sources={settingsBoardId === state.boardId ? (tasksPage.data?.sources ?? NO_SOURCES) : NO_SOURCES}
                onBack={back}
              />
            )
          }}
          queueCount={state.items.length}
          overview={
            <OverviewPage
              owner={owner}
              state={state}
              actions={loop}
              nowMs={Date.now()}
              filter={runFilter}
              onFilter={setRunFilter}
              onTrust={trust.prompt === null ? null : trust.show}
              onShowTasks={showTasks}
              onOpenHosts={openHosts}
              onDiscuss={discuss}
              onDiscussOptimize={openOptimizeComms}
              waitingSignal={waitingSignal}
              openRunRequest={openRunRequest}
              onOpenRunRequestTaken={() => setOpenRunRequest(null)}
              openItemRequest={openItemRequest}
              onOpenItemRequestTaken={() => setOpenItemRequest(null)}
              ui={ui}
              waitMsByRun={waitMsByRun}
              drawer={drawerOfRun}
            />
          }
          dock={
            !dockOpen || board === undefined || missing ? null : (
              <DeskDock
                owner={owner}
                boardId={board.id}
                runs={state.runs}
                session={dockSession}
                onSelectSession={(next) => {
                  if (next !== 'desk') setDeskSay(null)
                  setDockSession(next)
                }}
                includeContext={shareDeskContext}
                onToggleContext={setShareDeskContext}
                sharedContextSummary={describeSharedContext(screen)}
                say={pendingDeskSay}
                onSaid={clearDeskSay}
                askSlot={
                  <AskButton
                    state={ask.state}
                    onOpen={() => void ask.controller.open()}
                    onClose={ask.controller.close}
                    onAsk={(request) => void ask.controller.start(request)}
                    onCancel={() => void ask.controller.cancel()}
                    onOpenAgents={openAgents}
                  />
                }
                onOpenComms={(target) => {
                  setCommsSession(target ?? dockSession)
                  setSettingsOpen(false)
                  setTab('comms')
                }}
                onClose={() => {
                  setDeskSay(null)
                  setDockOpen(false)
                }}
              />
            )
          }
          comms={
            <CommsPage
              owner={owner}
              boardId={board === undefined || missing ? null : board.id}
              runs={state.runs}
              selectedSession={commsSession}
              onSelectSession={setCommsSession}
              savedSessionRevision={commsRevision}
              onDiscuss={discuss}
              say={pendingDeskSay}
              onSaid={clearDeskSay}
            />
          }
          events={<EventsFeed owner={owner} boardId={board === undefined || missing ? null : board.id} />}
          statusBar={
            <StatusBar
              phaseModels={phaseModels.models}
              onUseModel={phaseModels.use}
              useError={phaseModels.error}
              onShowRun={(run) => {
                openSettings(false)
                setRunFilter('all')
                showOverview()
                void loop.selectRun(run)
              }}
              data={{
                workingCount: state.runs.filter((run) => run.state.state === 'running').length,
                waitingCount: state.items.length,
                branch: host.branches.find((each) => each.board === state.boardId)?.branch ?? null,
                unpushed: host.branches.find((each) => each.board === state.boardId)?.unpushed ?? null,
                cpuPercent: host.cpuPercent,
                runsCpuPercent: host.runsCpuPercent,
                ramUsedBytes: host.ramUsedBytes,
                ramTotalBytes: host.ramTotalBytes,
                runsRamBytes: host.runsRamBytes,
                freeDiskBytes: host.freeDiskBytes,
                runs: host.runs,
                history: host.history,
                ports: openPorts(host.runs),
                usage,
                projectNames: new Map(state.boards.map((each) => [each.id, boardName(each)])),
                branches: state.boards
                  .filter((each) => !isMissing(each))
                  .map((each) => {
                    const read = host.branches.find((one) => one.board === each.id)
                    return { name: boardName(each), branch: read?.branch ?? null, unpushed: read?.unpushed ?? null }
                  }),
              }}
            />
          }
          planning={
            <PlanningPage
              owner={owner}
              boardId={missing ? null : state.boardId}
              board={board === undefined ? null : { name: boardName(board), line: defaultLine(board) }}
              tasksPage={tasksPage}
              onShowQueue={showOverview}
              request={planRequest}
              onRequestTaken={() => setPlanRequest(null)}
              onDiscuss={discuss}
              ui={ui}
              onSort={() => void ask.controller.start(SORT_REQUEST)}
            />
          }
          tasks={
            first !== null || noBoards ? (
              <FirstRunPage
                folder={first?.folder ?? null}
                checks={first?.checks ?? null}
                problem={first?.problem ?? null}
                busy={first?.busy ?? false}
                onFolder={(path) => void look(path)}
                pickFolder={pickFolder}
                onOpen={() => void openFirst()}
                onCheckAgain={() => first?.folder != null && void look(first.folder)}
                onMakeRepo={() => setMakingRepo(true)}
                presets={
                  first?.folder == null ? null : (
                    <FolderPresets owner={owner} folder={first.folder} stamp={first.checks} />
                  )
                }
              />
            ) : state.loading ? (
              <section aria-label="Tasks">
                <ListState kind="loading" label="Loading the boards" />
              </section>
            ) : board !== undefined && missing ? (
              <MissingBoard
                name={boardName(board)}
                folder={board.root}
                reason={missingReason(board)}
                onLocate={() => setLocating(true)}
                onRemove={() => setRemoving(true)}
              />
            ) : (
              <TasksPage
                onPlan={plan}
                owner={owner}
                boardId={state.boardId}
                board={board === undefined ? null : { name: boardName(board), line: defaultLine(board) }}
                tasksPage={tasksPage}
                onShowQueue={showOverview}
                onLaunchTask={(task) => setLaunching(task)}
                onOpenDesk={() => {
                  setDockSession('desk')
                  setDockOpen(true)
                }}
                onDiscuss={discuss}
                onScreen={setTasksScreen}
                focus={deskFocus}
                onFocusChange={setDeskFocus}
                includeContext={shareDeskContext}
                onToggleContext={setShareDeskContext}
                openTaskRequest={openTaskRequest}
                onOpenTaskRequestTaken={() => setOpenTaskRequest(null)}
                openFiltersRequest={openFiltersRequest}
                onOpenFiltersRequestTaken={() => setOpenFiltersRequest(null)}
                describe={
                  <DescribeBox
                    state={ask.state}
                    onDescribe={(words) => void ask.controller.describe(words, describedView)}
                    onCancel={() => void ask.controller.cancel()}
                  />
                }
                notices={
                  <>
                    <AskChipSlot
                      ui={ui}
                      ask={ask.state}
                      controller={ask.controller}
                      tasksPage={tasksPage}
                      snapshots={snapshots}
                    />
                    <ShareBanner
                      notice={shareNotice({
                        sharedRead: tasksPage.sharedRead,
                        shared: tasksPage.shared,
                        written: state.boardId !== null && written.includes(state.boardId),
                      })}
                      onShare={() => setSharing(true)}
                    />
                    {trust.prompt === null ? null : <TrustBanner brought={trust.prompt.brought} onReview={trust.show} />}
                    {state.boardId === null || missing ? null : (
                      <EcosystemBanner key={state.boardId} owner={owner} boardId={state.boardId} />
                    )}
                  </>
                }
                empty={
                  board === undefined ? undefined : (
                    <EmptyBoard
                      folder={board.root}
                      sources={tasksPage.data?.sources ?? NO_SOURCES}
                      githubSignedOut={githubSignedOutQuietly(tasksPage.data?.staleSources ?? [])}
                      githubOrigin={board.github_origin ?? undefined}
                      onScratch={async (prompt) => {
                        const failed = await makeScratch(owner, board.id, prompt)
                        if (failed === null) tasksPage.reload()
                        return failed
                      }}
                      onAddPack={() => setAddingPack(true)}
                    />
                  )
                }
              />
            )
          }
        />
        {makingRepo && first?.folder != null ? (
          <GitInitWindow folder={first.folder} onRun={makeRepo} onClosed={() => setMakingRepo(false)} />
        ) : null}
        {sharing && state.boardId !== null ? (
          <ShareWindow
            owner={owner}
            boardId={state.boardId}
            onWritten={() => {
              const id = state.boardId
              if (id !== null) setWritten((now) => [...now, id])
              tasksPage.reloadViews()
            }}
            onClosed={() => setSharing(false)}
          />
        ) : null}
        {addingPack ? (
          <AddPackWindow owner={owner} onAdded={tasksPage.reload} onClosed={() => setAddingPack(false)} />
        ) : null}
        {resetting ? (
          <ResetWindow
            boardName={board === undefined ? null : boardName(board)}
            onConfirm={reset}
            onClosed={() => setResetting(false)}
          />
        ) : null}
        {trust.open && trust.prompt !== null && board !== undefined ? (
          <TrustWindow
            boardName={boardName(board)}
            review={trust.prompt.review}
            brought={trust.prompt.brought}
            onTrust={trust.trust}
            onWithout={trust.without}
          />
        ) : null}
        {removing && board !== undefined ? (
          <RemoveBoardWindow
            boardName={boardName(board)}
            folder={board.root}
            onRemove={() => loop.removeBoard(board.id)}
            onClosed={() => setRemoving(false)}
          />
        ) : null}
        {locating && board !== undefined ? (
          <LocateWindow
            boardName={boardName(board)}
            {...(pickFolder === null ? {} : { pick: pickFolder })}
            onLocate={(path) => loop.locateBoard(board.id, path)}
            onClosed={() => setLocating(false)}
          />
        ) : null}
        {launching !== null && state.boardId !== null ? (
          <LaunchDialog
            owner={owner}
            boardId={state.boardId}
            task={launching}
            defaultBudget={state.budget}
            defaultGuardMode={shownGuard(state.guardChoice, state.guard, state.boardId).mode}
            defaultPresence={state.presence}
            onLaunch={async (request) => {
              const outcome = await loop.launchTask(request)
              if (outcome.started !== null) {
                tasksPage.reload()
                showOverview()
              }
              return outcome
            }}
            onClosed={() => setLaunching(null)}
          />
        ) : null}
        {paletteOpen ? (
          <CommandPalette
            context={paletteCtx}
            tasks={paletteTasks}
            runs={paletteRuns}
            onAction={runPaletteAction}
            onCommand={onPaletteCommand}
            onOpenTask={onPaletteOpenTask}
            onOpenRun={onPaletteOpenRun}
            onClosed={() => setPaletteOpen(false)}
          />
        ) : null}
        </WaitingQuestionsContext.Provider>
        </NeedsYouContext.Provider>
      </WorkingContext.Provider>
    </Peek>
  )
  return (
    <RulingOffers owner={owner} boardId={missing ? null : state.boardId}>
      {page}
    </RulingOffers>
  )
}
