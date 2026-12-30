// What the drawer reads from the owner (ts-0184-hv): `task.get` for the one task, read again whenever the Tasks page's
// own read changed (`stamp`), so the drawer follows the files as the board does, with no second subscription.
import { useEffect, useState } from 'react'
import type { OwnerClient } from '../owner/client.ts'
import type { Bodies } from './decisions.ts'
import type { Got } from './types.ts'

export interface TaskGet {
  /** What the last read of this task gave. Null until the first read of it, and never another task's. */
  readonly got: Got | null
  /** The words of the last read if it failed. A task that was read stays shown as it was. */
  readonly problem: string | null
}

interface Held extends TaskGet {
  readonly boardId: string
  readonly key: string
}

const words = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure))

export function useTaskGet(
  owner: OwnerClient,
  boardId: string,
  key: string,
  stamp: number | null,
  refresh = 0,
): TaskGet {
  const [held, setHeld] = useState<Held | null>(null)
  useEffect(() => {
    let current = true
    owner.rpc('task.get', { board: boardId, id: key }).then(
      (got) => current && setHeld({ boardId, key, got, problem: null }),
      (failure) =>
        current &&
        setHeld((before) => ({
          boardId,
          key,
          got: before?.boardId === boardId && before.key === key ? before.got : null,
          problem: words(failure),
        })),
    )
    return () => {
      current = false
    }
  }, [owner, boardId, key, stamp, refresh])
  return held !== null && held.boardId === boardId && held.key === key
    ? { got: held.got, problem: held.problem }
    : { got: null, problem: null }
}

/**
 * The bodies of the questions a task's decisions show the answers of, read with one `task.bodies`. An id the daemon
 * gave no body for has null. Nothing is asked for no key.
 */
export async function readDecisionBodies(
  owner: OwnerClient,
  boardId: string,
  keys: readonly string[],
): Promise<Bodies> {
  if (keys.length === 0) return new Map()
  const { bodies } = await owner.rpc('task.bodies', { board: boardId, ids: [...keys] })
  return new Map(keys.map((key) => [key, bodies.find((each) => each.id === key)?.body ?? null] as const))
}

interface HeldBodies {
  readonly boardId: string
  readonly bodies: Bodies
}

/**
 * The answers of a task's decisions, read again whenever the Tasks page's own read changed (`stamp`), as the task is.
 * Null until the first read, and for no key. A failed read leaves what was read, and a decision with none says so.
 */
export function useDecisionBodies(
  owner: OwnerClient,
  boardId: string,
  keys: readonly string[],
  stamp: number | null,
): Bodies | null {
  const [held, setHeld] = useState<HeldBodies | null>(null)
  const wanted = keys.join('\n')
  useEffect(() => {
    if (wanted === '') return
    let current = true
    readDecisionBodies(owner, boardId, wanted.split('\n')).then(
      (bodies) => current && setHeld({ boardId, bodies }),
      // The answers stay as they were, and a decision never read says that no text is written.
      () => current && setHeld((before) => before ?? { boardId, bodies: new Map(keys.map((key) => [key, null])) }),
    )
    return () => {
      current = false
    }
    // `keys` is read through `wanted`, which holds the same ids.
  }, [owner, boardId, wanted, stamp])
  return held !== null && held.boardId === boardId ? held.bodies : null
}
