// The Desk at the foot of every page but Comms, which shows the same session larger (0.11, Comms and the dock).
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import type { OwnerClient } from '../owner/index.ts'
import { DeskSession } from './DeskSession.tsx'

export interface DeskDockProps {
  readonly owner: OwnerClient
  readonly boardId: string
  /** Optional board-view ask control consolidated under the Desk (ts-0572-oa). */
  readonly askSlot?: ReactNode
  /** Human-readable summary of what screen context is shared (ts-0498-hb). */
  readonly sharedContextSummary?: string | null
  readonly includeContext?: boolean
  readonly onToggleContext?: (next: boolean) => void
  /** Words to put in the Desk's input without sending (ts-0462-ap). */
  readonly say?: string | null
  readonly onSaid?: () => void
  readonly onOpenComms: () => void
  readonly onClose: () => void
}

export function DeskDock({
  owner,
  boardId,
  askSlot,
  sharedContextSummary,
  includeContext = true,
  onToggleContext,
  say,
  onSaid,
  onOpenComms,
  onClose,
}: DeskDockProps) {
  return (
    <aside aria-label="Dock" className="desk-dock panel-up border-t bg-card px-4 py-2 shadow-pop">
      <div className="flex flex-wrap items-center gap-2 pb-2">
        <h2 className="text-sm font-semibold">The Desk</h2>
        <p className="truncate text-xs text-muted-foreground max-md:sr-only">
          Ask it anything about this board. It starts runs for code, and edits none itself.
        </p>
        <span className="text-xs text-muted-foreground">Uses your agent&apos;s plan or credit.</span>
        {onToggleContext === undefined || sharedContextSummary == null ? null : (
          <label className="flex cursor-pointer items-center gap-1.5 text-xs text-muted-foreground" title={sharedContextSummary}>
            <input
              type="checkbox"
              checked={includeContext}
              onChange={(e) => onToggleContext(e.target.checked)}
            />
            <span>{sharedContextSummary}</span>
          </label>
        )}
        <span className="flex-1" />
        {askSlot}
        <Button variant="ghost" size="sm" onClick={onOpenComms}>
          Open in Comms
        </Button>
        <Button variant="ghost" size="sm" onClick={onClose}>
          Close the dock
        </Button>
      </div>
      <DeskSession owner={owner} boardId={boardId} height="h-[min(18rem,40vh)]" say={say} onSaid={onSaid} />
    </aside>
  )
}
