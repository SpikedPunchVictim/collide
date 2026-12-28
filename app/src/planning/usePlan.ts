// Plan… carried out (ts-0433-fz): for an epic, a draft proposal is made in the private root, which is in no
// repository, and then shown with its session.
import { useCallback, useRef, useState } from 'react'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import { tailOf } from '../tasks/model.ts'
import { type PlanTarget, planTitle } from './session.ts'

export function usePlan(owner: OwnerClient, boardId: string | null) {
  const [open, setOpen] = useState<{
    readonly board: string
    readonly key: string
    readonly words: string
    readonly agent?: string
  } | null>(null)
  const [starting, setStarting] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  // One plan at a time: a second click before the first write answers would make a second proposal.
  const busy = useRef(false)
  const start = useCallback(
    (target: PlanTarget) => {
      if (boardId === null || busy.current) return
      setProblem(null)
      if (target.kind === 'proposal') {
        setOpen({ board: boardId, key: target.key, words: '', ...(target.agent ? { agent: target.agent } : {}) })
        return
      }
      busy.current = true
      setStarting(true)
      owner
        .rpc('task.create', {
          board: boardId,
          kind: 'proposal',
          epic: tailOf(target.epic),
          root: 'private',
          title: planTitle(target.words, target.title),
        })
        .then(
          ({ result }) => {
            const key = result?.outcome === 'ok' ? result.task.key : undefined
            if (key === undefined) setProblem('the proposal was not written, because the checkout is busy')
            else setOpen({ board: boardId, key, words: target.words, ...(target.agent ? { agent: target.agent } : {}) })
          },
          (failure: unknown) => setProblem(toOwnerError(failure).message),
        )
        .finally(() => {
          busy.current = false
          setStarting(false)
        })
    },
    [owner, boardId],
  )
  const close = useCallback(() => setOpen(null), [])
  const here = open !== null && open.board === boardId ? open : null
  return {
    open: here?.key ?? null,
    words: here?.words ?? '',
    agent: here?.agent,
    starting,
    problem,
    start,
    close,
  }
}
