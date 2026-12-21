// The endpoint card on the Agents page (ts-0211-xg): the controller mounted on the card.
import type { OwnerClient } from '../owner/client.ts'
import { EndpointCard } from './EndpointCard.tsx'
import { useEndpoint } from './useEndpoint.ts'

export function EndpointTab({ owner }: { readonly owner: OwnerClient }) {
  const { controller, state } = useEndpoint(owner)
  return (
    <EndpointCard
      state={state}
      now={Date.now()}
      onReveal={controller.reveal}
      onChoose={controller.choose}
      onRotate={controller.rotate}
      onRefresh={controller.refresh}
    />
  )
}
