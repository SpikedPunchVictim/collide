// Events page (0.11; ts-0506-ev): lists major board happenings newest first, with follow-up events nested under
// their parent, search, unseen count, empty/error states, and safe Markdown rendering.
import { useEffect, useMemo, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Input } from '@/components/ui/input'
import { ListState } from '../components/list-state.tsx'
import { whenWords } from '../lib/format.ts'
import { Markdown } from '../markdown/Markdown.tsx'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import type * as G from '../owner/generated.ts'

export interface BoardEventView {
  readonly id: string
  readonly title: string
  readonly body?: string | null
  readonly label?: string | null
  readonly icon?: string | null
  readonly parentId?: string | null
  readonly confirmedRecord?: string | null
  readonly postedAtMs: number
  readonly poster:
    | { readonly kind: 'desk' }
    | { readonly kind: 'person' }
    | { readonly kind: 'workflow_run'; readonly run: string }
}

export interface EventsPageProps {
  readonly events: readonly BoardEventView[]
  readonly lastSeenMs?: number
  readonly error?: string | null
  readonly onRetry?: () => void
  readonly onOpenLink?: (url: string) => void
}

/** Allows only explicit `http:` and `https:` links; rejects `javascript:` and every other scheme. */
export function isSafeEventUrl(raw: string): boolean {
  try {
    const parsed = new URL(raw)
    return parsed.protocol === 'http:' || parsed.protocol === 'https:'
  } catch {
    return false
  }
}

function wireToView(ev: G.BoardEventWireOutput): BoardEventView {
  return {
    id: ev.id,
    title: ev.title,
    body: ev.body ?? null,
    label: ev.label ?? null,
    icon: ev.icon ?? null,
    parentId: ev.parent_id ?? null,
    confirmedRecord: ev.confirmed_record ?? null,
    postedAtMs: ev.posted_at_ms,
    poster: ev.poster,
  }
}

/** Connects `<EventsPage>` to the daemon's `event.list` and live `event.posted` notices for a board. */
export function EventsFeed({ owner, boardId }: { readonly owner: OwnerClient; readonly boardId: string | null }) {
  const [events, setEvents] = useState<readonly BoardEventView[]>([])
  const [error, setError] = useState<string | null>(null)
  const [tries, setTries] = useState(0)

  useEffect(() => {
    if (boardId === null) {
      setEvents([])
      setError(null)
      return
    }
    let left = false
    setEvents([])
    setError(null)
    owner.rpc('event.list', { board: boardId }).then(
      (res) => {
        if (left) return
        const fetched = res.events.map(wireToView)
        setEvents((prev) => {
          const seen = new Set(fetched.map((e) => e.id))
          const liveNew = prev.filter((e) => !seen.has(e.id))
          return [...liveNew, ...fetched]
        })
      },
      (failure: unknown) => {
        if (!left) setError(toOwnerError(failure).message)
      },
    )
    const unsubPromise = owner.subscribe((notice) => {
      if (notice.method !== 'event.posted') return
      const posted = notice.params
      if (posted.board !== boardId) return
      setEvents((prev) =>
        prev.some((e) => e.id === posted.id) ? prev : [wireToView(posted), ...prev],
      )
    })
    return () => {
      left = true
      void unsubPromise.then((unsub) => unsub()).catch(() => {})
    }
  }, [owner, boardId, tries])

  if (boardId === null) {
    return (
      <ListState kind="empty" title="No board is open." hint="Open one to see its events." />
    )
  }
  return <EventsPage events={events} error={error} onRetry={() => setTries((n) => n + 1)} />
}

