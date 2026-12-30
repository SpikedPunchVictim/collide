// The box a person writes to an agent in: it opens when it is used, grows with the words, and has a larger view to write
// in. Every chat has it, and so does the output of a run.
import {
  type ClipboardEvent,
  type KeyboardEvent,
  type ReactNode,
  useCallback,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { Icon } from './Icon.tsx'
import {
  buildMessage,
  type FoldedPaste,
  lineCount,
  normalizeLines,
  type SentPasteParts,
  shouldFoldPaste,
  unfoldPaste,
} from './paste.ts'
import { PasteChip } from './PasteChip.tsx'

/** What `onSend` may return. Return `false` or a rejected promise to keep unsent paste chips in the box. */
export type SendResult = boolean | void | Promise<boolean | void>

/** True when a value is a thenable/promise. */
export const isPromiseLike = (value: unknown): value is PromiseLike<boolean | void> =>
  value !== null &&
  (typeof value === 'object' || typeof value === 'function') &&
  typeof (value as { then?: unknown }).then === 'function'

export interface MessageBoxProps {
  /** What the box writes to, for a screen reader. */
  label: string
  /** The words in the empty box. */
  hint: string
  draft: string
  onDraft: (draft: string) => void
  /** Sends the words. The page clears the draft once it has them. */
  onSend: (text: string) => SendResult
  /** Sends both the whole text and any folded paste chips, when the parent displays sent chips. */
  onSendParts?: (full: string, parts: SentPasteParts) => SendResult
  /** Reports whether folded paste chips are currently in the box. */
  onPastesChange?: (hasPastes: boolean) => void
  /** Keys the page takes first. One it handled has its default prevented. */
  onKeyDown?: (event: KeyboardEvent<HTMLTextAreaElement>) => void
  /** The page's own controls, at the box's left foot. */
  children?: ReactNode
}

export function MessageBox({
  label,
  hint,
  draft,
  onDraft,
  onSend,
  onSendParts,
  onPastesChange,
  onKeyDown,
  children,
}: MessageBoxProps) {
  const inputId = useId()
  const inputRef = useRef<HTMLTextAreaElement>(null)
  const nextPasteId = useRef(0)
  const pastesRef = useRef<readonly FoldedPaste[]>([])
  const onPastesChangeRef = useRef(onPastesChange)
  onPastesChangeRef.current = onPastesChange
  const awaitingClearRef = useRef<ReadonlySet<string> | null>(null)
  const [focused, setFocused] = useState(false)
  const [large, setLarge] = useState(false)
  const [pastes, setPastes] = useState<readonly FoldedPaste[]>([])
  const message = buildMessage(draft, pastes)
  const hasContent = message.full !== ''
  const open = focused || large || hasContent

  const updatePastes = useCallback(
    (updater: readonly FoldedPaste[] | ((prev: readonly FoldedPaste[]) => readonly FoldedPaste[])) => {
      const next = typeof updater === 'function' ? updater(pastesRef.current) : updater
      pastesRef.current = next
      setPastes(next)
      onPastesChangeRef.current?.(next.length > 0)
    },
    [],
  )

  const clearSent = useCallback(
    (sentIds: ReadonlySet<string>) => {
      if (sentIds.size > 0) updatePastes((prev) => prev.filter((item) => !sentIds.has(item.id)))
      setLarge(false)
    },
    [updatePastes],
  )

  useLayoutEffect(() => {
    if (draft !== '' || awaitingClearRef.current === null) return
    const sentIds = awaitingClearRef.current
    awaitingClearRef.current = null
    clearSent(sentIds)
  }, [draft, clearSent])

  const send = () => {
    if (!hasContent) return
    const sentPastes = pastesRef.current
    const sentIds = new Set(sentPastes.map((item) => item.id))
    const sentDraft = draft
    const parts: SentPasteParts = { body: message.body, pastes: sentPastes }
    let result: SendResult
    try {
      result = onSendParts !== undefined ? onSendParts(message.full, parts) : onSend(message.full)
    } catch {
      return
    }
    if (isPromiseLike(result)) {
      awaitingClearRef.current = null
      void result.then(
        (ok) => {
          if (ok === false) return
          clearSent(sentIds)
        },
        () => {},
      )
    } else if (result === false) {
      awaitingClearRef.current = null
      return
    } else if (result === true || sentDraft === '') {
      awaitingClearRef.current = null
      clearSent(sentIds)
    } else {
      // Void-returning callers clear the draft on accept (synchronously or later). Keep chips until draft clears,
      // unless the user edits the draft or chips first.
      awaitingClearRef.current = sentIds
    }
    inputRef.current?.focus()
  }

  const setBox = (to: boolean) => {
    setLarge(to)
    inputRef.current?.focus()
  }

  const pasted = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    const raw = event.clipboardData.getData('text/plain')
    if (!shouldFoldPaste(raw)) return
    event.preventDefault()
    const text = normalizeLines(raw)
    updatePastes((prev) => [...prev, { id: `p${nextPasteId.current++}`, text, lines: lineCount(text) }])
  }

  const unfold = (paste: FoldedPaste) => {
    awaitingClearRef.current = null
    updatePastes((prev) => prev.filter((item) => item.id !== paste.id))
    onDraft(unfoldPaste(draft, paste))
    inputRef.current?.focus()
  }

  const remove = (id: string) => {
    awaitingClearRef.current = null
    updatePastes((prev) => prev.filter((item) => item.id !== id))
    inputRef.current?.focus()
  }

  const typed = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return
    onKeyDown?.(event)
    if (event.defaultPrevented) return
    if (event.key === 'Escape' && large) {
      event.preventDefault()
      event.stopPropagation()
      setBox(false)
    } else if (event.key === 'Enter' && (event.metaKey || event.ctrlKey || (!large && !event.shiftKey))) {
      event.preventDefault()
      send()
    }
  }

  return (
    <div
      data-chat={large ? 'large' : open ? 'open' : 'small'}
      className="chat-foot flex flex-col gap-1.5 p-3"
    >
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
          if (event.target instanceof Element && event.target.closest('button, textarea, pre') !== null) return
          event.preventDefault()
          inputRef.current?.focus()
        }}
      >
        {pastes.length > 0 && (
          <div className="flex flex-wrap gap-1.5 px-3 pt-2">
            {pastes.map((paste) => (
              <PasteChip
                key={paste.id}
                paste={paste}
                onUnfold={() => unfold(paste)}
                onRemove={() => remove(paste.id)}
              />
            ))}
          </div>
        )}
        <textarea
          ref={inputRef}
          id={inputId}
          rows={1}
          value={draft}
          placeholder={hint}
          onChange={(event) => {
            awaitingClearRef.current = null
            onDraft(event.target.value)
          }}
          onPaste={pasted}
          onKeyDown={typed}
          className="chat-input w-full min-w-0 flex-auto resize-none bg-transparent px-3 pt-2 pb-0.5 text-base outline-none placeholder:text-muted-foreground"
        />
        <div className="flex items-center gap-1 px-1.5 py-1">
          {children}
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
            variant={hasContent ? 'default' : 'outline'}
            size="icon-sm"
            aria-label="Send the message"
            aria-disabled={!hasContent}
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
  )
}
