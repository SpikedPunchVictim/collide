// A conversation with an agent (ts-0545-ch), drawn once for every page that has one: the Desk's dock, "Ask the Desk",
// Comms and Planning. It takes the conversation and what sending does, and knows nothing of the page it is on. The page
// owns the draft, so what is typed survives an update and can show in two places.
import {
  type KeyboardEvent,
  memo,
  type ReactNode,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { Button } from '@/components/ui/button'
import { durationWords } from '@/components/words.ts'
import { countOf } from '@/lib/format.ts'
import { cn } from '@/lib/utils'
import { dollarsWords } from '../loop/budget.ts'
import { Markdown } from '../markdown/Markdown.tsx'
import { type ChatHops, type ChatTurn, type ChatWork, hopsOf } from './turns.ts'

export interface ChatProps {
  /** What this conversation is, for a screen reader: "Ask the Desk". */
  label: string
  /** The words in the empty message box. */
  hint: string
  turns: readonly ChatTurn[]
  draft: string
  onDraft: (draft: string) => void
  /** Sends the person's words. The page clears the draft once it has them, so words that were not sent stay. */
  onSend: (text: string) => void
  /** The page's own actions under a reply. */
  actions?: (turn: ChatTurn) => ReactNode
  /** What a conversation with no message shows. */
  empty?: ReactNode
  className?: string
}

/** The end is this near, in pixels: a fraction of a pixel is left on some screens. */
const NEAR_END = 6
/** The room above a message that an arrow went to. */
const ROOM = 12
/** A scroll that moved nothing for this long has ended. */
const SETTLED_MS = 120

const NO_HOPS: ChatHops = { now: 1, count: 0, up: null, down: null }

const atEnd = (log: HTMLElement) => log.scrollHeight - log.clientHeight - log.scrollTop < NEAR_END

const messagesOf = (log: HTMLElement) => [...log.querySelectorAll<HTMLElement>('[data-mine]')]

const topIn = (log: HTMLElement, message: HTMLElement) =>
  Math.max(0, message.getBoundingClientRect().top - log.getBoundingClientRect().top + log.scrollTop - ROOM)

const isStill = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches

export function Chat({ label, hint, turns, draft, onDraft, onSend, actions, empty, className }: ChatProps) {
  const inputId = useId()
  const logRef = useRef<HTMLDivElement>(null)
  const talkRef = useRef<HTMLDivElement>(null)
  const inputRef = useRef<HTMLTextAreaElement>(null)
  // Where the person reads. Refs, because a scroll must not draw the conversation again.
  const following = useRef(true)
  const lastTop = useRef(0)
  const hoppedTo = useRef<number | null>(null)
  const settling = useRef<ReturnType<typeof setTimeout>>(undefined)
  const [hops, setHops] = useState(NO_HOPS)
  const [lit, setLit] = useState<{ index: number; time: number } | null>(null)
  const [unread, setUnread] = useState(false)
  const [focused, setFocused] = useState(false)
  const [large, setLarge] = useState(false)
  // Only what comes after the first draw moves into place.
  const [first] = useState(
    () => new Set(turns.flatMap((turn) => (turn.reply === null ? [turn.id] : [turn.id, `${turn.id} reply`]))),
  )

  const look = useCallback(() => {
    const log = logRef.current
    if (log === null) return
    const tops = messagesOf(log).map((message) => topIn(log, message))
    const end = atEnd(log)
    if (end) setUnread(false)
    const next = hopsOf({ tops, scrollTop: log.scrollTop, end, at: hoppedTo.current })
    setHops((was) =>
      was.now === next.now && was.count === next.count && was.up === next.up && was.down === next.down ? was : next,
    )
  }, [])

  const toEnd = useCallback(() => {
    const log = logRef.current
    if (log === null) return
    log.scrollTop = log.scrollHeight
    lastTop.current = log.scrollTop
  }, [])

  // The message box takes room from the conversation, and a message out of view gets its real height when it is drawn.
  // Someone at the end stays there.
  useLayoutEffect(() => {
    const [log, talk] = [logRef.current, talkRef.current]
    if (log === null || talk === null) return
    const sizes = new ResizeObserver(() => {
      if (following.current) toEnd()
      look()
    })
    sizes.observe(log)
    sizes.observe(talk)
    return () => sizes.disconnect()
  }, [look, toEnd])

  const last = turns.at(-1)
  const said = `${turns.length} ${last?.id} ${last?.reply?.length ?? 'working'}`
  const wasSaid = useRef(said)
  useLayoutEffect(() => {
    if (following.current) toEnd()
    else if (wasSaid.current !== said) setUnread(true)
    wasSaid.current = said
    look()
  }, [said, look, toEnd])

  useEffect(() => () => clearTimeout(settling.current), [])

  /** Puts the message an arrow went to at the top, now that those on the way to it have their real heights. */
  const settle = () => {
    const log = logRef.current
    const at = hoppedTo.current
    const message = log !== null && at !== null ? messagesOf(log)[at] : undefined
    if (log === null || message === undefined) return
    const top = Math.min(topIn(log, message), log.scrollHeight - log.clientHeight)
    if (Math.abs(top - log.scrollTop) > 2) log.scrollTop = top
  }

  const scrolled = () => {
    const log = logRef.current
    if (log === null) return
    // Only a move up leaves the end. The end also moves away by itself, as messages get their real heights.
    if (hoppedTo.current !== null || (log.scrollTop < lastTop.current && !atEnd(log))) following.current = false
    else if (atEnd(log)) following.current = true
    lastTop.current = log.scrollTop
    look()
    clearTimeout(settling.current)
    if (hoppedTo.current !== null) settling.current = setTimeout(settle, SETTLED_MS)
  }

  /** The person scrolls, so the message they went to is no longer the one in view. */
  const takeOver = () => {
    hoppedTo.current = null
  }

  const hop = (to: number | null) => {
    const log = logRef.current
    if (log === null || to === null) return
    const message = messagesOf(log)[to]
    hoppedTo.current = message === undefined ? null : to
    following.current = message === undefined
    const top = message === undefined ? log.scrollHeight : topIn(log, message)
    // Over a long way the heights on it are not known yet, and a long glide helps nobody.
    const near = Math.abs(top - log.scrollTop) < log.clientHeight * 4
    log.scrollTo({ top, behavior: near && !isStill() ? 'smooth' : 'instant' })
    if (message !== undefined) setLit({ index: to, time: performance.now() })
    scrolled()
  }

  const words = draft.trim()
  const send = () => {
    if (words === '') return
    hoppedTo.current = null
    following.current = true
    setLarge(false)
    onSend(words)
    inputRef.current?.focus()
  }

  const setBox = (to: boolean) => {
    setLarge(to)
    inputRef.current?.focus()
  }

  const typed = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return
    const { key } = event
    if (event.altKey && draft === '' && (key === 'ArrowUp' || key === 'ArrowDown')) {
      event.preventDefault()
      hop(key === 'ArrowUp' ? hops.up : hops.down)
    } else if (key === 'Escape' && large) {
      event.preventDefault()
      event.stopPropagation()
      setBox(false)
    } else if (key === 'Enter' && (event.metaKey || event.ctrlKey || (!large && !event.shiftKey))) {
      event.preventDefault()
      send()
    }
  }

  const open = focused || large || words !== ''
  let mine = -1
  return (
    <div
      data-chat={large ? 'large' : open ? 'open' : 'small'}
      className={cn('flex min-h-0 flex-1 flex-col', className)}
    >
      <div
        ref={logRef}
        role="log"
        aria-label={label}
        tabIndex={0}
        onScroll={scrolled}
        onWheel={takeOver}
        onTouchMove={takeOver}
        onPointerDown={takeOver}
        onKeyDown={takeOver}
        className="min-h-0 flex-1 basis-0 overflow-auto overscroll-contain p-4 [overflow-anchor:none] focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
      >
        <div ref={talkRef} className="mx-auto flex max-w-190 flex-col gap-3">
          {turns.length === 0 && empty}
          {turns.map((turn) => {
            if (turn.mine !== null) mine += 1
            return (
              <Turn
                key={turn.id}
                turn={turn}
                isNew={!first.has(turn.id)}
                isReplyNew={!first.has(`${turn.id} reply`)}
                lit={turn.mine !== null && lit?.index === mine ? lit.time : null}
                actions={actions}
              />
            )
          })}
        </div>
      </div>
      <div className="chat-foot flex flex-col gap-1.5 p-3">
        <label htmlFor={inputId} className="sr-only">
          {label}
        </label>
        {/* The frame is the box: a press beside the buttons types too. */}
        <div
          className="flex min-h-0 flex-1 cursor-text flex-col rounded-md border border-input bg-card focus-within:border-primary focus-within:ring-3 focus-within:ring-focus-glow"
          onFocus={() => setFocused(true)}
          onBlur={(event) => {
            if (!event.currentTarget.contains(event.relatedTarget)) setFocused(false)
          }}
          onMouseDown={(event) => {
            if (event.target instanceof Element && event.target.closest('button, textarea') !== null) return
            event.preventDefault()
            inputRef.current?.focus()
          }}
        >
          <textarea
            ref={inputRef}
            id={inputId}
            rows={1}
            value={draft}
            placeholder={hint}
            onChange={(event) => onDraft(event.target.value)}
            onKeyDown={typed}
            className="chat-input w-full min-w-0 flex-auto resize-none bg-transparent px-3 pt-2 pb-0.5 text-base outline-none placeholder:text-muted-foreground"
          />
          <div className="flex items-center gap-1 px-1.5 py-1">
            {hops.count > 0 && (
              <div role="group" aria-label="Your messages" className="flex items-center">
                <HopButton
                  to={hops.up}
                  name="Go to your previous message"
                  tip="Your previous message (Option ↑)"
                  onHop={hop}
                >
                  <Icon path="M12 19V5M5 12l7-7 7 7" />
                </HopButton>
                <span className="min-w-12 text-center text-xs text-muted-foreground tabular-nums">
                  {hops.now} of {hops.count}
                </span>
                <HopButton
                  to={hops.down}
                  name={unread ? 'Go to your next message. A new reply is below' : 'Go to your next message'}
                  tip={unread ? 'A new reply is below' : 'Your next message (Option ↓)'}
                  onHop={hop}
                >
                  <Icon path="M12 5v14M5 12l7 7 7-7" />
                  {unread && <span className="absolute top-1 right-1 size-1.5 rounded-full bg-primary" />}
                </HopButton>
              </div>
            )}
            <Button
              variant="ghost"
              size="icon-sm"
              aria-pressed={large}
              aria-label="Write in a larger box"
              title={large ? 'Make the box small again (Esc)' : 'Write in a larger box'}
              onClick={() => setBox(!large)}
              className={cn('ml-auto transition-opacity', !open && 'opacity-0 focus-visible:opacity-100')}
            >
              <Icon
                path={
                  large
                    ? 'M20 10h-6V4M14 10l7-7M4 14h6v6M10 14l-7 7'
                    : 'M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7'
                }
              />
            </Button>
            <Button
              variant={words === '' ? 'outline' : 'default'}
              size="icon-sm"
              aria-label="Send the message"
              aria-disabled={words === ''}
              title={`Send the message (${large ? '⌘ Enter' : 'Enter'})`}
              onMouseDown={(event) => event.preventDefault()}
              onClick={send}
              className="rounded-full"
            >
              <Icon path="M21 3 10.5 13.5M21 3l-6.5 18-4-7.5L3 9.5 21 3z" />
            </Button>
          </div>
        </div>
        {large && (
          <p className="text-center text-sm text-muted-foreground">
            Enter starts a new line. ⌘ Enter sends. Esc makes the box small again.
          </p>
        )}
      </div>
    </div>
  )
}

