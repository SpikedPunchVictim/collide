// Mounts the ask controller for the window (ts-0203-xn): it listens for the asks' stream while the window lives, and
// when the window is closing or reloading it cancels the ask that runs, since the stream has nobody to go to.
import { useEffect, useMemo, useSyncExternalStore } from 'react'
import type { OwnerClient } from '../owner/client.ts'
import { type AskController, createAsk } from './controller.ts'
import type { AskState } from './model.ts'

export interface UseAsk {
  readonly controller: AskController
  readonly state: AskState
}

export function useAsk(owner: OwnerClient, boardId: string | null): UseAsk {
  // The board is read at each ask, so a window that changes boards keeps one controller.
  const latest = useMemo(() => ({ board: boardId }), [])
  latest.board = boardId
  const controller = useMemo(() => createAsk({ owner, board: () => latest.board }), [owner, latest])
  useEffect(() => {
    let stop: (() => void) | null = null
    let ended = false
    void controller.attach().then((unsubscribe) => {
      if (ended) unsubscribe()
      else stop = unsubscribe
    })
    const closing = () => controller.windowClosing()
    window.addEventListener('pagehide', closing)
    return () => {
      ended = true
      stop?.()
      window.removeEventListener('pagehide', closing)
    }
  }, [controller])
  const state = useSyncExternalStore(controller.subscribe, controller.get, controller.get)
  return { controller, state }
}
