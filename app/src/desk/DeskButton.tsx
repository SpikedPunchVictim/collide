// The top bar's one button for asking an agent (ts-0572-oa). The Ask box lives in the dock, so what an ask says about
// itself while the dock is shut shows here: that it runs, and that it failed.
import { Button } from '@/components/ui/button'
import type { AskState } from '../ask/model.ts'

export interface DeskButtonProps {
  readonly open: boolean
  readonly ask: Pick<AskState, 'phase' | 'unread'>
  readonly onToggle: () => void
}

export function DeskButton({ open, ask, onToggle }: DeskButtonProps) {
  return (
    <Button
      variant={open ? 'secondary' : 'ghost'}
      size="sm"
      aria-expanded={open}
      title="Talk to the Desk about this board, or ask an agent to change what it shows"
      onClick={onToggle}
    >
      The Desk
      {ask.phase === 'run' ? (
        <span
          title="An ask is running"
          role="img"
          aria-label="An ask is running"
          className="ml-1 size-2 animate-pulse rounded-full bg-c-active"
        />
      ) : null}
      {ask.unread ? (
        <span
          title="The last board ask failed"
          role="img"
          aria-label="The last board ask failed"
          className="ml-1 size-2 rounded-full bg-destructive"
        />
      ) : null}
    </Button>
  )
}
