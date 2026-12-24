// The window's frame (Stage 6a; ts-0179-ke): the top bar with the trail (the board menu, then a place for the view
// picker) and the Settings button, the five tabs with their subtitles and keys, and the page of the tab, or the
// Settings page the button opens. It is a function of its props, so a test renders it for any state with no browser;
// `App.tsx` holds the state, whether Settings is open too, so that opening a board can close it (ts-0241-so).
import { type ReactNode, useCallback, useEffect } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import type { BoardSummary } from '../loop/types.ts'
import { BoardMenu } from './BoardMenu.tsx'
import { LaterPage } from './LaterPage.tsx'
import { actionForKey, keyOf, tabOfAction } from './actions.ts'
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
  /** The page of the Tasks tab. */
  readonly tasks: ReactNode
  /** The page of the Tracks tab (Stage 9a). */
  readonly tracks: ReactNode
  /** The page of the Queue tab (Stage 9a). */
  readonly queue: ReactNode
  /** Number of items waiting in Queue, shown as a badge on the Queue tab when > 0. */
  readonly queueCount?: number
  /** The page of the Planning tab (`ts-0195-ju`). */
  readonly planning: ReactNode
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
  useTabKeys(show)
  return (
    <Tabs
      value={settingsOpen ? '' : tab}
      onValueChange={(next) => isTab(next) && show(next)}
      className="min-h-screen gap-0"
    >
      <header className="flex flex-wrap items-center gap-4 border-b bg-chrome px-4 py-2.5">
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
              className={
                'h-auto flex-none flex-col items-start justify-start gap-0 px-3 py-1.5 leading-tight max-[1439px]:flex-row max-[1439px]:items-center max-[1439px]:gap-1.5 ' +
                (entry.id === 'queue' && props.queue === undefined && (props.queueCount ?? 0) === 0
                  ? 'opacity-60 data-active:opacity-100'
                  : '')
              }
            >
              <span className="font-semibold">{entry.name}</span>
              <small className="flex items-center gap-1.5 text-xs font-normal text-muted-foreground">
                {/* In a narrower window the words would push the bar onto a second row. */}
                <span className="max-[1439px]:sr-only">{entry.subtitle}</span>
                {entry.id === 'queue' && (props.queueCount ?? 0) > 0 ? (
                  <Badge variant="destructive" className="h-4 px-1.5 text-2xs">
                    {props.queueCount}
                  </Badge>
                ) : null}
              </small>
            </TabsTrigger>
          ))}
        </TabsList>
        <div className="flex items-center gap-2">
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
      <main className="flex w-full flex-col gap-3 p-4">
        {settingsOpen ? (
          props.settings(() => onSettingsOpen(false))
        ) : (
          <TabsContent value={tab} className="flex flex-col gap-3">
            <Page
              tab={tab}
              tasks={props.tasks}
              tracks={props.tracks}
              queue={props.queue}
              overview={props.overview}
              planning={props.planning}
            />
          </TabsContent>
        )}
      </main>
    </Tabs>
  )
}

/** The keys of the tabs (`actions.ts`) show them, except while a text box has the focus. */
function useTabKeys(show: (tab: TabId) => void) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || isTyping(event.target as HTMLElement | null)) return
      const next = tabOfAction(actionForKey(event.key, 'window'))
      if (next !== null) show(next)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [show])
}

interface PageProps {
  readonly tab: TabId
  readonly tasks: ReactNode
  readonly tracks: ReactNode
  readonly queue: ReactNode
  readonly planning: ReactNode
  /** Every project's runs, with its button by the board menu (`ts-0540-ov`). No button shows until given. */
  readonly overview?: ReactNode
}

function Page({ tab, tasks, tracks, queue, planning, overview }: PageProps) {
  switch (tab) {
    case 'overview':
      return overview
    case 'tasks':
      return tasks
    case 'tracks':
      return tracks
    case 'queue':
      return queue
    case 'planning':
      return planning
    case 'comms':
      return (
        <LaterPage
          title="Comms"
          what="Sessions with an agent that are not a task or a plan."
          arrives="It arrives in Stage 9b, with the run UI."
        />
      )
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
