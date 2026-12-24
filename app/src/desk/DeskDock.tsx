// The Desk at the foot of every page but Comms, which shows the same session larger (0.11, Comms and the dock).
import { Button } from '@/components/ui/button'
import type { OwnerClient } from '../owner/index.ts'
import { DeskSession } from './DeskSession.tsx'

export interface DeskDockProps {
  readonly owner: OwnerClient
  readonly boardId: string
  readonly onOpenComms: () => void
  readonly onClose: () => void
}

export function DeskDock({ owner, boardId, onOpenComms, onClose }: DeskDockProps) {
  return (
    <aside aria-label="Dock" className="desk-dock sticky bottom-0 z-20 border-t bg-card px-4 py-2 shadow-pop">
      <div className="flex items-center gap-2 pb-2">
        <h2 className="text-sm font-semibold">The Desk</h2>
        <p className="truncate text-xs text-muted-foreground max-md:sr-only">
          Ask it anything about this board. It starts runs for code, and edits none itself.
        </p>
        <span className="flex-1" />
        <Button variant="ghost" size="sm" onClick={onOpenComms}>
          Open in Comms
        </Button>
        <Button variant="ghost" size="sm" onClick={onClose}>
          Close the dock
        </Button>
      </div>
      <DeskSession owner={owner} boardId={boardId} height="h-[min(18rem,40vh)]" />
    </aside>
  )
}
