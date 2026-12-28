// A planning session beside its proposal (ts-0433-fz): the session's terminal on the left, and on the right what the
// caller draws of the proposal, which follows the board's own updates.
import { type ReactNode, useCallback, useRef } from 'react'
import { Button } from '@/components/ui/button'
import { SessionTerminal } from '../desk/DeskSession.tsx'
import type { OwnerClient } from '../owner/client.ts'
import { tailOf } from '../tasks/model.ts'

export interface PlanSessionProps {
  readonly owner: OwnerClient
  readonly boardId: string
  readonly proposalKey: string
  /** What the person asked for: the first prompt of a new session. */
  readonly words: string
  /** The agent picked for the session (defaults to Claude Code on the daemon). */
  readonly agent?: string
  readonly onBack: () => void
  readonly children: ReactNode
}

export function PlanSession({ owner, boardId, proposalKey, words, agent, onBack, children }: PlanSessionProps) {
  const first = useRef(words)
  const open = useCallback(
    () =>
      owner.rpc('desk.plan', {
        board: boardId,
        proposal: tailOf(proposalKey),
        ...(first.current === '' ? {} : { words: first.current }),
        ...(agent ? { agent } : {}),
      }),
    [owner, boardId, proposalKey, agent],
  )
  return (
    <section aria-label="Planning session" className="flex min-w-0 flex-col gap-2">
      <Button variant="outline" size="sm" className="self-start" onClick={onBack}>
        Back to the plans
      </Button>
      <div className="grid min-w-0 grid-cols-2 gap-3">
        <div aria-label="The session" role="group" className="min-w-0">
          <SessionTerminal owner={owner} open={open} name="The planning session" height="70vh" />
        </div>
        <div aria-label="The proposal" role="group" className="h-[70vh] min-w-0">
          {children}
        </div>
      </div>
    </section>
  )
}
