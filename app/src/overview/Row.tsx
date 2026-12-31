// A row of the Overview (ts-0566-rw), which opens where it is: the line that is always there, and what is under it while
// it is open. The line of an open row stays in view while its details scroll, so its name and its state do too.
import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'

export interface RowProps {
  readonly name: string
  /** Under the name: a run's model and branch. */
  readonly under: string
  readonly open: boolean
  /** An agent works on it now, so its border moves. */
  readonly works?: boolean
  readonly fromDesk?: boolean
  /** Where it stands. */
  readonly state: ReactNode
  /** How far it is: its steps, its time and its cost. */
  readonly progress?: ReactNode
  /** Whether an agent's `highlight` marked this row. */
  readonly marked?: boolean
  /** Whether a lens dimmed this row because it is not grouped. */
  readonly dimmed?: boolean
  readonly onToggle: () => void
  /** Drawn only while the row is open. */
  readonly children: ReactNode
}

export function Row(props: RowProps) {
  const { name, under, open, works = false, fromDesk = false, state, progress, marked = false, dimmed = false, onToggle, children } = props
  return (
    <article
      aria-label={name}
      data-row={open ? 'open' : 'shut'}
      data-marked={marked ? 'true' : undefined}
      data-dimmed={dimmed ? 'true' : undefined}
      className={cn(
        'scroll-mt-[calc(var(--header-h,0px)+1rem)] rounded-lg border bg-card',
        fromDesk && 'border-primary/50',
        marked && 'ring-2 ring-primary/60',
        dimmed && 'opacity-55',
        open && 'border-ring',
        // Slow here: the page can hold many at once.
        works && 'atwork [--orbit-time:9s]',
      )}
    >
      <h3
        className={cn(
          'rounded-lg bg-card',
          open && 'sticky top-[var(--header-h,0px)] z-10 rounded-b-none border-b',
        )}
      >
        <button
          type="button"
          aria-expanded={open}
          onClick={onToggle}
          className={cn(
            'grid w-full cursor-pointer grid-cols-[0.75rem_minmax(0,1fr)] items-center gap-x-3 gap-y-1',
            'rounded-[inherit] p-3 text-left text-xs font-normal',
            'hover:bg-accent/50 focus-visible:outline-2 focus-visible:outline-ring',
            'lg:grid-cols-[0.75rem_minmax(0,1fr)_minmax(0,1.1fr)_minmax(0,22rem)]',
          )}
        >
          <span aria-hidden="true">{open ? '▾' : '▸'}</span>
          <span className="flex min-w-0 flex-col gap-0.5">
            <span className="line-clamp-2 text-sm font-semibold wrap-anywhere">{name}</span>
            {under === '' ? null : <span className="text-muted-foreground">{under}</span>}
          </span>
          <span className="col-start-2 flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 lg:col-start-auto">{state}</span>
          {progress === undefined ? null : (
            <span className="col-start-2 flex min-w-0 items-center gap-3 text-muted-foreground lg:col-start-auto">
              {progress}
            </span>
          )}
        </button>
      </h3>
      {/* The tab and the row say that it waits, so the heading of its cards is for a screen reader. */}
      {open ? <div className="fold-in flex flex-col gap-4 p-4 [&_#queue-heading]:sr-only">{children}</div> : null}
    </article>
  )
}
