// Comms (0.11, Comms; ts-0411-kt): the board's sessions with an agent, the Desk pinned first and runs grouped by day.
// Each session opens on Chat (drawn by the shared `<Chat>` from its transcript), with Inputs and results and Terminal
// one click away. Live, Not seen and Finished sessions are told apart by marker and words, never colour alone.
import { Suspense, lazy, useEffect, useMemo, useRef, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { cn } from '@/lib/utils'
import {
  type ChatAttachment,
  estimateInterveneBytes,
  formatBytes,
  MAX_RPC_BYTES,
  readAttachmentBase64,
} from '../chat/attachments.ts'
import { Chat } from '../chat/Chat.tsx'
import { ListState } from '../components/list-state.tsx'
import type { OutputEntry } from '../components/types.ts'
import { DeskSession } from '../desk/DeskSession.tsx'
import type { RunSummary } from '../loop/types.ts'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import { markUnreadTurn, nextSeenWrite } from '../runs/seen.ts'
import { sessionsByDay, transcriptToTurns } from './sessions.ts'

const TerminalPane = lazy(() => import('../runs/TerminalPane.tsx'))

export interface CommsPageProps {
  readonly owner: OwnerClient
  readonly boardId: string | null
  readonly runs?: readonly RunSummary[]
  readonly nowMs?: number
  /** Words to put in the Desk's input without sending (ts-0462-ap). */
  readonly say?: string | null
  readonly onSaid?: () => void
}

export function CommsPage({ owner, boardId, runs = [], nowMs = Date.now(), say, onSaid }: CommsPageProps) {
  const [selected, setSelected] = useState<'desk' | string>('desk')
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
  const groups = useMemo(() => sessionsByDay(boardRuns, seenTurns, nowMs), [boardRuns, seenTurns, nowMs])
  const activeRun = selected === 'desk' ? null : (boardRuns.find((run) => run.id === selected) ?? null)
  const activePhase = activeRun?.phases.at(-1)?.name ?? 'build'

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

  // Load transcript entries for the selected run session.
  useEffect(() => {
    if (activeRun === null) {
      setEntries([])
      return
    }
    let left = false
    owner.rpc('run.output', { run: activeRun.id, phase: activePhase, from: 0, limit: 500 }).then(
      (page) => {
        if (!left) setEntries(page.entries)
      },
      () => {
        if (!left) setEntries([])
      },
    )
    return () => {
      left = true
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
    setSendError(null)
    try {
      const encoded = await Promise.all(
        attachments.map(async (attachment) => ({
          name: attachment.name,
          mime_type: attachment.mimeType,
          data_base64: await readAttachmentBase64(attachment),
        })),
      )
      const params = {
        run: activeRun.id,
        phase: activePhase,
        note: text,
        ...(encoded.length > 0 ? { attachments: encoded } : {}),
      }
      const wireBytes = estimateInterveneBytes(params)
      if (wireBytes > MAX_RPC_BYTES) {
        setSendError(
          `This message (${formatBytes(wireBytes)} encoded) is over the ${formatBytes(MAX_RPC_BYTES)} limit. Remove an attachment or shorten the text before sending.`,
        )
        return false
      }
      await owner.rpc('run.intervene', params)
      setDraft('')
      return true
    } catch (failure: unknown) {
      setSendError(toOwnerError(failure).message)
      return false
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
    <div className="grid items-start gap-4 md:grid-cols-[16rem_1fr]">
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
        {groups.map((group) => (
          <div key={group.dayKey} className="flex flex-col gap-1">
            <h2 className="px-1 text-xs font-medium text-muted-foreground">{group.label}</h2>
            {group.sessions.map((item) => (
              <button
                key={item.run.id}
                type="button"
                aria-current={selected === item.run.id ? 'true' : undefined}
                onClick={() => {
                  setSelected(item.run.id)
                  setView('chat')
                }}
                className={cn(
                  'flex w-full cursor-pointer flex-col gap-0.5 rounded-lg border px-3 py-2 text-left text-xs',
                  selected === item.run.id ? 'bg-primary-soft' : 'bg-card hover:bg-accent/50',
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
      {activeRun === null ? (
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
    </div>
  )
}