/** An arrow that stays in the tab order with nowhere to go, so the keyboard does not lose its place at either end. */
function HopButton({
  to,
  name,
  tip,
  onHop,
  children,
}: {
  to: number | null
  name: string
  tip: string
  onHop: (to: number | null) => void
  children: ReactNode
}) {
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      aria-label={name}
      aria-disabled={to === null}
      title={tip}
      onClick={() => onHop(to)}
      className="relative aria-disabled:cursor-default aria-disabled:opacity-40"
    >
      {children}
    </Button>
  )
}

function Icon({ path }: { path: string }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      className="size-4"
    >
      <path d={path} />
    </svg>
  )
}

const Turn = memo(function Turn({
  turn,
  isNew,
  isReplyNew,
  lit,
  actions,
}: {
  turn: ChatTurn
  isNew: boolean
  isReplyNew: boolean
  /** When an arrow went to it, so that a second time lights it again. */
  lit: number | null
  actions: ((turn: ChatTurn) => ReactNode) | undefined
}) {
  return (
    <div data-turn={turn.id} className="chat-turn group/turn -m-1 flex min-w-0 flex-col gap-3.5 p-1">
      {turn.mine !== null && (
        <div data-mine className="flex flex-col items-end gap-0.5">
          {turn.at !== undefined && (
            <span className="text-xs text-muted-foreground">
              <span className="sr-only">You, </span>
              {turn.at}
            </span>
          )}
          <div
            key={lit}
            data-lit={lit === null ? undefined : ''}
            className={cn(
              'max-w-[85%] rounded-lg bg-secondary px-3 py-2 wrap-anywhere whitespace-pre-wrap',
              lit !== null ? 'chat-lit' : isNew && 'chat-in',
            )}
          >
            {turn.mine}
          </div>
        </div>
      )}
      {turn.reply === null ? (
        <p className="flex items-center gap-2 text-sm text-muted-foreground">
          <span className="size-2 animate-pulse rounded-full bg-primary" />
          {['Working', stepsWords(turn.work)].filter(Boolean).join(' · ')}
        </p>
      ) : (
        <div className={cn('flex min-w-0 flex-col gap-1.5', isReplyNew && 'chat-in')}>
          {turn.work !== undefined && <Work work={turn.work} />}
          <Markdown text={turn.reply} className="wrap-anywhere" />
          {actions !== undefined && (
            <div className="flex flex-wrap items-center opacity-0 transition-opacity group-last/turn:opacity-100 group-hover/turn:opacity-100 focus-within:opacity-100 [@media(hover:none)]:opacity-100">
              {actions(turn)}
            </div>
          )}
        </div>
      )}
    </div>
  )
})

const stepsWords = (work: ChatWork | undefined) =>
  work === undefined || work.steps.length === 0 ? null : countOf(work.steps.length, 'step')

/** What the agent did, in one line that opens to its steps. */
function Work({ work }: { work: ChatWork }) {
  const line = [
    work.ms === undefined ? null : `Worked ${durationWords(work.ms)}`,
    stepsWords(work),
    work.costUsd === undefined ? null : dollarsWords(work.costUsd),
  ]
    .filter(Boolean)
    .join(' · ')
  if (line === '') return null
  if (work.steps.length === 0) return <p className="text-sm text-muted-foreground">{line}</p>
  return (
    <details className="text-sm text-muted-foreground">
      <summary className="w-fit cursor-pointer rounded-sm focus-visible:outline-2 focus-visible:outline-ring">
        {line}
      </summary>
      <ol className="mt-1 ml-4 list-disc">
        {work.steps.map((step, index) => (
          <li key={index} className="wrap-anywhere">
            {step}
          </li>
        ))}
      </ol>
    </details>
  )
}
