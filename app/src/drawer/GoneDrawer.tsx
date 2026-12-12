// What the drawer shows for a target that is no longer on the board (ts-0284-xk): a crumb was clicked whose task was
// deleted or is left out by the view, or the one shown went while it was open. It says so and keeps the path, so a
// person can go on back. It sits in the same box as the drawers (`DrawerShell`).
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { useKeptStore } from '../defaults/mode.ts'
import type { FoldStore } from '../field/folds.ts'
import { DrawerShell } from './Drawer.tsx'
import { HEADING } from './DrawerView.tsx'

export interface GoneViewProps {
  readonly kind: 'task' | 'epic'
  /** The short id of the task, or the short name of the epic, which is all that is left of it. */
  readonly short: string
  readonly onClose: () => void
  /** The path back through the drawer (`Crumbs`), drawn at the top of the header. */
  readonly crumbs?: ReactNode
}

export function GoneView({ kind, short, onClose, crumbs }: GoneViewProps) {
  return (
    <aside
      aria-label={kind === 'epic' ? 'Epic drawer' : 'Task drawer'}
      className={cn(
        'flex h-full max-h-[calc(100vh-1.5rem)] w-full min-w-0 flex-col rounded-lg border bg-card',
        'max-[900px]:max-h-none max-[900px]:rounded-none max-[900px]:shadow-pop',
      )}
    >
      <header className="flex shrink-0 flex-col gap-1.5 border-b px-4 py-3">
        {crumbs}
        <div className="flex items-center gap-2">
          <span className="flex-1" />
          <Button
            variant="ghost"
            size="sm"
            aria-label={kind === 'epic' ? 'Close the epic drawer' : 'Close the task drawer'}
            onClick={onClose}
          >
            Close
          </Button>
        </div>
        <h2 data-drawer-heading tabIndex={-1} className={cn(HEADING, 'font-mono')}>
          {short}
        </h2>
      </header>
      <p role="status" className="px-4 py-3 text-muted-foreground">{`This ${kind} is no longer on the board.`}</p>
    </aside>
  )
}

export interface GoneDrawerProps extends GoneViewProps {
  /** Where the width is kept. The webview's own, unless a test gives another. */
  readonly store?: FoldStore | null
}

export function GoneDrawer({ store, ...view }: GoneDrawerProps) {
  const kept = useKeptStore(store)
  return (
    <DrawerShell store={kept} onClose={view.onClose}>
      <GoneView {...view} />
    </DrawerShell>
  )
}
