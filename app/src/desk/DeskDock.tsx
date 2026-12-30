// The dock at the foot of every page but Comms, which shows the same session larger (0.11, Comms and the dock;
// ts-0412-vj). Offers The Desk and every session on the board; pins written in the dock share the same local store
// as Comms so they stay in sync and survive `/compact`.
import { Suspense, lazy, type ReactNode, useEffect, useId, useMemo, useRef, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { NativeSelect } from '@/components/ui/native-select'
import type { ChatAttachment } from '../chat/attachments.ts'
import { Chat } from '../chat/Chat.tsx'
import { addPin, pinOfTurn, readPins, removePinByTurn, type SessionPin } from '../comms/kept.ts'
import {
  dockSessionsForBoard,
  sendSessionMessage,
  sessionTitleOf,
  transcriptToTurns,
} from '../comms/sessions.ts'
import { ListState } from '../components/list-state.tsx'
import type { OutputEntry } from '../components/types.ts'
import { useKeptStore } from '../defaults/mode.ts'
import type { RunSummary } from '../loop/types.ts'
import type { OwnerClient } from '../owner/index.ts'
import { runIsOver } from '../runs/runFilter.ts'
import type { FoldStore } from '../tasks/folds.ts'
import { DeskSession } from './DeskSession.tsx'

const TerminalPane = lazy(() => import('../runs/TerminalPane.tsx'))

export interface DeskDockProps {
  readonly owner: OwnerClient
  readonly boardId: string
  /** Runs for the board selector; when omitted or empty, only The Desk is offered. */
  readonly runs?: readonly RunSummary[]
  /** Controlled session shown in the dock (`'desk'` or a run id). */
  readonly session?: string
  readonly onSelectSession?: (sessionId: string) => void
  /** Local store override for tests. */
  readonly store?: FoldStore | null
  /** Optional board-view ask control consolidated under the Desk (ts-0572-oa). */
  readonly askSlot?: ReactNode
  /** Human-readable summary of what screen context is shared (ts-0498-hb). */
  readonly sharedContextSummary?: string | null
  readonly includeContext?: boolean
  readonly onToggleContext?: (next: boolean) => void
  /** Words to put in the Desk's input without sending (ts-0462-ap). */
  readonly say?: string | null
  readonly onSaid?: () => void
  readonly onOpenComms: (sessionId?: string) => void
  readonly onClose: () => void
}

export function DeskDock({
  owner,
  boardId,
  runs = [],
  session,
  onSelectSession,
  store,
  askSlot,
  sharedContextSummary,
  includeContext = true,
  onToggleContext,
  say,
  onSaid,
  onOpenComms,
  onClose,
}: DeskDockProps) {
  const selectId = useId()
  const [localSession, setLocalSession] = useState<string>('desk')
  const [runView, setRunView] = useState<'chat' | 'terminal'>('chat')
  const boardRuns = useMemo(() => dockSessionsForBoard(runs, boardId), [runs, boardId])
  const chosen = session ?? localSession
  const activeRun = chosen === 'desk' ? null : (boardRuns.find((run) => run.id === chosen) ?? null)
  const effectiveSession = activeRun === null ? 'desk' : activeRun.id

  const chooseSession = (next: string) => {
    setLocalSession(next)
    setRunView('chat')
    onSelectSession?.(next)
  }

  return (
    <aside aria-label="Dock" className="desk-dock panel-up border-t bg-card px-4 py-2 shadow-pop">
      <div className="flex flex-wrap items-center gap-2 pb-2">
        {boardRuns.length > 0 ? (
          <>
            <label htmlFor={selectId} className="sr-only">
              Session in the dock
            </label>
            <NativeSelect
              id={selectId}
              aria-label="Session in the dock"
              value={effectiveSession}
              onChange={(event) => chooseSession(event.target.value)}
              className="h-7 w-auto max-w-56 text-sm font-semibold"
            >
              <option value="desk">The Desk</option>
              {boardRuns.map((run) => (
                <option key={run.id} value={run.id}>
                  {`${sessionTitleOf(run)}${runIsOver(run) ? ' (ended)' : ''}`}
                </option>
              ))}
            </NativeSelect>
          </>
        ) : (
          <h2 className="text-sm font-semibold">The Desk</h2>
        )}
        {activeRun === null ? (
          <>
            <p className="truncate text-xs text-muted-foreground max-md:sr-only">
              Ask it anything about this board. It starts runs for code, and edits none itself.
            </p>
            <span className="text-xs text-muted-foreground">Uses your agent&apos;s plan or credit.</span>
            {onToggleContext === undefined || sharedContextSummary == null ? null : (
              <label
                className="flex cursor-pointer items-center gap-1.5 text-xs text-muted-foreground"
                title={sharedContextSummary}
              >
                <input
                  type="checkbox"
                  checked={includeContext}
                  onChange={(e) => onToggleContext(e.target.checked)}
                />
                <span>{sharedContextSummary}</span>
              </label>
            )}
          </>
        ) : (
          <Badge variant="outline">
            {runIsOver(activeRun) ? '✓ Ended' : '● Live'}
          </Badge>
        )}
        <span className="flex-1" />
        {activeRun === null ? (
          askSlot
        ) : (
          <div role="group" aria-label="Show" className="flex items-center gap-1">
            <Button
              variant={runView === 'chat' ? 'secondary' : 'ghost'}
              size="sm"
              aria-pressed={runView === 'chat'}
              onClick={() => setRunView('chat')}
            >
              Chat
            </Button>
            <Button
              variant={runView === 'terminal' ? 'secondary' : 'ghost'}
              size="sm"
              aria-pressed={runView === 'terminal'}
              onClick={() => setRunView('terminal')}
            >
              Terminal
            </Button>
          </div>
        )}
        <Button variant="ghost" size="sm" onClick={() => onOpenComms(effectiveSession)}>
          Open in Comms
        </Button>
        <Button variant="ghost" size="sm" onClick={onClose}>
          Close the dock
        </Button>
      </div>
      {activeRun === null ? (
        <DeskSession owner={owner} boardId={boardId} height="h-[min(18rem,40vh)]" say={say} onSaid={onSaid} />
      ) : (
        <DockRunSession key={activeRun.id} owner={owner} run={activeRun} view={runView} store={store} />
      )}
    </aside>
  )
}

function DockRunSession({
  owner,
  run,
  view,
  store,
}: {
  readonly owner: OwnerClient
  readonly run: RunSummary
  readonly view: 'chat' | 'terminal'
  readonly store?: FoldStore | null
}) {
  const keptStore = useKeptStore(store)
  const phase = run.phases.at(-1)?.name ?? 'build'
  const activeTarget = `${run.id}\0${phase}`
  const activeTargetRef = useRef(activeTarget)
  activeTargetRef.current = activeTarget
  const mountedRef = useRef(true)
  const [entries, setEntries] = useState<readonly OutputEntry[]>([])
  const [draft, setDraft] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [pins, setPins] = useState<readonly SessionPin[]>(() => readPins(keptStore, run.id))

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
    }
  }, [])

  useEffect(() => {
    setPins(readPins(keptStore, run.id))
  }, [keptStore, run.id])

  useEffect(() => {
    let left = false
    let stop: (() => void) | null = null
    const load = () => {
      owner.rpc('run.output', { run: run.id, phase, before: Number.MAX_SAFE_INTEGER }).then(
        (page) => {
          if (!left) setEntries(page.entries)
        },
        () => {
          if (!left) setEntries([])
        },
      )
    }
    load()
    void owner
      .subscribe((event) => {
        if (event.method !== 'run.output' || event.params.run !== run.id || event.params.phase !== phase) return
        const incoming = event.params.entry
        if (incoming.event.type === 'compaction') {
          load()
          return
        }
        setEntries((prev) =>
          prev.some((each) => each.index === incoming.index) ? prev : [...prev, incoming],
        )
      })
      .then((unsubscribe) => (left ? unsubscribe() : (stop = unsubscribe)))
    return () => {
      left = true
      stop?.()
    }
  }, [owner, run.id, phase])

  const turns = useMemo(() => transcriptToTurns(entries), [entries])

  if (view === 'terminal') {
    return (
      <Suspense fallback={<ListState kind="loading" label="Opening terminal" />}>
        <TerminalPane owner={owner} run={run.id} phase={phase} height="h-[min(18rem,40vh)]" />
      </Suspense>
    )
  }

  const send = async (text: string, attachments: readonly ChatAttachment[] = []): Promise<boolean> => {
    if (text.trim() === '' && attachments.length === 0) return false
    const targetRunId = run.id
    const targetPhase = phase
    const target = `${targetRunId}\0${targetPhase}`
    setError(null)
    const result = await sendSessionMessage(owner, targetRunId, targetPhase, text, attachments)
    if (!result.ok) {
      if (mountedRef.current && activeTargetRef.current === target) setError(result.error)
      return false
    }
    if (mountedRef.current && activeTargetRef.current === target) {
      setDraft('')
      if (text.trim() === '/compact') {
        owner.rpc('run.output', { run: targetRunId, phase: targetPhase, before: Number.MAX_SAFE_INTEGER }).then(
          (page) => {
            if (mountedRef.current && activeTargetRef.current === target) setEntries(page.entries)
          },
          () => {},
        )
      }
    }
    return true
  }

  return (
    <div className="flex flex-col gap-1">
      {error === null ? null : (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      )}
      <Chat
        key={run.id}
        label={`Dock chat with ${sessionTitleOf(run)}`}
        hint={`Message ${sessionTitleOf(run)}`}
        turns={turns}
        draft={draft}
        onDraft={setDraft}
        onSend={send}
        actions={(turn) => {
          if (turn.reply === null) return null
          const pinned = pinOfTurn(pins, turn.id) !== undefined
          return (
            <div className="flex gap-1 pt-1">
              <Button
                variant="ghost"
                size="xs"
                aria-pressed={pinned}
                onClick={() =>
                  setPins(
                    pinned
                      ? removePinByTurn(keptStore, run.id, turn.id)
                      : addPin(keptStore, run.id, {
                          turnId: turn.id,
                          text: turn.reply!,
                          ...(turn.at !== undefined ? { turnAt: turn.at } : {}),
                        }),
                  )
                }
              >
                {pinned ? 'Unpin the reply' : 'Pin the reply'}
              </Button>
            </div>
          )
        }}
        empty={<p className="text-xs text-muted-foreground">No transcript entries recorded for this session yet.</p>}
        className="h-[min(18rem,40vh)]"
      />
    </div>
  )
}
