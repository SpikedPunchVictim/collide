// The `@` mention picker above the chat message box and the clickable mention chip inside sent messages (ts-0549-mn).
import { useEffect, useRef } from 'react'
import { cn } from '@/lib/utils'
import { Icon } from './Icon.tsx'
import type { MentionItem, MentionKind } from './mentions.ts'

const KIND_LABEL: Record<MentionKind, string> = {
  task: 'Task',
  run: 'Run',
  file: 'File',
}

const KIND_ICON: Record<MentionKind, string> = {
  task: 'M9 11l3 3L22 4M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11',
  run: 'M6 4l14 8-14 8z',
  file: 'M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6',
}

export interface MentionPickerProps {
  readonly id: string
  readonly items: readonly MentionItem[]
  readonly activeIndex: number
  readonly onHighlight: (index: number) => void
  readonly onPick: (item: MentionItem) => void
}

export function MentionPicker({ id, items, activeIndex, onHighlight, onPick }: MentionPickerProps) {
  const optionRefs = useRef<Array<HTMLButtonElement | null>>([])

  useEffect(() => {
    optionRefs.current[activeIndex]?.scrollIntoView({ block: 'nearest' })
  }, [activeIndex])

  return (
    <div
      id={id}
      role="listbox"
      aria-label="Mention a task, run or file"
      onMouseDown={(event) => event.preventDefault()}
      className="absolute right-0 bottom-full left-0 z-20 mb-1.5 max-h-60 overflow-auto rounded-md border border-border bg-card p-1 shadow-pop"
    >
      {items.length === 0 ? (
        <p className="px-2.5 py-2 text-xs text-muted-foreground">No matching tasks, runs or files.</p>
      ) : (
        items.map((item, index) => {
          const active = index === activeIndex
          const secondary = item.detail ?? item.ref
          return (
            <button
              key={`${item.kind}:${item.ref}`}
              ref={(el) => {
                optionRefs.current[index] = el
              }}
              id={`${id}-${index}`}
              type="button"
              role="option"
              aria-selected={active}
              onMouseDown={(event) => event.preventDefault()}
              onMouseEnter={() => onHighlight(index)}
              onClick={() => onPick(item)}
              className={cn(
                'flex w-full min-w-0 cursor-pointer items-center gap-2 rounded-sm px-2 py-1.5 text-left text-sm',
                active ? 'bg-primary-soft text-foreground' : 'text-foreground hover:bg-muted',
              )}
            >
              <span className="shrink-0 text-muted-foreground">
                <Icon path={KIND_ICON[item.kind]} />
              </span>
              <span className="min-w-0 truncate font-medium">{item.name}</span>
              <span className="min-w-0 truncate font-mono text-xs text-muted-foreground">{secondary}</span>
              <span className="ml-auto shrink-0 rounded border border-border px-1.5 py-0.5 text-[11px] leading-none text-muted-foreground">
                {KIND_LABEL[item.kind]}
              </span>
            </button>
          )
        })
      )}
    </div>
  )
}

export interface MentionChipProps {
  readonly mention: MentionItem
  readonly onOpen?: (mention: MentionItem) => void
}

/** Displays a picked mention by name inside a sent message, opening it on press. */
export function MentionChip({ mention, onOpen }: MentionChipProps) {
  const label = `${KIND_LABEL[mention.kind]}: ${mention.name}`
  if (onOpen === undefined) {
    return (
      <span
        data-mention-kind={mention.kind}
        data-mention-ref={mention.ref}
        title={mention.ref}
        className="inline-flex items-baseline rounded bg-background/70 px-1 font-medium text-primary"
      >
        <span aria-hidden="true" className="opacity-70">
          @
        </span>
        {mention.name}
      </span>
    )
  }
  return (
    <button
      type="button"
      data-mention-kind={mention.kind}
      data-mention-ref={mention.ref}
      aria-label={`Open ${label}`}
      title={mention.ref}
      onClick={() => onOpen(mention)}
      className="inline-flex cursor-pointer items-baseline rounded bg-background/70 px-1 font-medium text-primary underline decoration-dotted underline-offset-2 hover:bg-background focus-visible:outline-2 focus-visible:outline-ring"
    >
      <span aria-hidden="true" className="opacity-70">
        @
      </span>
      {mention.name}
    </button>
  )
}
