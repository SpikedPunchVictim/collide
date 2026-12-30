// Comms (0.11, Comms; ts-0411-kt): the board's sessions with an agent, the Desk pinned first and runs grouped by day.
// Each session opens on Chat (drawn by the shared `<Chat>` from its transcript), with Inputs and results and Terminal
// one click away. Live, Not seen and Finished sessions are told apart by marker and words, never colour alone.
import { Suspense, lazy, useEffect, useMemo, useRef, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { cn } from '@/lib/utils'
import type { ChatAttachment } from '../chat/attachments.ts'
import { Chat } from '../chat/Chat.tsx'
import { ListState } from '../components/list-state.tsx'
import type { OutputEntry } from '../components/types.ts'
import { useKeptStore } from '../defaults/mode.ts'
import { DeskSession } from '../desk/DeskSession.tsx'
import { DiscussButton } from '../desk/DiscussButton.tsx'
import { sanitizeDiscussToken } from '../desk/discuss.ts'
import { dayWords } from '../lib/format.ts'
import type { RunSummary } from '../loop/types.ts'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import { runIsOver } from '../runs/runFilter.ts'
import { markUnreadTurn, nextSeenWrite } from '../runs/seen.ts'
import type { FoldStore } from '../tasks/folds.ts'
import { CommsAside } from './CommsAside.tsx'
import {
  addPin,
  clearPins,
  deskSessionKey,
  pinOfTurn,
  readNote,
  readPins,
  readSavedSessions,
  removePin,
  removePinByTurn,
  type SavedCommsSession,
  type SessionNote,
  type SessionPin,
  writeNote,
} from './kept.ts'
import { sendSessionMessage, sessionsByDay, sessionTitleOf, transcriptToTurns } from './sessions.ts'

const TerminalPane = lazy(() => import('../runs/TerminalPane.tsx'))

export interface CommsPageProps {
  readonly owner: OwnerClient
  readonly boardId: string | null
  readonly runs?: readonly RunSummary[]
  readonly nowMs?: number
  /** Controlled session selection (when opened from the dock or Optimize). */
  readonly selectedSession?: string | null
  readonly onSelectSession?: (id: string) => void
  /** Local store override for tests. */
  readonly store?: FoldStore | null
  /** Bumped when another surface writes a new saved session to `store`. */
  readonly savedSessionRevision?: number
  /** Puts a Discuss reference line in the Desk's input without sending. */
  readonly onDiscuss?: (line: string) => void
  /** Words to put in the Desk's input without sending (ts-0462-ap). */
  readonly say?: string | null
  readonly onSaid?: () => void
}

function copyReply(text: string): void {
  if (typeof navigator !== 'undefined' && navigator.clipboard !== undefined) {
    void navigator.clipboard.writeText(text).catch(() => {})
  }
}

export function CommsPage({
  owner,
  boardId,
  runs = [],
  nowMs = Date.now(),
  selectedSession,
  onSelectSession,
  store,
  savedSessionRevision = 0,
  onDiscuss,
  say,
  onSaid,
}: CommsPageProps) {
  const keptStore = useKeptStore(store)
  const [localSelected, setLocalSelected] = useState<'desk' | string>('desk')
  const selected = selectedSession ?? localSelected
  const setSelected = (next: 'desk' | string) => {
    setLocalSelected(next)
    onSelectSession?.(next)
  }
  const [view, setView] = useState<'chat' | 'inputs' | 'terminal'>('chat')
  const [draft, setDraft] = useState('')
  const [entries, setEntries] = useState<readonly OutputEntry[]>([])
  const [sendError, setSendError] = useState<string | null>(null)
  const [seenTurns, setSeenTurns] = useState<Record<string, number>>({})
  const lastWritten = useRef<Record<string, number>>({})

  const boardRuns = useMemo(
    () => (boardId === null ? [] : runs.filter((run) => run.board === boardId)),
    [boardId, runs],
  )
  const savedSessions = useMemo<readonly SavedCommsSession[]>(
    () => (boardId === null ? [] : readSavedSessions(keptStore, boardId)),
    [keptStore, boardId, savedSessionRevision],
  )
  const groups = useMemo(() => sessionsByDay(boardRuns, seenTurns, nowMs), [boardRuns, seenTurns, nowMs])
  const navGroups = useMemo(() => {
    type NavEntry =
      | {
          readonly kind: 'run'
          readonly id: string
          readonly title: string
          readonly marker: string
          readonly statusLabel: string
          readonly sortMs: number
        }
      | {
          readonly kind: 'saved'
          readonly id: string
          readonly title: string
          readonly marker: string
          readonly statusLabel: string
          readonly sortMs: number
        }
    const byKey = new Map<string, { readonly dayKey: string; readonly label: string; readonly entries: NavEntry[] }>()
    for (const group of groups) {
      byKey.set(group.dayKey, {
        dayKey: group.dayKey,
        label: group.label,
        entries: group.sessions.map((item) => ({
          kind: 'run',
          id: item.run.id,
          title: item.title,
          marker: item.marker,
          statusLabel: item.statusLabel,
          sortMs: item.run.started_ms,
        })),
      })
    }
    for (const saved of savedSessions) {
      const d = new Date(saved.createdAt)
      const dayKey = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
      let group = byKey.get(dayKey)
      if (group === undefined) {
        group = { dayKey, label: dayWords(saved.createdAt, nowMs), entries: [] }
        byKey.set(dayKey, group)
      }
      group.entries.push({
        kind: 'saved',
        id: saved.id,
        title: saved.title,
        marker: '◇',
        statusLabel: 'Optimize',
        sortMs: saved.createdAt,
      })
    }
    return [...byKey.values()]
      .sort((a, b) => b.dayKey.localeCompare(a.dayKey))
      .map((group) => ({
        ...group,
        entries: [...group.entries].sort((a, b) => b.sortMs - a.sortMs),
      }))
  }, [groups, savedSessions, nowMs])
  const activeSaved = selected === 'desk' ? null : (savedSessions.find((s) => s.id === selected) ?? null)
  const activeRun =
    selected === 'desk' || activeSaved !== null ? null : (boardRuns.find((run) => run.id === selected) ?? null)
  const activePhase = activeRun?.phases.at(-1)?.name ?? 'build'
  const sessionKey =
    boardId === null
      ? null
      : activeSaved !== null
        ? activeSaved.id
        : activeRun === null
          ? deskSessionKey(boardId)
          : activeRun.id
  const sessionTitle = activeSaved !== null ? activeSaved.title : activeRun === null ? 'The Desk' : sessionTitleOf(activeRun)
  const activeTarget = activeRun === null ? null : `${activeRun.id}\0${activePhase}`
  const activeTargetRef = useRef(activeTarget)
  activeTargetRef.current = activeTarget
  const sessionKeyRef = useRef(sessionKey)
  sessionKeyRef.current = sessionKey
  const mountedRef = useRef(true)

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
    }
  }, [])

  const [note, setNote] = useState<SessionNote>(() =>
    sessionKey === null ? { purpose: '', body: '', savedAt: 0 } : readNote(keptStore, sessionKey),
  )
  const [pins, setPins] = useState<readonly SessionPin[]>(() =>
    sessionKey === null ? [] : readPins(keptStore, sessionKey),
  )

  useEffect(() => {
    if (sessionKey === null) {
      setNote({ purpose: '', body: '', savedAt: 0 })
      setPins([])
      return
    }
    setNote(readNote(keptStore, sessionKey))
    setPins(readPins(keptStore, sessionKey))
  }, [keptStore, sessionKey])

  // Load seen turns for visible board sessions.
  useEffect(() => {
    if (boardId === null || boardRuns.length === 0) return
    let left = false
    for (const run of boardRuns) {
      owner.rpc('run.seen_get', { run: run.id }).then(
        (res) => {
          if (left) return
          setSeenTurns((prev) => (prev[res.run] === res.seen_turn ? prev : { ...prev, [res.run]: res.seen_turn }))
        },
        () => {},
      )
    }
    return () => {
      left = true
    }
  }, [owner, boardId, boardRuns])

  // Load transcript entries for the selected run session and follow live output updates.
  useEffect(() => {
    if (activeRun === null) {
      setEntries([])
      return
    }
    let left = false
    let stop: (() => void) | null = null
    const load = () => {
      owner.rpc('run.output', { run: activeRun.id, phase: activePhase, before: Number.MAX_SAFE_INTEGER }).then(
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
        if (event.method !== 'run.output' || event.params.run !== activeRun.id || event.params.phase !== activePhase) {
          return
        }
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
  }, [owner, activeRun, activePhase])

  // Mark the viewed session seen when the window is visible and focused (at most once per turn).
  useEffect(() => {
    if (activeRun === null || (view !== 'chat' && view !== 'terminal')) return
    const turns = activeRun.state.state === 'running' ? 0 : Math.max(1, activeRun.phases.length)
    const write = nextSeenWrite({
      windowVisible: typeof document === 'undefined' ? true : document.visibilityState === 'visible',
      windowFocused: typeof document === 'undefined' ? true : document.hasFocus(),
      onScreen: true,
      turns,
      lastWrittenTurn: lastWritten.current[activeRun.id] ?? seenTurns[activeRun.id] ?? 0,
    })
    if (write === null) return
    lastWritten.current[activeRun.id] = write
    owner.rpc('run.seen_set', { run: activeRun.id, seen_turn: write }).then(
      (res) => setSeenTurns((prev) => ({ ...prev, [res.run]: res.seen_turn })),
      () => {},
    )
  }, [owner, activeRun, view, seenTurns])

  const turns = useMemo(() => transcriptToTurns(entries), [entries])

  if (boardId === null) {
    return <ListState kind="empty" title="No board is open." hint="Open one to talk to its Desk." />
  }

  const sendMessage = async (text: string, attachments: readonly ChatAttachment[] = []): Promise<boolean> => {
    if (activeRun === null || (text.trim() === '' && attachments.length === 0)) return false
    const targetRunId = activeRun.id
    const targetPhase = activePhase
    const target = `${targetRunId}\0${targetPhase}`
    setSendError(null)
    const result = await sendSessionMessage(owner, targetRunId, targetPhase, text, attachments)
    if (!result.ok) {
      if (mountedRef.current && activeTargetRef.current === target) setSendError(result.error)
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

  const savePurpose = (purpose: string) => {
    if (sessionKey === null) return
    setNote(writeNote(keptStore, sessionKey, { purpose }))
  }

  const saveBody = (body: string) => {
    if (sessionKey === null) return
    setNote(writeNote(keptStore, sessionKey, { body }))
  }

  const unpin = (pinId: string) => {
    if (sessionKey === null) return
    setPins(removePin(keptStore, sessionKey, pinId))
  }

  const endSession = async (deletePins: boolean): Promise<string | null> => {
    if (activeRun === null || sessionKey === null) return null
    const endingRunId = activeRun.id
    const endingKey = sessionKey
    try {
      await owner.rpc('run.stop', { run: endingRunId })
      if (deletePins) {
        clearPins(keptStore, endingKey)
        if (mountedRef.current && sessionKeyRef.current === endingKey) setPins([])
      }
      return null
    } catch (failure: unknown) {
      return toOwnerError(failure).message
    }
  }

  const markUnread = () => {
    if (activeRun === null) return
    const current = Math.max(1, activeRun.phases.length)
    const target = markUnreadTurn(current)
    lastWritten.current[activeRun.id] = target
    owner.rpc('run.seen_set', { run: activeRun.id, seen_turn: target }).then(
      (res) => setSeenTurns((prev) => ({ ...prev, [res.run]: res.seen_turn })),
      () => {},
    )
  }

  return (
    <div className="grid items-start gap-4 md:grid-cols-[16rem_1fr] xl:grid-cols-[16rem_1fr_18rem]">
      <nav aria-label="Sessions" className="flex flex-col gap-3">
        <button
          type="button"
          aria-current={selected === 'desk' ? 'true' : undefined}
          onClick={() => setSelected('desk')}
          className={cn(
            'flex w-full cursor-pointer items-center gap-2 rounded-lg border px-3 py-2 text-left text-sm',
            selected === 'desk' ? 'bg-primary-soft' : 'bg-card hover:bg-accent/50',
          )}
        >
          <span className="font-semibold">The Desk</span>
          <span className="flex-1" />
          <Badge variant="outline">Pinned</Badge>
        </button>
        {navGroups.map((group) => (
          <div key={group.dayKey} className="flex flex-col gap-1">
            <h2 className="px-1 text-xs font-medium text-muted-foreground">{group.label}</h2>
            {group.entries.map((item) => (
              <button
                key={item.id}
                type="button"
                aria-current={selected === item.id ? 'true' : undefined}
                onClick={() => {
                  setSelected(item.id)
                  setView('chat')
                }}
                className={cn(
                  'flex w-full cursor-pointer flex-col gap-0.5 rounded-lg border px-3 py-2 text-left text-xs',
                  selected === item.id ? 'bg-primary-soft' : 'bg-card hover:bg-accent/50',
                )}
              >
                <span className="line-clamp-1 font-semibold">{item.title}</span>
                <span className="flex items-center gap-1.5 text-muted-foreground">
                  <span aria-hidden="true">{item.marker}</span>
                  <span>{item.statusLabel}</span>
                </span>
              </button>
            ))}
          </div>
        ))}
      </nav>
      {activeSaved !== null ? (
        <section aria-labelledby="session-title" className="flex min-w-0 flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h1 id="session-title" className="text-xl font-semibold">
                {activeSaved.title}
              </h1>
              <p className="text-xs text-muted-foreground">
                {`Optimize session · ${activeSaved.origin.run} · ${activeSaved.origin.phase ?? 'whole run'}`}
              </p>
            </div>
            {onDiscuss === undefined ? null : (
              <DiscussButton
                target={{
                  kind: 'optimize',
                  runId: activeSaved.origin.run,
                  phase: activeSaved.origin.phase,
                }}
                onDiscuss={onDiscuss}
                label="Discuss with the Desk"
              />
            )}
          </div>
          <Tabs value={view === 'terminal' ? 'chat' : view} onValueChange={(next) => setView(next as 'chat' | 'inputs')}>
            <TabsList variant="line" aria-label="Session view" className="border-b">
              <TabsTrigger value="chat">Chat</TabsTrigger>
              <TabsTrigger value="inputs">Inputs and results</TabsTrigger>
            </TabsList>
            <TabsContent value="chat" className="flex flex-col gap-2">
              <Chat
                key={activeSaved.id}
                label="Session chat"
                hint={
                  onDiscuss === undefined
                    ? 'Notes and research from Optimize'
                    : 'Type a follow-up to send it to The Desk input (unsent)'
                }
                turns={[
                  {
                    id: `${activeSaved.id}-opening`,
                    mine: activeSaved.initialPrompt ?? null,
                    reply: activeSaved.initialReply,
                  },
                ]}
                draft={draft}
                onDraft={setDraft}
                onSend={(text) => {
                  if (onDiscuss === undefined) return false
                  const safe = sanitizeDiscussToken(text)
                  if (safe === '') return false
                  onDiscuss(safe)
                  setDraft('')
                  return true
                }}
                actions={(turn) => {
                  if (turn.reply === null || sessionKey === null) return null
                  const pinned = pinOfTurn(pins, turn.id) !== undefined
                  return (
                    <div className="flex flex-wrap gap-1 pt-1">
                      <Button variant="ghost" size="xs" onClick={() => copyReply(turn.reply!)}>
                        Copy the reply
                      </Button>
                      <Button
                        variant="ghost"
                        size="xs"
                        aria-pressed={pinned}
                        onClick={() =>
                          setPins(
                            pinned
                              ? removePinByTurn(keptStore, sessionKey, turn.id)
                              : addPin(keptStore, sessionKey, {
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
                className="h-[max(20rem,calc(100vh-20rem))]"
              />
            </TabsContent>
            <TabsContent value="inputs" className="flex flex-col gap-2 text-sm">
              <p className="text-muted-foreground">{`Step: ${activeSaved.origin.step}`}</p>
              <p className="text-muted-foreground">{`Run: ${activeSaved.origin.run}`}</p>
              <p className="text-muted-foreground">{`Phase: ${activeSaved.origin.phase ?? 'whole run'}`}</p>
              <p className="text-muted-foreground">{`What was seen: ${activeSaved.origin.facts}`}</p>
            </TabsContent>
          </Tabs>
        </section>
      ) : activeRun === null ? (
        <section aria-labelledby="session-title" className="flex min-w-0 flex-col gap-3">
          <div>
            <h1 id="session-title" className="text-xl font-semibold">
              The Desk
            </h1>
            <p className="text-sm text-muted-foreground">
              Ask it anything about this board. It starts runs for code, and edits none itself.
            </p>
          </div>
          <DeskSession owner={owner} boardId={boardId} height="h-[max(20rem,calc(100vh-17rem))]" say={say} onSaid={onSaid} />
        </section>
      ) : (
        <section aria-labelledby="session-title" className="flex min-w-0 flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h1 id="session-title" className="text-xl font-semibold">
                {activeRun.tasks[0]?.key ?? activeRun.task_file ?? activeRun.id}
              </h1>
              <p className="text-xs text-muted-foreground">{`${activeRun.workflow} · ${activeRun.line}`}</p>
            </div>
            {activeRun.state.state === 'running' ? null : (
              <Button variant="outline" size="sm" onClick={markUnread}>
                Mark unread
              </Button>
            )}
          </div>
          <Tabs value={view} onValueChange={(next) => setView(next as 'chat' | 'inputs' | 'terminal')}>
            <TabsList variant="line" aria-label="Session view" className="border-b">
              <TabsTrigger value="chat">Chat</TabsTrigger>
              <TabsTrigger value="inputs">Inputs and results</TabsTrigger>
              <TabsTrigger value="terminal">Terminal</TabsTrigger>
            </TabsList>
            <TabsContent value="chat" className="flex flex-col gap-2">
              {sendError === null ? null : (
                <p role="alert" className="text-xs text-destructive">
                  {sendError}
                </p>
              )}
              <Chat
                key={activeRun.id}
                label="Session chat"
                hint="Message this session"
                turns={turns}
                draft={draft}
                onDraft={setDraft}
                onSend={sendMessage}
                actions={(turn) => {
                  if (turn.reply === null || sessionKey === null) return null
                  const pinned = pinOfTurn(pins, turn.id) !== undefined
                  return (
                    <div className="flex flex-wrap gap-1 pt-1">
                      <Button variant="ghost" size="xs" onClick={() => copyReply(turn.reply!)}>
                        Copy the reply
                      </Button>
                      <Button
                        variant="ghost"
                        size="xs"
                        aria-pressed={pinned}
                        onClick={() =>
                          setPins(
                            pinned
                              ? removePinByTurn(keptStore, sessionKey, turn.id)
                              : addPin(keptStore, sessionKey, {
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
                empty={
                  <p className="text-sm text-muted-foreground">No transcript entries recorded for this session yet.</p>
                }
                className="h-[max(20rem,calc(100vh-20rem))]"
              />
            </TabsContent>
            <TabsContent value="inputs" className="flex flex-col gap-2 text-sm">
              <p className="text-muted-foreground">{`Workflow: ${activeRun.workflow}`}</p>
              <p className="text-muted-foreground">{`Branch: ${activeRun.line}`}</p>
              <p className="text-muted-foreground">{`State: ${activeRun.state.state}`}</p>
            </TabsContent>
            <TabsContent value="terminal">
              <Suspense fallback={<ListState kind="loading" label="Opening terminal" />}>
                <TerminalPane
                  owner={owner}
                  run={activeRun.id}
                  phase={activePhase}
                  height="h-[max(20rem,calc(100vh-20rem))]"
                />
              </Suspense>
            </TabsContent>
          </Tabs>
        </section>
      )}
      <CommsAside
        title={sessionTitle}
        note={note}
        pins={pins}
        canEnd={activeRun !== null && !runIsOver(activeRun)}
        onSavePurpose={savePurpose}
        onSaveBody={saveBody}
        onUnpin={unpin}
        onEndSession={endSession}
      />
    </div>
  )
}
