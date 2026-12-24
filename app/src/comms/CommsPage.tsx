// Comms: the board's sessions with an agent, the Desk pinned first (0.11, Comms). The other sessions, and each one's
// chat, notes and pins, come with `ts-0411-kt` and the items after it.
import { Badge } from '@/components/ui/badge'
import { ListState } from '../components/list-state.tsx'
import { DeskSession } from '../desk/DeskSession.tsx'
import type { OwnerClient } from '../owner/index.ts'

export function CommsPage({ owner, boardId }: { readonly owner: OwnerClient; readonly boardId: string | null }) {
  if (boardId === null) {
    return <ListState kind="empty" title="No board is open." hint="Open one to talk to its Desk." />
  }
  return (
    <div className="grid items-start gap-4 md:grid-cols-[16rem_1fr]">
      <nav aria-label="Sessions">
        <button
          type="button"
          aria-current="true"
          className="flex w-full items-center gap-2 rounded-lg border bg-primary-soft px-3 py-2 text-left text-sm"
        >
          <span className="font-semibold">The Desk</span>
          <span className="flex-1" />
          <Badge variant="outline">Pinned</Badge>
        </button>
      </nav>
      <section aria-labelledby="session-title" className="flex min-w-0 flex-col gap-3">
        <div>
          <h1 id="session-title" className="text-xl font-semibold">
            The Desk
          </h1>
          <p className="text-sm text-muted-foreground">
            Ask it anything about this board. It starts runs for code, and edits none itself.
          </p>
        </div>
        <DeskSession owner={owner} boardId={boardId} height="h-[max(20rem,calc(100vh-17rem))]" />
      </section>
    </div>
  )
}
