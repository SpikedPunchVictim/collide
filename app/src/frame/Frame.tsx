// The window's frame (Stage 6a; ts-0179-ke): the top bar with the trail (the board menu, then a place for the view
// picker) and the Settings button, the five tabs with their subtitles and keys, and the page of the tab, or the
// Settings page the button opens. It is a function of its props, so a test renders it for any state with no browser;
// `App.tsx` holds the state, whether Settings is open too, so that opening a board can close it (ts-0241-so).
import { type ReactNode, useCallback, useEffect, useRef } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import type { BoardSummary } from '../loop/types.ts'
import { BoardMenu } from './BoardMenu.tsx'
import { actionForKey, hasModifier, keyOf, keyWords, tabOfAction } from './actions.ts'
import { TABS, type TabId, isTab, isTyping } from './tabs.ts'

export interface FrameProps {
  readonly tab: TabId
  readonly onTab: (tab: TabId) => void
  /** Whether the Settings page shows in place of the tab's page. */
  readonly settingsOpen: boolean
  readonly onSettingsOpen: (open: boolean) => void
  readonly boards: readonly BoardSummary[]
  /** The board the surfaces read. */
  readonly boardId: string | null
  /** Why the last folder was not opened. */
  readonly folderProblems: readonly string[]
  readonly onChooseBoard: (id: string) => void
  readonly onOpenFolder: (path: string) => Promise<void>
  /** The system's folder picker, which only the shell has (`ts-0191-nv`). */
  readonly pickFolder?: (() => Promise<string | null>) | null
  /** The board menu was opened (`ts-0191-nv`): the boards are read again. */
  readonly onMenuOpen?: () => void
  /** Asks to remove the board in use from Collide (`ts-0222-gx`): the board menu offers it. */
  readonly onRemoveBoard?: () => void
  /** The view picker, in its place in the trail after the board menu (`ts-0181-ft`). Nothing shows until given. */
  readonly viewPicker?: ReactNode
  /** The Ask button, in the top bar before Settings (`ts-0203-xn`). Nothing shows until given. */
  readonly ask?: ReactNode
  /** Optional button to open the dock on the newest live session (`ts-0412-vj`). */
  readonly dockButton?: ReactNode
  /** Called when key 3 (`show-waiting`) is pressed while already on the Overview. */
  readonly onShowWaiting?: () => void
  /** Opens the command palette (Stage 9d; ts-0431-nc). */
  readonly onOpenPalette?: () => void
  /** The page of the Tasks tab. */
  readonly tasks: ReactNode
  /** How many items wait for the person on every board, shown on the Overview's button when more than none. */
  readonly queueCount?: number
  /** The page of the Planning tab (`ts-0195-ju`). */
  readonly planning: ReactNode
  /** The page of the Comms tab (`ts-0459-nj`). */
  readonly comms: ReactNode
  /** The page of the Events tab (`ts-0506-ev`). */
  readonly events?: ReactNode
  /** The Desk at the foot of the window (`ts-0459-nj`). Comms shows the same session, so it is not drawn there. */
  readonly dock?: ReactNode
  /** Persistent footer status bar (`ts-0564-sb`), drawn on every page including Settings. */
  readonly statusBar?: ReactNode
  /** Every project's runs, with its button by the board menu (`ts-0540-ov`). No button shows until given. */
  readonly overview?: ReactNode
  /** The Settings page (`ts-0193-gk`), given the way back to the board. */
  readonly settings: (back: () => void) => ReactNode
}

