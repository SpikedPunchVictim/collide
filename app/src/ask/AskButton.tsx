// The Ask button of the Desk's dock (ts-0572-oa) and the box it opens (ts-0203-xn; note 47 of the board mock). While an ask runs the
// button says so, and a red dot shows on it when an ask failed while the box was shut (note 52).
import { useRef } from 'react'
import { Button } from '@/components/ui/button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { AskBox } from './AskBox.tsx'
import type { AskState } from './model.ts'

export interface AskButtonProps {
  readonly state: AskState
  readonly onOpen: () => void
  readonly onClose: () => void
  readonly onAsk: (request: string) => void
  readonly onCancel: () => void
  /** Shows Settings on its Agents tab. The box is closed first. */
  readonly onOpenAgents: () => void
}

export function AskButton({ state, onOpen, onClose, onAsk, onCancel, onOpenAgents }: AskButtonProps) {
  const running = state.phase === 'run'
  // The box shuts for Agents, and the focus is the Settings page's: the popover must not give it back to the button.
  const leaving = useRef(false)
  const openAgents = () => {
    leaving.current = true
    onClose()
    onOpenAgents()
  }
  return (
    <Popover open={state.open} onOpenChange={(next) => (next ? onOpen() : onClose())}>
      <PopoverTrigger asChild>
        <Button variant="outline" size="sm" title="Ask an agent to show you something on this board">
          {running ? (
            <>
              <span aria-hidden="true" className="size-2 animate-pulse rounded-full bg-c-active" />
              Asking…
            </>
          ) : (
            <>
              <Spark />
              Ask an agent
            </>
          )}
          {state.unread ? (
            <span
              title="The last ask failed"
              role="img"
              aria-label="The last ask failed"
              className="size-2 rounded-full bg-destructive"
            />
          ) : null}
        </Button>
      </PopoverTrigger>
      <PopoverContent
        // The button sits in the dock, at the foot of the window.
        side="top"
        align="end"
        className="max-h-(--radix-popover-content-available-height) w-auto overflow-y-auto p-0"
        onCloseAutoFocus={(event) => {
          if (leaving.current) event.preventDefault()
          leaving.current = false
        }}
      >
        <AskBox state={state} onAsk={onAsk} onCancel={onCancel} onOpenAgents={openAgents} />
      </PopoverContent>
    </Popover>
  )
}

function Spark() {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" className="size-4">
      <path d="M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2.5 2.5M15.5 15.5 18 18M6 18l2.5-2.5M15.5 8.5 18 6" />
    </svg>
  )
}
