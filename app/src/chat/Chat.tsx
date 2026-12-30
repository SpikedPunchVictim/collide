// A conversation with an agent (ts-0545-ch), drawn once for every page that has one: the Desk's dock, "Ask the Desk",
// Comms and Planning. It takes the conversation and what sending does, and knows nothing of the page it is on. The page
// owns the draft, so what is typed survives an update and can show in two places.
import {
  type DragEvent,
  type KeyboardEvent,
  memo,
  type ReactNode,
  useCallback,
  useEffect,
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
import {
  attachmentsSummary,
  type ChatAttachment,
  filesFromDataTransfer,
  hasDraggedFiles,
  matchesSentAttachmentNote,
  parseAttachedNote,
  type RawAttachmentEntry,
  readImageDataUrl,
  revokePreview,
} from './attachments.ts'
import { AttachmentChip } from './AttachmentChip.tsx'
import { Icon } from './Icon.tsx'
import { MentionChip } from './MentionPicker.tsx'
import type { MentionItem, MessageSegment } from './mentions.ts'
import { isPromiseLike, MessageBox, type SendResult } from './MessageBox.tsx'
import { buildMessage, type SentPasteParts } from './paste.ts'
import { PasteChip } from './PasteChip.tsx'
import { type ChatHops, type ChatTurn, type ChatWork, hopsOf, recallOf } from './turns.ts'

export interface ChatProps {
  /** What this conversation is, for a screen reader: "Ask the Desk". */
  label: string
  /** The words in the empty message box. */
  hint: string
  turns: readonly ChatTurn[]
  draft: string
  onDraft: (draft: string) => void
  /** Sends the person's words and any attached files or pictures. The page clears the draft once it has them. */
  onSend: (text: string, attachments?: readonly ChatAttachment[]) => SendResult
  /** Things the person can mention with `@`: tasks, runs, and files. */
  mentions?: readonly MentionItem[]
  /** Called when the person presses a mention in a sent message. */
  onOpenMention?: (mention: MentionItem) => void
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

interface RecallState {
  readonly at: number
  readonly id: string
  readonly text: string
}

interface SentMessageParts extends SentPasteParts {
  readonly attachments: readonly ChatAttachment[]
  readonly segments?: readonly MessageSegment[]
}

const matchingSentParts = (
  parts: SentMessageParts | undefined,
  mine: string | null,
): SentMessageParts | undefined => {
  if (parts === undefined || mine === null) return undefined
  if (parts.pastes.length === 0 && parts.attachments.length === 0 && parts.segments === undefined) return undefined
  const composed = buildMessage(parts.body, parts.pastes).full
  if (composed === mine) return parts
  if (composed === '' && parts.attachments.length > 0 && mine === attachmentsSummary(parts.attachments)) {
    return parts
  }
  if (parts.attachments.length > 0 && matchesSentAttachmentNote(mine, composed, parts.attachments)) {
    return parts
  }
  return undefined
}

const matchesRecall = (turns: readonly ChatTurn[], recall: RecallState) => {
  let index = 0
  for (const turn of turns) {
    if (turn.mine === null) continue
    if (index === recall.at) return turn.id === recall.id && turn.mine === recall.text
    index += 1
  }
  return false
}

export function Chat({
  label,
  hint,
  turns,
  draft,
  onDraft,
  onSend,
  mentions,
  onOpenMention,
  actions,
  empty,
  className,
}: ChatProps) {
  const logRef = useRef<HTMLDivElement>(null)
  const talkRef = useRef<HTMLDivElement>(null)
  const dropFilesRef = useRef<((entries: readonly RawAttachmentEntry[]) => void) | null>(null)
  const dragDepthRef = useRef(0)
  // Where the person reads. Refs, because a scroll must not draw the conversation again.
  const following = useRef(true)
  const lastTop = useRef(0)
  const hoppedTo = useRef<number | null>(null)
  const settling = useRef<ReturnType<typeof setTimeout>>(undefined)
  const recallRef = useRef<RecallState | null>(null)
  const lastDraftRef = useRef(draft)
  const pendingDraftRef = useRef<string | null>(null)
  const pendingRecallRef = useRef<string[]>([])
  const hasPastesRef = useRef(false)
  const seenTurnsRef = useRef<Map<string, string | null> | null>(null)
  const pendingSentRef = useRef<Array<{ text: string; parts: SentMessageParts }>>([])
  const ownedPreviewsRef = useRef<Map<string, readonly ChatAttachment[]>>(new Map())
  const mountedRef = useRef(true)
  const onOpenMentionRef = useRef(onOpenMention)
  onOpenMentionRef.current = onOpenMention
  const hasOpenMention = onOpenMention !== undefined
  const openMention = useCallback((mention: MentionItem) => {
    onOpenMentionRef.current?.(mention)
  }, [])
  const [sentParts, setSentParts] = useState<ReadonlyMap<string, SentMessageParts>>(() => new Map())
  const [dragOver, setDragOver] = useState(false)
  const [hops, setHops] = useState(NO_HOPS)
  const [lit, setLit] = useState<{ index: number; time: number } | null>(null)
  const [unread, setUnread] = useState(false)
  // Only what comes after the first draw moves into place.
  const [first] = useState(
    () => new Set(turns.flatMap((turn) => (turn.reply === null ? [turn.id] : [turn.id, `${turn.id} reply`]))),
  )

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
      for (const attachments of ownedPreviewsRef.current.values()) {
        for (const attachment of attachments) revokePreview(attachment)
      }
      ownedPreviewsRef.current.clear()
    }
  }, [])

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

  useLayoutEffect(() => {
    if (lastDraftRef.current === draft) return
    lastDraftRef.current = draft
    const pending = pendingRecallRef.current
    const matched = pending.lastIndexOf(draft)
    if (matched >= 0) {
      pending.splice(0, matched + 1)
    } else {
      pending.length = 0
      recallRef.current = null
    }
    if (pending.length === 0) pendingDraftRef.current = null
  }, [draft])

  useLayoutEffect(() => {
    const current = recallRef.current
    if (current !== null && !matchesRecall(turns, current)) {
      recallRef.current = null
      pendingRecallRef.current.length = 0
    }
    if (seenTurnsRef.current === null) {
      seenTurnsRef.current = new Map(turns.map((turn) => [turn.id, turn.mine]))
      return
    }
    const prevSeen = seenTurnsRef.current
    const nextSeen = new Map<string, string | null>()
    const added: Array<[string, SentMessageParts]> = []
    for (const turn of turns) {
      nextSeen.set(turn.id, turn.mine)
      if (prevSeen.has(turn.id) && prevSeen.get(turn.id) === turn.mine) continue
      if (turn.mine === null) continue
      const index = pendingSentRef.current.findIndex(
        (entry) =>
          entry.text === turn.mine ||
          (entry.text === '' &&
            entry.parts.attachments.length > 0 &&
            turn.mine === attachmentsSummary(entry.parts.attachments)) ||
          (entry.parts.attachments.length > 0 &&
            matchesSentAttachmentNote(turn.mine!, entry.text, entry.parts.attachments)),
      )
      if (index >= 0) {
        const [entry] = pendingSentRef.current.splice(index, 1)
        if (
          entry!.parts.pastes.length > 0 ||
          entry!.parts.attachments.length > 0 ||
          entry!.parts.segments !== undefined
        ) {
          added.push([turn.id, entry!.parts])
        }
      }
    }
    seenTurnsRef.current = nextSeen
    setSentParts((prev) => {
      if (prev.size === 0 && added.length === 0) return prev
      let next: Map<string, SentMessageParts> | null = null
      for (const [id, parts] of prev) {
        if (matchingSentParts(parts, nextSeen.get(id) ?? null) === undefined) {
          next ??= new Map(prev)
          next.delete(id)
          const owned = ownedPreviewsRef.current.get(id)
          if (owned !== undefined) {
            for (const attachment of owned) revokePreview(attachment)
            ownedPreviewsRef.current.delete(id)
          }
        }
      }
      for (const [id, parts] of added) {
        next ??= new Map(prev)
        next.set(id, parts)
        if (parts.attachments.length > 0) {
          ownedPreviewsRef.current.set(id, parts.attachments)
        }
      }
      return next ?? prev
    })
  }, [turns])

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

  const send = (
    text: string,
    parts: SentPasteParts,
    attachments: readonly ChatAttachment[],
    segments?: readonly MessageSegment[],
  ): SendResult => {
    const combined: SentMessageParts = { body: parts.body, pastes: parts.pastes, attachments, segments }
    const entry =
      combined.pastes.length > 0 || combined.attachments.length > 0 || combined.segments !== undefined
        ? { text, parts: combined }
        : null
    if (entry !== null) {
      pendingSentRef.current.push(entry)
      for (const attachment of attachments) {
        if (attachment.kind !== 'image' || attachment.previewUrl !== undefined || attachment.file === undefined) {
          continue
        }
        const targetId = attachment.id
        void readImageDataUrl(attachment.file, attachment.mimeType).then(
          (dataUrl) => {
            if (!mountedRef.current) return
            const patch = (list: readonly ChatAttachment[]) =>
              list.some((item) => item.id === targetId && item.previewUrl === undefined)
                ? list.map((item) => (item.id === targetId ? { ...item, previewUrl: dataUrl } : item))
                : list
            entry.parts = { ...entry.parts, attachments: patch(entry.parts.attachments) }
            setSentParts((prev) => {
              let next: Map<string, SentMessageParts> | null = null
              for (const [id, existing] of prev) {
                const updated = patch(existing.attachments)
                if (updated !== existing.attachments) {
                  next ??= new Map(prev)
                  next.set(id, { ...existing, attachments: updated })
                  ownedPreviewsRef.current.set(id, updated)
                }
              }
              return next ?? prev
            })
          },
          () => {},
        )
      }
    }
    const dropPending = () => {
      if (entry === null) return
      const index = pendingSentRef.current.indexOf(entry)
      if (index >= 0) pendingSentRef.current.splice(index, 1)
    }
    const markSent = () => {
      hoppedTo.current = null
      following.current = true
      recallRef.current = null
      pendingRecallRef.current.length = 0
      pendingDraftRef.current = null
    }
    let result: SendResult
    try {
      result = attachments.length > 0 ? onSend(text, attachments) : onSend(text)
    } catch {
      dropPending()
      return false
    }
    if (isPromiseLike(result)) {
      return result.then(
        (ok) => {
          if (ok === false) {
            dropPending()
            return false
          }
          markSent()
          return true
        },
        () => {
          dropPending()
          return false
        },
      )
    }
    if (result === false) {
      dropPending()
      return false
    }
    markSent()
    return result
  }

  const changeDraft = (next: string) => {
    recallRef.current = null
    pendingRecallRef.current.length = 0
    pendingDraftRef.current = next === draft ? null : next
    onDraft(next)
  }

  const boxKeys = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return
    if (hasPastesRef.current) return
    const effectiveDraft = pendingDraftRef.current ?? draft
    const direction = event.key === 'ArrowUp' ? 'up' : 'down'
    if (event.altKey) {
      if (effectiveDraft !== '') return
      event.preventDefault()
      hop(direction === 'up' ? hops.up : hops.down)
      return
    }
    if (event.metaKey || event.ctrlKey || event.shiftKey) return
    const current = recallRef.current
    const mine = turns.filter((turn): turn is ChatTurn & { readonly mine: string } => turn.mine !== null)
    const entry = current === null ? undefined : mine[current.at]
    const recalling =
      current !== null && current.text === effectiveDraft && entry?.id === current.id && entry.mine === current.text
        ? current.at
        : null
    if (current !== null && recalling === null) {
      recallRef.current = null
      pendingRecallRef.current.length = 0
    }
    if (effectiveDraft !== '' && recalling === null) return
    const next = recallOf({ messages: mine.map((turn) => turn.mine), at: recalling, key: direction })
    if (next !== null) {
      event.preventDefault()
      if (next.at === null) {
        recallRef.current = null
        pendingRecallRef.current.length = 0
        pendingDraftRef.current = next.text === draft ? null : next.text
      } else {
        recallRef.current = { at: next.at, id: mine[next.at]!.id, text: next.text }
        pendingRecallRef.current.push(next.text)
        pendingDraftRef.current = next.text
      }
      onDraft(next.text)
    } else if (recalling !== null) {
      event.preventDefault()
    }
  }

  const chatDragEnter = (event: DragEvent<HTMLDivElement>) => {
    if (!hasDraggedFiles(event.dataTransfer)) return
    event.preventDefault()
    dragDepthRef.current += 1
    setDragOver(true)
  }

  const chatDragOver = (event: DragEvent<HTMLDivElement>) => {
    if (!hasDraggedFiles(event.dataTransfer)) return
    event.preventDefault()
    setDragOver(true)
  }

  const chatDragLeave = (event: DragEvent<HTMLDivElement>) => {
    if (!hasDraggedFiles(event.dataTransfer)) return
    dragDepthRef.current = Math.max(0, dragDepthRef.current - 1)
    if (dragDepthRef.current === 0 || !event.currentTarget.contains(event.relatedTarget as Node | null)) {
      dragDepthRef.current = 0
      setDragOver(false)
    }
  }

  const chatDrop = (event: DragEvent<HTMLDivElement>) => {
    const files = filesFromDataTransfer(event.dataTransfer)
    dragDepthRef.current = 0
    setDragOver(false)
    if (files.length === 0) return
    event.preventDefault()
    dropFilesRef.current?.(files)
  }

  let mine = -1
  return (
    <div
      data-drop={dragOver ? 'active' : undefined}
      onDragEnter={chatDragEnter}
      onDragOver={chatDragOver}
      onDragLeave={chatDragLeave}
      onDrop={chatDrop}
      className={cn(
        'relative flex min-h-0 flex-1 flex-col',
        dragOver && 'ring-2 ring-primary ring-inset',
        className,
      )}
    >
      {dragOver && (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-3 top-3 z-10 rounded-md border border-primary/40 bg-card/95 px-3 py-1.5 text-center text-xs font-medium text-primary"
        >
          Drop files or pictures to attach
        </div>
      )}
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
                parts={matchingSentParts(sentParts.get(turn.id), turn.mine)}
                isNew={!first.has(turn.id)}
                isReplyNew={!first.has(`${turn.id} reply`)}
                lit={turn.mine !== null && lit?.index === mine ? lit.time : null}
                onOpenMention={hasOpenMention ? openMention : undefined}
                actions={actions}
              />
            )
          })}
        </div>
      </div>
      <MessageBox
        label={label}
        hint={hint}
        draft={draft}
        onDraft={changeDraft}
        onSend={onSend}
        onSendParts={send}
        mentions={mentions}
        dropFilesRef={dropFilesRef}
        onPastesChange={(hasPastes) => {
          hasPastesRef.current = hasPastes
        }}
        onKeyDown={boxKeys}
      >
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
      </MessageBox>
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


