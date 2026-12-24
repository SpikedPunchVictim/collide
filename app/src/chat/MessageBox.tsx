// The box a person writes to an agent in: it opens when it is used, grows with the words, and has a larger view to write
// in. Every chat has it, and so does the output of a run.
import { type KeyboardEvent, type ReactNode, useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { Icon } from './Icon.tsx'

export interface MessageBoxProps {
  /** What the box writes to, for a screen reader. */
  label: string
  /** The words in the empty box. */
  hint: string
  draft: string
  onDraft: (draft: string) => void
  /** Sends the words. The page clears the draft once it has them. */
  onSend: (text: string) => void
  /** Keys the page takes first. One it handled has its default prevented. */
  onKeyDown?: (event: KeyboardEvent<HTMLTextAreaElement>) => void
  /** The page's own controls, at the box's left foot. */
  children?: ReactNode
}

export function MessageBox({ label, hint, draft, onDraft, onSend, onKeyDown, children }: MessageBoxProps) {
  const inputId = useId()
  const inputRef = useRef<HTMLTextAreaElement>(null)
  const [focused, setFocused] = useState(false)
  const [large, setLarge] = useState(false)
  const words = draft.trim()
  const open = focused || large || words !== ''

  const send = () => {
    if (words === '') return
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
  )
}
