// Desk pill and context preview (ts-0498-hb): opens the shared Desk session from the Tasks board row (beside Filters
// and Epics) and lets the person inspect and toggle whether screen context is shared.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { type ScreenContextInput, buildScreenContext, describeSharedContext } from './context.ts'

export interface DeskPillProps {
  readonly contextInput: Omit<ScreenContextInput, 'includeContext'>
  readonly includeContext?: boolean
  readonly onToggleContext?: (next: boolean) => void
  readonly onOpenDesk: () => void
}

export function DeskPill({
  contextInput,
  includeContext: controlledInclude,
  onToggleContext,
  onOpenDesk,
}: DeskPillProps) {
  const [localInclude, setLocalInclude] = useState(true)
  const includeContext = controlledInclude ?? localInclude
  const setIncludeContext = onToggleContext ?? setLocalInclude
  const shared = buildScreenContext({ ...contextInput, includeContext })
  const summary = describeSharedContext(shared)

  return (
    <div className="flex items-center gap-1.5">
      <Button
        type="button"
        variant="outline"
        size="sm"
        title={summary}
        onClick={onOpenDesk}
      >
        Ask the Desk
      </Button>
      <label
        className="flex cursor-pointer items-center gap-1 text-xs text-muted-foreground"
        title={summary}
      >
        <input
          type="checkbox"
          checked={includeContext}
          onChange={(e) => setIncludeContext(e.target.checked)}
        />
        <span>Share view</span>
      </label>
    </div>
  )
}
