// A plan's conversation (ts-0433-fz, ts-0544-pc): the planning session's terminal, drawn beside the plan.
import { useCallback, useRef } from 'react'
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
  /** Words to put in the agent's box, unsent, once the terminal is there. */
  readonly say?: string | null
  readonly onSaid?: () => void
}

export function PlanSession({ owner, boardId, proposalKey, words, agent, say, onSaid }: PlanSessionProps) {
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
    <section aria-label="Planning session" className="flex min-h-0 min-w-0 flex-col gap-2 overflow-auto">
      <SessionTerminal owner={owner} open={open} name="The planning session" height="h-[calc(100dvh-17rem)] min-h-72" say={say} onSaid={onSaid} />
      <p className="text-xs text-muted-foreground">What you ask for appears in the agent’s box. Press Enter to send it.</p>
    </section>
  )
}
