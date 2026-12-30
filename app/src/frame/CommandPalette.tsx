// The command palette (Stage 9d; ts-0431-nc): a native modal `<dialog>` listing every Stage 6a named action with its
// shortcut, extra app commands (Settings, Daemon log), and matching tasks and runs. Disabled items show why and do
// nothing when clicked or confirmed with Enter.
import { type KeyboardEvent, useEffect, useId, useMemo, useRef, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { cn } from '@/lib/utils'
import {
  type ExtraCommandId,
  type PaletteActionContext,
  type PaletteItem,
  type PaletteRun,
  type PaletteTask,
  buildPaletteItems,
} from './palette.ts'
import type { ActionName } from './actions.ts'

export interface CommandPaletteProps {
  readonly context: PaletteActionContext
  readonly tasks: readonly PaletteTask[]
  readonly runs: readonly PaletteRun[]
  readonly onAction: (name: ActionName) => boolean
  readonly onCommand: (command: ExtraCommandId) => void
  readonly onOpenTask: (key: string) => void
  readonly onOpenRun: (runId: string) => void
  readonly onClosed: () => void
}

export function CommandPalette({
  context,
  tasks,
  runs,
  onAction,
  onCommand,
  onOpenTask,
  onOpenRun,
  onClosed,
}: CommandPaletteProps) {
  const dialogRef = useRef<HTMLDialogElement>(null)
  const inputRef = useRef<HTMLInputElement>(null)
  const listRef = useRef<HTMLUListElement>(null)
  const titleId = useId()
  const listId = useId()
  const [query, setQuery] = useState('')
  const [activeIndex, setActiveIndex] = useState(0)
  const [refused, setRefused] = useState<string | null>(null)

  const items = useMemo(
    () => buildPaletteItems({ query, context, tasks, runs }),
    [query, context, tasks, runs],
  )

  useEffect(() => {
    const dialog = dialogRef.current
    if (dialog !== null && !dialog.open) dialog.showModal()
    inputRef.current?.focus()
  }, [])

  useEffect(() => {
    setActiveIndex(0)
    setRefused(null)
  }, [query])

  useEffect(() => {
    const el = listRef.current?.querySelector<HTMLElement>(`[data-index="${activeIndex}"]`)
    el?.scrollIntoView({ block: 'nearest' })
  }, [activeIndex])

  const close = () => dialogRef.current?.close()

  const choose = (item: PaletteItem) => {
    if (!item.enabled) {
      setRefused(item.disabledReason ?? 'This action is not available right now.')
      return
    }
    if (item.kind === 'action') {
      if (item.name === 'open-palette') {
        inputRef.current?.focus()
        return
      }
      const ran = onAction(item.name)
      if (!ran) {
        setRefused('This action is not available right now.')
        return
      }
      close()
      return
    }
    if (item.kind === 'command') {
      close()
      onCommand(item.command)
      return
    }
    if (item.kind === 'task') {
      close()
      onOpenTask(item.key)
      return
    }
    close()
    onOpenRun(item.runId)
  }

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'ArrowDown') {
      event.preventDefault()
      if (items.length > 0) setActiveIndex((i) => (i + 1) % items.length)
    } else if (event.key === 'ArrowUp') {
      event.preventDefault()
      if (items.length > 0) setActiveIndex((i) => (i - 1 + items.length) % items.length)
    } else if (event.key === 'Enter') {
      const current = items[activeIndex]
      if (current !== undefined) {
        event.preventDefault()
        choose(current)
      }
    }
  }

  const activeItem = items[activeIndex]

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      onClose={onClosed}
      onClick={(event) => {
        if (event.target === dialogRef.current) close()
      }}
      className="dialog-in m-auto mt-16 w-[min(42rem,calc(100vw-2rem))] rounded-lg border bg-card p-0 text-sm text-card-foreground shadow-modal backdrop:bg-overlay"
    >
      <div className="flex flex-col" onKeyDown={onKeyDown}>
        <div className="flex items-center gap-2 border-b px-3 py-2.5">
          <h2 id={titleId} className="sr-only">
            Command palette
          </h2>
          <Input
            ref={inputRef}
            type="search"
            role="combobox"
            aria-expanded="true"
            aria-controls={listId}
            aria-activedescendant={activeItem === undefined ? undefined : `${listId}-${activeIndex}`}
            aria-label="Search actions, tasks, and runs"
            placeholder="Type an action, task id or title, or run id…"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            className="border-0 shadow-none focus-visible:ring-0"
          />
          <Button type="button" variant="ghost" size="sm" onClick={close}>
            Close
          </Button>
        </div>

        {refused === null ? null : (
          <p role="alert" className="border-b bg-muted/40 px-3 py-1.5 text-xs text-muted-foreground">
            {refused}
          </p>
        )}

        {items.length === 0 ? (
          <p className="px-4 py-6 text-center text-sm text-muted-foreground">No matching actions, tasks, or runs.</p>
        ) : (
          <ul
            ref={listRef}
            id={listId}
            role="listbox"
            aria-label="Palette results"
            className="max-h-96 overflow-y-auto p-1.5"
          >
            {items.map((item, index) => {
              const selected = index === activeIndex
              return (
                <li
                  key={item.id}
                  id={`${listId}-${index}`}
                  data-index={index}
                  data-palette-id={item.id}
                  role="option"
                  aria-selected={selected}
                  aria-disabled={!item.enabled}
                  onMouseEnter={() => setActiveIndex(index)}
                  onClick={() => choose(item)}
                  className={cn(
                    'flex cursor-pointer items-center justify-between gap-3 rounded-md px-3 py-2 text-left',
                    selected && 'bg-accent text-accent-foreground',
                    !item.enabled && 'cursor-not-allowed opacity-60',
                  )}
                >
                  <ItemBody item={item} />
                </li>
              )
            })}
          </ul>
        )}
      </div>
    </dialog>
  )
}

