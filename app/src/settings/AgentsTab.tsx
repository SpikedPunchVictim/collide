// The Agents tab of Settings (ts-0210-mz): the controller mounted on the panel. A change written here is a call of its
// own; `onChanged` lets the page read its other tabs again.
import type { OwnerClient } from '../owner/client.ts'
import { AgentsPanel } from './AgentsPanel.tsx'
import { useAgents } from './useAgents.ts'

export interface AgentsTabProps {
  readonly owner: OwnerClient
  readonly boardId: string | null
  readonly onChanged: () => void
}

export function AgentsTab({ owner, boardId, onChanged }: AgentsTabProps) {
  const { controller, state } = useAgents(owner, boardId, onChanged)
  return (
    <AgentsPanel
      state={state}
      now={Date.now()}
      onTest={(id) => void controller.test(id)}
      onPick={(id) => void controller.pick(id)}
      onSetField={controller.setField}
      onAcknowledge={controller.acknowledge}
      onRemove={controller.remove}
      onAdd={controller.add}
    />
  )
}
