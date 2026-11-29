// Mounts the endpoint card's controller (ts-0211-xg): it reads when the tab opens, and reads the status again every
// few seconds while the card is on screen, so a call that came since shows as the last call.
import { useEffect, useMemo, useSyncExternalStore } from 'react'
import type { OwnerClient } from '../owner/client.ts'
import { type EndpointController, type EndpointState, createEndpoint } from './endpoint-controller.ts'

/** How often the card reads the status again, in ms. */
export const STATUS_EVERY_MS = 2_000

export interface UseEndpoint {
  readonly controller: EndpointController
  readonly state: EndpointState
}

export function useEndpoint(owner: OwnerClient): UseEndpoint {
  const controller = useMemo(() => createEndpoint({ owner }), [owner])
  useEffect(() => {
    void controller.load()
    const timer = setInterval(() => void controller.refresh(), STATUS_EVERY_MS)
    return () => clearInterval(timer)
  }, [controller])
  const state = useSyncExternalStore(controller.subscribe, controller.get, controller.get)
  return { controller, state }
}