export function Frame(props: FrameProps) {
  const { tab, onTab, settingsOpen, onSettingsOpen } = props
  // Showing a tab, by a click or a key, also leaves Settings, as the mock does.
  const show = useCallback(
    (next: TabId) => {
      onSettingsOpen(false)
      onTab(next)
    },
    [onTab, onSettingsOpen],
  )
  const headerRef = useRef<HTMLElement>(null)
  // Keep `--header-h` in sync with the sticky bar's real height (it wraps onto two rows in narrow windows).
  useEffect(() => {
    const el = headerRef.current
    if (el === null || typeof ResizeObserver === 'undefined') return
    const sync = () => {
      document.documentElement.style.setProperty('--header-h', `${Math.ceil(el.getBoundingClientRect().height)}px`)
    }
    sync()
    const observer = new ResizeObserver(sync)
    observer.observe(el)
    return () => {
      observer.disconnect()
      document.documentElement.style.removeProperty('--header-h')
    }
  }, [])
  useTabKeys(
    show,
    () => {
      if (!settingsOpen && tab === 'overview') props.onShowWaiting?.()
    },
    props.onOpenPalette,
  )
  return (
    <Tabs
      value={settingsOpen ? '' : tab}
      onValueChange={(next) => isTab(next) && show(next)}
      className="min-h-screen gap-0"
    >
      <header
        ref={headerRef}
        className="sticky top-0 z-30 flex flex-wrap items-center gap-4 border-b bg-chrome px-4 py-2.5"
      >
        <span className="flex items-center gap-2 text-base font-bold">
          <Logo />
          Collide
        </span>
        {props.overview === undefined ? null : (
          <Button
            variant={!settingsOpen && tab === 'overview' ? 'secondary' : 'ghost'}
            size="sm"
            aria-pressed={!settingsOpen && tab === 'overview'}
            aria-keyshortcuts={keyOf('show-overview')}
            title={`Overview: every project's runs (key ${keyOf('show-overview')})`}
            onClick={() => show('overview')}
          >
            Overview
            {(props.queueCount ?? 0) > 0 ? (
              <Badge variant="destructive" className="h-4 px-1.5 text-2xs">
                {props.queueCount}
              </Badge>
            ) : null}
          </Button>
        )}
        <nav aria-label="Board, line and view" className="flex items-center gap-1">
          <BoardMenu
            boards={props.boards}
            boardId={props.boardId}
            problems={props.folderProblems}
            onChoose={props.onChooseBoard}
            onOpenFolder={props.onOpenFolder}
            pickFolder={props.pickFolder}
            onMenuOpen={props.onMenuOpen}
            onRemove={props.onRemoveBoard}
          />
          {props.viewPicker == null ? null : (
            <>
              <span className="text-muted-foreground">/</span>
              {props.viewPicker}
            </>
          )}
        </nav>
        <TabsList variant="line" aria-label="Surfaces" className="mx-auto h-auto group-data-horizontal/tabs:h-auto">
          {TABS.map((entry) => (
            <TabsTrigger
              key={entry.id}
              value={entry.id}
              title={`${entry.name}: ${entry.subtitle} (key ${keyOf(`show-${entry.id}`)})`}
              aria-keyshortcuts={keyOf(`show-${entry.id}`)}
              className="h-auto flex-none flex-col items-start justify-start gap-0 px-3 py-1.5 leading-tight max-[1439px]:flex-row max-[1439px]:items-center max-[1439px]:gap-1.5"
            >
              <span className="font-semibold">{entry.name}</span>
              <small className="flex items-center gap-1.5 text-xs font-normal text-muted-foreground">
                {/* In a narrower window the words would push the bar onto a second row. */}
                <span className="max-[1439px]:sr-only">{entry.subtitle}</span>
              </small>
            </TabsTrigger>
          ))}
        </TabsList>
        <div className="flex items-center gap-2">
          {props.onOpenPalette === undefined ? null : (
            <Button
              variant="ghost"
              size="sm"
              aria-keyshortcuts={keyWords('open-palette')}
              title={`Open the command palette (${keyWords('open-palette')})`}
              onClick={props.onOpenPalette}
            >
              Commands
              <kbd className="ml-1 rounded border bg-muted px-1 font-mono text-2xs text-muted-foreground">
                {keyWords('open-palette')}
              </kbd>
            </Button>
          )}
          {props.dockButton}
          {props.ask}
          <Button
            variant="ghost"
            size="sm"
            aria-pressed={settingsOpen}
            onClick={() => onSettingsOpen(!settingsOpen)}
          >
            <Gear />
            Settings
          </Button>
        </div>
      </header>
      <main className="flex w-full flex-1 flex-col gap-3 p-4">
        {settingsOpen ? (
          <div key="settings" className="page-in flex flex-col gap-3">
            {props.settings(() => onSettingsOpen(false))}
          </div>
        ) : (
          <TabsContent value={tab} className="flex flex-col gap-3">
            <div key={tab} className="page-in flex flex-col gap-3">
              <Page
                tab={tab}
                tasks={props.tasks}
                overview={props.overview}
                planning={props.planning}
                comms={props.comms}
                events={props.events}
              />
            </div>
          </TabsContent>
        )}
      </main>
      <div className="sticky bottom-0 z-20 flex flex-col">
        {tab === 'comms' && !settingsOpen ? null : props.dock}
        {props.statusBar}
      </div>
    </Tabs>
  )
}

/** The keys of the tabs (`actions.ts`) show them, except while a text box has the focus; `open-palette` works anywhere. */
function useTabKeys(show: (tab: TabId) => void, onShowWaiting?: () => void, onOpenPalette?: () => void) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (onOpenPalette !== undefined && actionForKey(event.key, 'window', hasModifier(event)) === 'open-palette') {
        event.preventDefault()
        onOpenPalette()
        return
      }
      if (event.metaKey || event.ctrlKey || event.altKey || isTyping(event.target as HTMLElement | null)) return
      const action = actionForKey(event.key, 'window')
      const next = tabOfAction(action)
      if (next !== null) {
        if (action === 'show-waiting') onShowWaiting?.()
        show(next)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [show, onShowWaiting, onOpenPalette])
}

interface PageProps {
  readonly tab: TabId
  readonly tasks: ReactNode
  readonly planning: ReactNode
  readonly comms: ReactNode
  readonly events?: ReactNode
  readonly overview?: ReactNode
}

function Page({ tab, tasks, planning, comms, events, overview }: PageProps) {
  switch (tab) {
    case 'overview':
      return overview
    case 'tasks':
      return tasks
    case 'planning':
      return planning
    case 'comms':
      return comms
    case 'events':
      return events ?? null
  }
}

function Logo() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className="size-5">
      <circle cx="9" cy="12" r="5" />
      <circle cx="15" cy="12" r="5" />
    </svg>
  )
}

function Gear() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className="size-4">
      <circle cx="12" cy="12" r="3" />
      <path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9 7 7M17 17l2.1 2.1M4.9 19.1 7 17M17 7l2.1-2.1" />
    </svg>
  )
}