export function EventsPage({ events, lastSeenMs = 0, error = null, onRetry }: EventsPageProps) {
  const [query, setQuery] = useState('')
  const [openId, setOpenId] = useState<string | null>(null)

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    const matches = (ev: BoardEventView) =>
      q === '' ||
      ev.title.toLowerCase().includes(q) ||
      (ev.label ?? '').toLowerCase().includes(q) ||
      (ev.body ?? '').toLowerCase().includes(q)
    return [...events].filter(matches).sort((a, b) => b.postedAtMs - a.postedAtMs)
  }, [events, query])

  const childrenByParent = useMemo(() => {
    const map = new Map<string, BoardEventView[]>()
    for (const ev of filtered) {
      if (ev.parentId != null && ev.parentId !== ev.id) {
        const list = map.get(ev.parentId) ?? []
        list.push(ev)
        map.set(ev.parentId, list)
      }
    }
    return map
  }, [filtered])

  const roots = useMemo(
    () =>
      filtered.filter(
        (ev) =>
          ev.parentId == null ||
          ev.parentId === ev.id ||
          !filtered.some((other) => other.id === ev.parentId && other.id !== ev.id),
      ),
    [filtered],
  )
  const unseenCount = useMemo(
    () => events.filter((ev) => ev.postedAtMs > lastSeenMs).length,
    [events, lastSeenMs],
  )

  if (error !== null) {
    return <ListState kind="error" title="Events could not be read." reason={error} onRetry={onRetry} />
  }

  return (
    <section aria-label="Events" className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-3">
        <h1 className="text-xl font-semibold">Events</h1>
        {unseenCount === 0 ? null : <Badge variant="destructive">{`${unseenCount} new`}</Badge>}
        <Input
          aria-label="Search events"
          placeholder="Search events…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          className="ml-auto w-64"
        />
      </div>
      {roots.length === 0 ? (
        <ListState
          kind="empty"
          title="No events yet."
          hint="Major happenings posted by the Desk or its workflows appear here."
        />
      ) : (
        <ul className="flex flex-col gap-2">
          {roots.map((ev) => {
            const open = openId === ev.id
            const replies = childrenByParent.get(ev.id) ?? []
            return (
              <li key={ev.id} className="rounded-lg border bg-card">
                <button
                  type="button"
                  aria-expanded={open}
                  onClick={() => setOpenId(open ? null : ev.id)}
                  className="flex w-full cursor-pointer flex-wrap items-center gap-2 p-3 text-left text-sm hover:bg-accent/50"
                >
                  <span aria-hidden="true">{ev.icon ?? (open ? '▾' : '▸')}</span>
                  <span className="font-semibold">{ev.title}</span>
                  {ev.label == null ? null : <Badge variant="outline">{ev.label}</Badge>}
                  {ev.confirmedRecord == null ? null : <Badge variant="secondary">Confirmed</Badge>}
                  {ev.postedAtMs > lastSeenMs ? <Badge variant="destructive">New</Badge> : null}
                  <span className="ml-auto text-xs text-muted-foreground">
                    {whenWords(ev.postedAtMs, Date.now())}
                  </span>
                </button>
                {open ? (
                  <div className="fold-in flex flex-col gap-3 border-t p-3 text-sm">
                    <p className="text-xs text-muted-foreground">
                      {ev.poster.kind === 'desk'
                        ? 'Posted by the Desk (agent words)'
                        : ev.poster.kind === 'person'
                          ? 'Posted by you'
                          : `Posted by workflow run ${ev.poster.run} (agent words)`}
                    </p>
                    {ev.body == null || ev.body.trim() === '' ? null : <Markdown text={ev.body} />}
                    {replies.length === 0 ? null : (
                      <ReplyTree parentReplies={replies} childrenByParent={childrenByParent} seen={new Set([ev.id])} />
                    )}
                  </div>
                ) : null}
              </li>
            )
          })}
        </ul>
      )}
    </section>
  )
}

function ReplyTree({
  parentReplies,
  childrenByParent,
  seen,
}: {
  readonly parentReplies: readonly BoardEventView[]
  readonly childrenByParent: ReadonlyMap<string, readonly BoardEventView[]>
  readonly seen: ReadonlySet<string>
}) {
  const items = parentReplies.filter((r) => !seen.has(r.id))
  if (items.length === 0) return null
  return (
    <ul aria-label="Updates" className="flex flex-col gap-1 border-l-2 pl-3">
      {items.map((reply) => {
        const nextSeen = new Set(seen)
        nextSeen.add(reply.id)
        const kids = childrenByParent.get(reply.id) ?? []
        return (
          <li key={reply.id} className="flex flex-col gap-0.5 text-xs">
            <span className="font-semibold">{reply.title}</span>
            <span className="text-muted-foreground">
              {whenWords(reply.postedAtMs, Date.now())}
            </span>
            {reply.body == null ? null : <Markdown text={reply.body} />}
            {kids.length === 0 ? null : (
              <ReplyTree parentReplies={kids} childrenByParent={childrenByParent} seen={nextSeen} />
            )}
          </li>
        )
      })}
    </ul>
  )
}
