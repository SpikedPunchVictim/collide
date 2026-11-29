// Mounts the Agents page's controller (ts-0210-mz): it reads when the tab opens, and again when the board changes.
import { useEffect, useMemo, useSyncExternalStore } from 'react'
import type { OwnerClient } from '../owner/client.ts'
import { type AgentsController, type AgentsState, createAgents } from './agents-controller.ts'

export interface UseAgents {
  readonly controller: AgentsController
  readonly state: AgentsState
}

export function useAgents(owner: OwnerClient, boardId: string | null, changed: () => void): UseAgents {
  // The board and the callback are read at each call, so the controller outlives a change of either.
  const latest = useMemo(() => ({ board: boardId, changed }), [])
  latest.board = boardId
  latest.changed = changed
  const controller = useMemo(
    () => createAgents({ owner, board: () => latest.board, changed: () => latest.changed() }),
    [owner, latest],
  )
  useEffect(() => {
    void controller.load()
  }, [controller, boardId])
  const state = useSyncExternalStore(controller.subscribe, controller.get, controller.get)
  return { controller, state }
}