const Turn = memo(function Turn({
  turn,
  parts,
  isNew,
  isReplyNew,
  lit,
  onOpenMention,
  actions,
}: {
  turn: ChatTurn
  parts: SentMessageParts | undefined
  isNew: boolean
  isReplyNew: boolean
  /** When an arrow went to it, so that a second time lights it again. */
  lit: number | null
  onOpenMention: ((mention: MentionItem) => void) | undefined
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
            {parts !== undefined &&
            (parts.pastes.length > 0 || parts.attachments.length > 0 || parts.segments !== undefined) ? (
              <div className="flex flex-col gap-2">
                {(parts.attachments.length > 0 || parts.pastes.length > 0) && (
                  <div className="flex flex-wrap gap-1.5">
                    {parts.attachments.map((attachment) => (
                      <AttachmentChip key={attachment.id} attachment={attachment} />
                    ))}
                    {parts.pastes.map((paste) => (
                      <PasteChip key={paste.id} paste={paste} />
                    ))}
                  </div>
                )}
                {parts.segments !== undefined ? (
                  <div className="whitespace-pre-wrap">
                    {parts.segments.map((segment, index) =>
                      segment.kind === 'text' ? (
                        segment.text
                      ) : (
                        <MentionChip
                          key={`${segment.mention.ref}-${index}`}
                          mention={segment.mention}
                          onOpen={onOpenMention}
                        />
                      ),
                    )}
                  </div>
                ) : (
                  parts.body !== '' && <div className="whitespace-pre-wrap">{parts.body}</div>
                )}
              </div>
            ) : (
              (() => {
                const parsed = parseAttachedNote(turn.mine!)
                if (parsed === null) return turn.mine
                return (
                  <div className="flex flex-col gap-2">
                    <div className="flex flex-wrap gap-1.5">
                      {parsed.attachments.map((item, index) => (
                        <AttachmentChip
                          key={`${item.path}-${index}`}
                          attachment={{ id: `${item.path}-${index}`, name: item.name, kind: item.kind, mimeType: '' }}
                        />
                      ))}
                    </div>
                    {parsed.body !== '' && <div className="whitespace-pre-wrap">{parsed.body}</div>}
                  </div>
                )
              })()
            )}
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
