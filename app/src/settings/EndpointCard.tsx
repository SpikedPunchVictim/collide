// The endpoint card of the Agents page (ts-0211-xg; 0.7, Endpoint card and Snippets for external clients; note 57 of
// the board mock): the address an agent calls, whether a window is connected, the last call, the clients seen, a port
// in use with its text, the token masked with Reveal, Copy and Rotate, and the snippets to paste into a client you run.
// It holds only whether the Rotate window is open; `EndpointTab` gives it the controller's state and calls, and a test
// gives it fixed ones. A client's name and a tool's name are the client's own text and are drawn as text, marked
// unverified.
import { ListState } from '../components/list-state.tsx'
import { useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { CopyButton } from '../firstrun/CopyButton.tsx'
import { ConfirmWindow } from './ConfirmWindow.tsx'
import type { EndpointState } from './endpoint-controller.ts'
import { clientName, lastCallWords, lastSeenWords, rotateClients } from './endpoint-model.ts'
import { SNIPPETS, type SnippetKind, maskToken, snippet } from './endpoint-snippets.ts'

export interface EndpointCardProps {
  readonly state: EndpointState
  /** The window's clock, in ms. */
  readonly now: number
  readonly onReveal: (on: boolean) => void
  readonly onChoose: (kind: SnippetKind) => void
  /** Rotates the token. Gives the shell's words when it was refused, or null. */
  readonly onRotate: () => Promise<string | null>
  /** Reads the status again: the Retry of a status read that failed (ts-0310-dt). */
  readonly onRefresh?: () => Promise<void>
  /** How long the first read runs before its loading bars are drawn; a test passes 0. */
  readonly loadingDelayMs?: number
}

export const NOTE_WORDS =
  "A snippet you paste puts this token in that client's own settings file, which Collide does not control. " +
  "Collide writes to no agent's configuration. If that file leaks, rotate the token."

const LABEL = 'text-muted-foreground'

export function EndpointCard({ state, now, onReveal, onChoose, onRotate, onRefresh, loadingDelayMs }: EndpointCardProps) {
  const [rotating, setRotating] = useState(false)
  const { status, token, url } = state
  const clients = status?.clients ?? []
  return (
    <section className="flex flex-col gap-3">
      <h2 className="text-lg font-semibold">Collide&apos;s endpoint</h2>
      <Card className="flex flex-col gap-3 p-4" aria-label="Collide's endpoint">
        <p className="text-muted-foreground">
          Where an agent calls Collide&apos;s five tools. It listens on this Mac only, and every call needs a token.
        </p>
        {state.phase === 'loading' ? (
          <ListState kind="loading" label="Loading the endpoint" delayMs={loadingDelayMs} />
        ) : null}
        {status?.problem == null ? null : (
          <p role="alert" className="whitespace-pre-wrap text-destructive">
            {status.problem}
          </p>
        )}
        {state.statusError === null ? null : (
          <ListState
            kind="error"
            title="Collide could not read the endpoint's status."
            reason={state.statusError}
            onRetry={onRefresh === undefined ? undefined : () => void onRefresh()}
          />
        )}
        <dl className="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1">
          {url === null ? null : (
            <>
              <dt className={LABEL}>Address</dt>
              <dd>
                <code className="break-all">{url}</code>
              </dd>
            </>
          )}
          {status === null ? null : (
            <>
              <dt className={LABEL}>Window</dt>
              <dd>
                {status.window ? (
                  <Badge>Connected: this window</Badge>
                ) : (
                  <Badge variant="secondary">No window is open</Badge>
                )}
              </dd>
              <dt className={LABEL}>Last call</dt>
              <dd>{status.lastCall == null ? 'No call yet' : lastCallWords(status.lastCall, now)}</dd>
            </>
          )}
          {token === null ? null : (
            <>
              <dt className={LABEL}>Token</dt>
              <dd>
                <code className="break-all">{state.revealed ? token : maskToken(token)}</code>
              </dd>
            </>
          )}
        </dl>
        {state.tokenError === null ? null : (
          <p role="alert" className="whitespace-pre-wrap text-destructive">
            {state.tokenError}
          </p>
        )}
        {token === null ? null : (
          <>
            <div className="flex flex-wrap items-center gap-2">
              <Button type="button" variant="outline" size="sm" onClick={() => onReveal(!state.revealed)}>
                {state.revealed ? 'Hide the token' : 'Reveal the token'}
              </Button>
              <CopyButton text={token} words="Copy the token" />
              <Button type="button" variant="outline" size="sm" onClick={() => setRotating(true)}>
                Rotate the token…
              </Button>
            </div>
            <p className="rounded-md border p-3">{NOTE_WORDS}</p>
            {state.said === null ? null : <p>{state.said}</p>}
          </>
        )}
        <h3 className="text-base font-semibold">Connect a client you run</h3>
        {token === null || url === null ? (
          <p className="text-muted-foreground">No snippet until the endpoint listens.</p>
        ) : (
          <Snippets state={state} token={token} url={url} onChoose={onChoose} />
        )}
        <h3 className="text-base font-semibold">Clients seen</h3>
        {clients.length === 0 ? (
          <ListState
            kind="empty"
            title="No client has called yet."
            hint="A client shows here once it calls the endpoint with the token."
          />
        ) : (
          <table className="w-full text-left">
            <caption className="sr-only">The clients that called the endpoint, by the name each gave</caption>
            <tbody>
              {clients.map((client) => (
                <tr key={`${client.name}\n${client.version ?? ''}`}>
                  <th scope="row" className="break-all font-medium">
                    {clientName(client)}
                  </th>
                  <td>
                    <Badge variant="outline">the name it gave; unverified</Badge>
                  </td>
                  <td>{lastSeenWords(client, now)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>
      {rotating ? (
        <ConfirmWindow
          title="Rotate the endpoint token?"
          confirm="Rotate the token"
          onConfirm={onRotate}
          onClosed={() => setRotating(false)}
        >
          <p>
            The old token stops working at once. A client you pasted a snippet into stops working until you paste the
            new one.
          </p>
          {clients.length === 0 ? (
            <p>No client has called yet.</p>
          ) : (
            <>
              <p>These clients called, by the name each gave:</p>
              <ul className="list-disc pl-5">
                {rotateClients(clients, now).map((line) => (
                  <li key={line} className="break-all">
                    {line}
                  </li>
                ))}
              </ul>
            </>
          )}
          <p className="text-muted-foreground">Asks from Collide are not affected: each ask gets its own token.</p>
        </ConfirmWindow>
      ) : null}
    </section>
  )
}

function Snippets(props: {
  readonly state: EndpointState
  readonly token: string
  readonly url: string
  readonly onChoose: (kind: SnippetKind) => void
}) {
  const { state, token, url, onChoose } = props
  const shown = snippet(state.snippet, url, state.revealed ? token : maskToken(token))
  return (
    <>
      <p className="text-muted-foreground">
        Made from this address and token. Collide writes to no client&apos;s settings: you paste it.
      </p>
      <div role="group" aria-label="Snippet for" className="flex flex-wrap gap-2">
        {SNIPPETS.map(({ kind, label }) => (
          <Button
            key={kind}
            type="button"
            size="sm"
            variant={state.snippet === kind ? 'secondary' : 'outline'}
            aria-pressed={state.snippet === kind}
            onClick={() => onChoose(kind)}
          >
            {label}
          </Button>
        ))}
      </div>
      {state.snippet === 'url' ? (
        <p className="text-muted-foreground">
          For a client that cannot send headers: the token is the last part of the address.
        </p>
      ) : null}
      <pre
        aria-label={`The ${SNIPPETS.find((each) => each.kind === state.snippet)?.label} snippet`}
        tabIndex={0}
        className="whitespace-pre-wrap break-all rounded-md bg-muted p-3 font-mono text-xs"
      >
        {shown}
      </pre>
      <div>
        <CopyButton
          text={snippet(state.snippet, url, token)}
          words="Copy the snippet"
          label="Copy the snippet, with the token in it"
        />
      </div>
    </>
  )
}
