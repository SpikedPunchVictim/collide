// Floating Filters and Epics pills (ts-0494-tf): sit inline at the left of the Tasks board's own row so nothing
// stacks above the tasks. Pointing opens a panel over the board (200 ms leave delay); clicking pins it open until
// Escape or a click outside. Escape returns focus to the pill.
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'

export type PillPanel = 'filters' | 'epics' | null

export interface FilterEpicsPillsProps {
  readonly filterCount: number
  readonly epicCount: number
  readonly hasEpics: boolean
  readonly filtersPanel: ReactNode
  readonly epicsPanel: ReactNode
  /** Keyboard shortcut trigger: increments to open Filters and focus its search input. */
  readonly openFiltersSignal?: number
}

const LEAVE_DELAY_MS = 200

export function FilterEpicsPills({
  filterCount,
  epicCount,
  hasEpics,
  filtersPanel,
  epicsPanel,
  openFiltersSignal = 0,
}: FilterEpicsPillsProps) {
  const [open, setOpen] = useState<PillPanel>(null)
  const [pinned, setPinned] = useState(false)
  const rootRef = useRef<HTMLDivElement>(null)
  const filtersBtnRef = useRef<HTMLButtonElement>(null)
  const epicsBtnRef = useRef<HTMLButtonElement>(null)
  const leaveTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const lastSignal = useRef(openFiltersSignal)

  const clearLeave = () => {
    if (leaveTimer.current !== null) {
      clearTimeout(leaveTimer.current)
      leaveTimer.current = null
    }
  }

  const scheduleLeave = () => {
    if (pinned) return
    clearLeave()
    leaveTimer.current = setTimeout(() => {
      setOpen(null)
      leaveTimer.current = null
    }, LEAVE_DELAY_MS)
  }

  const close = (restoreFocus: boolean) => {
    const prev = open
    clearLeave()
    setOpen(null)
    setPinned(false)
    if (restoreFocus) {
      if (prev === 'epics') epicsBtnRef.current?.focus()
      else filtersBtnRef.current?.focus()
    }
  }
  const closeRef = useRef(close)
  closeRef.current = close

  useEffect(() => {
    if (openFiltersSignal === lastSignal.current) return
    lastSignal.current = openFiltersSignal
    clearLeave()
    setOpen('filters')
    setPinned(true)
    const raf = requestAnimationFrame(() => {
      const search = rootRef.current?.querySelector<HTMLElement>('input[type="search"]')
      if (search !== null && search !== undefined) {
        search.focus()
      } else {
        window.dispatchEvent(new KeyboardEvent('keydown', { key: '/', bubbles: true }))
      }
    })
    return () => cancelAnimationFrame(raf)
  }, [openFiltersSignal])

  useEffect(() => {
    if (open === null) return
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation()
        closeRef.current(true)
      }
    }
    const onDown = (event: MouseEvent) => {
      if (rootRef.current !== null && !rootRef.current.contains(event.target as Node)) {
        closeRef.current(false)
      }
    }
    window.addEventListener('keydown', onKey, true)
    window.addEventListener('mousedown', onDown)
    return () => {
      window.removeEventListener('keydown', onKey, true)
      window.removeEventListener('mousedown', onDown)
    }
  }, [open])

  useEffect(() => () => clearLeave(), [])

  const toggle = (which: 'filters' | 'epics') => {
    clearLeave()
    if (open === which && pinned) {
      setOpen(null)
      setPinned(false)
    } else {
      setOpen(which)
      setPinned(true)
    }
  }

  const hover = (which: 'filters' | 'epics') => {
    clearLeave()
    if (!pinned) setOpen(which)
  }

  return (
    <div
      ref={rootRef}
      className="relative flex items-center gap-1.5"
      onMouseEnter={clearLeave}
      onMouseLeave={scheduleLeave}
    >
      <Button
        ref={filtersBtnRef}
        type="button"
        variant={open === 'filters' ? 'secondary' : 'outline'}
        size="sm"
        aria-expanded={open === 'filters'}
        onMouseEnter={() => hover('filters')}
        onClick={() => toggle('filters')}
      >
        Filters
        {filterCount === 0 ? null : (
          <Badge variant="secondary" className="ml-1 text-xs">
            {filterCount}
          </Badge>
        )}
      </Button>
      {hasEpics ? (
        <Button
          ref={epicsBtnRef}
          type="button"
          variant={open === 'epics' ? 'secondary' : 'outline'}
          size="sm"
          aria-expanded={open === 'epics'}
          onMouseEnter={() => hover('epics')}
          onClick={() => toggle('epics')}
        >
          Epics
          {epicCount === 0 ? null : (
            <Badge variant="secondary" className="ml-1 text-xs">
              {epicCount}
            </Badge>
          )}
        </Button>
      ) : null}
      {open === null ? null : (
        <div
          key={open}
          role="dialog"
          aria-label={open === 'filters' ? 'Filters panel' : 'Epics panel'}
          className={cn(
            'drawer-in absolute top-full left-0 z-30 mt-1 max-h-[70vh] w-[min(92vw,42rem)] overflow-y-auto',
            'rounded-lg border bg-card p-3 shadow-pop',
          )}
        >
          {open === 'filters' ? filtersPanel : epicsPanel}
        </div>
      )}
    </div>
  )
}