function ItemBody({ item }: { readonly item: PaletteItem }) {
  if (item.kind === 'action') {
    return (
      <>
        <div className="min-w-0 flex-1">
          <div className="truncate font-medium">{item.label}</div>
          <div className="truncate text-xs text-muted-foreground">
            <span>{item.group}</span>
            {' · '}
            <span className="font-mono">{item.name}</span>
            {item.disabledReason === null ? null : ` · ${item.disabledReason}`}
          </div>
        </div>
        <kbd className="shrink-0 rounded border bg-muted px-1.5 py-0.5 font-mono text-2xs text-muted-foreground">
          {item.shortcut}
        </kbd>
      </>
    )
  }
  if (item.kind === 'command') {
    return (
      <>
        <div className="min-w-0 flex-1">
          <div className="truncate font-medium">{item.label}</div>
          <div className="truncate text-xs text-muted-foreground">{item.group}</div>
        </div>
        <Badge variant="outline">App</Badge>
      </>
    )
  }
  if (item.kind === 'task') {
    return (
      <>
        <div className="min-w-0 flex-1">
          <div className="truncate font-medium">{item.title}</div>
          <div className="truncate text-xs text-muted-foreground">
            <span className="font-mono">{item.shortId}</span>
            {' · '}
            <span>{item.status}</span>
            {item.disabledReason === null ? null : ` · ${item.disabledReason}`}
          </div>
        </div>
        <Badge variant="secondary">Task</Badge>
      </>
    )
  }
  return (
    <>
      <div className="min-w-0 flex-1">
        <div className="truncate font-medium">{item.title ?? item.taskKey ?? item.workflow}</div>
        <div className="truncate text-xs text-muted-foreground">
          <span className="font-mono">{item.runId}</span>
          {item.taskKey === null ? null : (
            <>
              {' · '}
              <span className="font-mono">{item.taskKey}</span>
            </>
          )}
          {' · '}
          <span>{item.state}</span>
        </div>
      </div>
      <Badge variant="outline">Run</Badge>
    </>
  )
}
