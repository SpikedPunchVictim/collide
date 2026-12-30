// The Desk's session (ts-0459-nj; 0.11, The Desk): one per board, started by the daemon when it is first opened, and
// shown in its terminal. The dock and Comms each draw this, and see the same session.
import { Suspense, lazy, useCallback, useEffect, useState } from 'react'
import { ListState } from '../components/list-state.tsx'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'

const TerminalPane = lazy(() => import('../runs/TerminalPane.tsx'))

export interface DeskSessionProps {
  readonly owner: OwnerClient
  readonly boardId: string
  /** The height of its terminal. */
  readonly height: string
  /** Words to type into the Desk, unsent, once its terminal is there. */
  readonly say?: string | null
  readonly onSaid?: () => void
}

type Desk = { readonly run: string; readonly phase: string }

export function DeskSession({ owner, boardId, height, say, onSaid }: DeskSessionProps) {
  const open = useCallback(() => owner.rpc('desk.open', { board: boardId }), [owner, boardId])
  return (
    <SessionTerminal
      key={boardId}
      owner={owner}
      open={open}
      name="The Desk"
      height={height}
      say={say}
      onSaid={onSaid}
    />
  )
}

export interface SessionTerminalProps {
  readonly owner: OwnerClient
  /** Starts or finds the session. A new function is another session. */
  readonly open: () => Promise<Desk>
  readonly name: string
  readonly height: string
  /** Words to type into the session, unsent, once its terminal is there. */
  readonly say?: string | null
  readonly onSaid?: () => void
}

/** The terminal of a session the daemon keeps: the Desk, or a planning session (ts-0433-fz). */
export function SessionTerminal({ owner, open, name, height, say, onSaid }: SessionTerminalProps) {
  const [desk, setDesk] = useState<Desk | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [tries, setTries] = useState(0)

  useEffect(() => {
    let left = false
    setDesk(null)
    setProblem(null)
    open().then(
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
  }, [open, tries])

  const again = () => setTries((n) => n + 1)
  if (problem !== null) {
    return <ListState kind="error" title={`${name} did not open.`} reason={problem} onRetry={again} />
  }
  const opening = <ListState kind="loading" label={`Opening ${name.replace(/^The /, 'the ')}`} />
  if (desk === null) return opening
  return (
    <Suspense fallback={opening}>
      <TerminalPane
        key={`${desk.run}/${desk.phase}/${tries}`}
        owner={owner}
        run={desk.run}
        phase={desk.phase}
        name={name}
        height={height}
        onRetry={again}
        say={say}
        onSaid={onSaid}
      />
    </Suspense>
  )
}
