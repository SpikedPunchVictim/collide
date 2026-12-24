// The Desk's session (ts-0459-nj; 0.11, The Desk): one per board, started by the daemon when it is first opened, and
// shown in its terminal. The dock and Comms each draw this, and see the same session.
import { Suspense, lazy, useEffect, useState } from 'react'
import { ListState } from '../components/list-state.tsx'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'

const TerminalPane = lazy(() => import('../runs/TerminalPane.tsx'))

export interface DeskSessionProps {
  readonly owner: OwnerClient
  readonly boardId: string
  /** The height of its terminal. */
  readonly height: string
}

type Desk = { readonly run: string; readonly phase: string }

export function DeskSession({ owner, boardId, height }: DeskSessionProps) {
  const [desk, setDesk] = useState<Desk | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [tries, setTries] = useState(0)

  useEffect(() => {
    let left = false
    setDesk(null)
    setProblem(null)
    owner.rpc('desk.open', { board: boardId }).then(
      ({ run, phase }) => {
        if (!left) setDesk({ run, phase })
      },
      (failure: unknown) => {
        if (!left) setProblem(toOwnerError(failure).message)
      },
    )
    return () => {
      left = true
    }
  }, [owner, boardId, tries])

  const again = () => setTries((n) => n + 1)
  if (problem !== null) {
    return <ListState kind="error" title="The Desk did not open." reason={problem} onRetry={again} />
  }
  const opening = <ListState kind="loading" label="Opening the Desk" />
  if (desk === null) return opening
  return (
    <Suspense fallback={opening}>
      <TerminalPane
        key={`${desk.run}/${desk.phase}/${tries}`}
        owner={owner}
        run={desk.run}
        phase={desk.phase}
        name="The Desk"
        height={height}
        onRetry={again}
      />
    </Suspense>
  )
}
