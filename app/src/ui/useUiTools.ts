// Mounts the window's answer to the endpoint (`serve.ts`) for as long as the window lives.
import { useEffect, useRef } from 'react'
import type { OwnerClient } from '../owner/client.ts'
import { type ToolsView, serveTools } from './serve.ts'
import type { UiStore } from './store.ts'

export function useUiTools(owner: OwnerClient, store: UiStore, view: ToolsView): void {
  const latest = useRef(view)
  latest.current = view
  useEffect(() => {
    let stop: (() => void) | null = null
    let ended = false
    void serveTools(owner, store, () => latest.current).then((unsubscribe) => {
      if (ended) unsubscribe()
      else stop = unsubscribe
    })
    return () => {
      ended = true
      stop?.()
    }
  }, [owner, store])
}
