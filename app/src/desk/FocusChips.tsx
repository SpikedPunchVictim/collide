// Focus-on-feature chip bar for the Tasks page (ts-0498-hb): shows the active Desk focus, why each task belongs,
// and lets the person remove a task, return to the whole board, or undo the last change.
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import type { FocusState } from './focus.ts'

export interface FocusChipsProps {
  readonly focus: FocusState
  readonly onRemove: (key: string) => void
  readonly onClear: () => void
  readonly onUndo: () => void
}

export function FocusChips({ focus, onRemove, onClear, onUndo }: FocusChipsProps) {
  if (focus.label === null && focus.entries.length === 0 && focus.previous === null) return null
  const hasEntries = focus.entries.length > 0
  return (
    <div role="region" aria-label="Desk focus" className="flex flex-wrap items-center gap-2 rounded-md border bg-muted/40 px-3 py-1.5 text-xs">
      {focus.label === null && !hasEntries ? null : (
        <>
          <span className="font-semibold">{`Focus: ${focus.label ?? 'Focused tasks'}`}</span>
          {focus.entries.map((entry) => (
            <Badge key={entry.key} variant="outline" className="flex items-center gap-1 font-normal" title={entry.reason}>
              <span className="font-mono">{entry.key}</span>
              <button
                type="button"
                aria-label={`Remove ${entry.key} from focus`}
                title={`Remove ${entry.key} (${entry.reason})`}
                onClick={() => onRemove(entry.key)}
                className="cursor-pointer rounded px-0.5 text-muted-foreground hover:text-foreground"
              >
                ×
              </button>
            </Badge>
          ))}
          <Button type="button" variant="ghost" size="sm" onClick={onClear}>
            Whole board
          </Button>
        </>
      )}
      {focus.previous === null ? null : (
        <Button type="button" variant="ghost" size="sm" onClick={onUndo}>
          Undo
        </Button>
      )}
    </div>
  )
}
