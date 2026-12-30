// A chip for a long pasted block (ts-0547-lp). Opens to show the full text; in the message box it can also be turned
// back into plain text or taken out.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { Icon } from './Icon.tsx'
import { type FoldedPaste, pasteLabel } from './paste.ts'

export interface PasteChipProps {
  readonly paste: FoldedPaste
  /** Turns the chip back into plain text in the message box. Omitted in sent messages. */
  readonly onUnfold?: () => void
  /** Removes the chip from the message box. Omitted in sent messages. */
  readonly onRemove?: () => void
  readonly className?: string
}

export function PasteChip({ paste, onUnfold, onRemove, className }: PasteChipProps) {
  const [open, setOpen] = useState(false)
  const label = pasteLabel(paste.lines)

  return (
    <div
      role="group"
      aria-label={label}
      className={cn(
        'min-w-0 max-w-full rounded-md border border-border bg-card text-xs text-foreground',
        open ? 'w-full' : 'w-fit',
        className,
      )}
    >
      <div className="flex items-center gap-0.5 px-1 py-0.5">
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen((was) => !was)}
          className="flex min-w-0 cursor-pointer items-center gap-1 rounded-sm px-1.5 py-0.5 text-left font-medium hover:bg-muted focus-visible:outline-2 focus-visible:outline-ring"
        >
          <Icon path={open ? 'M6 9l6 6 6-6' : 'M9 6l6 6-6 6'} />
          <span className="truncate">{label}</span>
        </button>
        {onUnfold !== undefined && (
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label="Turn back into plain text"
            title="Turn back into plain text"
            onMouseDown={(event) => event.preventDefault()}
            onClick={onUnfold}
          >
            <Icon path="M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11" />
          </Button>
        )}
        {onRemove !== undefined && (
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label="Take out"
            title="Take out"
            onMouseDown={(event) => event.preventDefault()}
            onClick={onRemove}
          >
            <Icon path="M18 6 6 18M6 6l12 12" />
          </Button>
        )}
      </div>
      {open && (
        <pre className="max-h-56 overflow-auto border-t border-border bg-code-bg p-2 font-mono text-xs text-code-fg wrap-anywhere whitespace-pre-wrap">
          {paste.text}
        </pre>
      )}
    </div>
  )
}
