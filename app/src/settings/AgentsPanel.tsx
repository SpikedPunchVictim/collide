// The Agents page, drawn (ts-0210-mz; 0.7, Agent entries and Test this agent): the page's words, the choice of the ask
// agent, a card for each entry, and the windows that add, remove and acknowledge. It holds only which window is open;
// `AgentsTab` gives it the controller's state and calls, and a test gives it fixed ones.
import { ListState } from '../components/list-state.tsx'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { NativeSelect } from '@/components/ui/native-select'
import { TooltipProvider } from '@/components/ui/tooltip'
import { AddAgentWindow } from './AddAgentWindow.tsx'
import { AgentCard } from './AgentCard.tsx'
import { ConfirmWindow } from './ConfirmWindow.tsx'
import type { AgentsState, NewAgent } from './agents-controller.ts'
import { agentCards, askChoices } from './agents-model.ts'

export interface AgentsPanelProps {
  readonly state: AgentsState
  /** The window's clock, in ms. */
  readonly now: number
  readonly onTest: (id: string) => void
  readonly onPick: (id: string) => void
  readonly onSetField: (id: string, field: string, value: unknown) => Promise<boolean>
  /** Gives the daemon's words when it was refused, or null. */
  readonly onAcknowledge: (id: string) => Promise<string | null>
  readonly onRemove: (id: string) => Promise<string | null>
  readonly onAdd: (agent: NewAgent) => Promise<string | null>
  /** Reads the agents and their usage again: the Retry of a read that failed (ts-0310-dt). */
  readonly onReload?: () => Promise<void>
  /** How long the first read runs before its loading bars are drawn; a test passes 0. */
  readonly loadingDelayMs?: number
}

type Open =
  | { readonly window: 'add' }
  | { readonly window: 'acknowledge'; readonly id: string }
  | { readonly window: 'remove'; readonly id: string }

export function AgentsPanel(props: AgentsPanelProps) {
  const { state, now, onTest, onPick, onSetField, onAcknowledge, onRemove, onAdd, onReload } = props
  const [open, setOpen] = useState<Open | null>(null)
  const { data } = state
  if (data === null) {
    if (state.phase === 'failed') {
      return (
        <ListState
          kind="error"
          title="The agents could not be read."
          reason={state.error ?? ''}
          onRetry={onReload === undefined ? undefined : () => void onReload()}
        />
      )
    }
    return <ListState kind="loading" label="Loading the agents" delayMs={props.loadingDelayMs} />
  }
  const cards = agentCards({ ...data, now })
  const choices = askChoices(cards)
  const close = () => setOpen(null)
  return (
    <TooltipProvider>
    <div className="flex flex-col gap-4">
      <p className="text-muted-foreground">
        The agents Collide can ask. Each one reads, and changes only what this window shows: none writes a file or
        starts a run. They live in your own settings. This repo&apos;s file may set only a budget and a timeout for
        every ask.
      </p>
      {state.usageError === null ? null : (
        <ListState
          kind="error"
          title="Collide could not read the usage and the tests."
          reason={state.usageError}
          onRetry={onReload === undefined ? undefined : () => void onReload()}
        />
      )}
      <div className="flex flex-wrap items-center gap-2">
        <label htmlFor="ask-agent">The Ask box uses</label>
        <NativeSelect
          id="ask-agent"
          className="w-auto"
          value={data.askAgent ?? ''}
          onChange={(event) => onPick(event.target.value)}
        >
          {choices.map((choice) => (
            <option key={choice.id} value={choice.id}>
              {choice.label}
            </option>
          ))}
        </NativeSelect>
      </div>
      {state.pickRefusal === null ? null : (
        <p role="alert" className="whitespace-pre-wrap text-destructive">
          {state.pickRefusal}
        </p>
      )}
      {state.said === null ? null : <p role="status">{state.said}</p>}
      {cards.map((card) => (
        <AgentCard
          key={card.id}
          card={card}
          versions={data.versions}
          now={now}
          testing={state.testing}
          testError={state.testErrors[card.id] ?? null}
          refused={state.refused}
          onTest={onTest}
          onSetField={onSetField}
          onAcknowledge={(id) => setOpen({ window: 'acknowledge', id })}
          onRemove={(id) => setOpen({ window: 'remove', id })}
        />
      ))}
      <div>
        <Button type="button" variant="outline" onClick={() => setOpen({ window: 'add' })}>
          Add an agent…
        </Button>
      </div>
      {open?.window === 'add' ? <AddAgentWindow onAdd={onAdd} onClosed={close} /> : null}
      {open?.window === 'acknowledge' ? (
        <ConfirmWindow
          title={`Use ${open.id} though it is not confined?`}
          confirm="Acknowledge the warning"
          onConfirm={() => onAcknowledge(open.id)}
          onClosed={close}
        >
          <p>
            Its own settings let it write files and run commands. Collide tells it to only read, and cannot stop it for
            an ACP agent.
          </p>
          <ul className="list-disc pl-5">
            <li>It gets no task body from a source you have not trusted.</li>
            <li>The Ask box warns while it is in use.</li>
            <li>Your acknowledgement is kept with the agent, in your settings.</li>
            <li>To confine it, change its own permission settings, then test it again.</li>
          </ul>
        </ConfirmWindow>
      ) : null}
      {open?.window === 'remove' ? (
        <ConfirmWindow
          title={`Remove ${open.id}?`}
          confirm="Remove the agent"
          onConfirm={() => onRemove(open.id)}
          onClosed={close}
        >
          <p>
            Its entry is deleted from your own settings. The asks it already answered are kept.
          </p>
        </ConfirmWindow>
      ) : null}
    </div>
    </TooltipProvider>
  )
}
