// What the page shows of a guarded run (Stage 3e; ts-0254-dc): why a call asks, the card for a host the run wants, and
// the hosts the run may reach, from Claude's sandbox and its proxy. The daemon decides what a card offers (`HostAsk.git`) and what a Revoke
// does; this file only says it in plain words, as `guard.ts` names the mode. Stage 9a replaces the card with the Queue
// and Stage 9b moves the list of hosts to the run's detail.
import { Callout } from '@/components/callout'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { QUEUE_KIND_WORDS } from '../components/words.ts'
import { Markdown } from '../markdown/Markdown.tsx'
import type { EgressRecord, HeldHost, QueueItem } from './types.ts'
import {
  DENY_HOST_WORDS,
  GIT_HOST_WARNING,
  HELD_HOSTS_CAPTION,
  HOST_WHY_WORDS,
  PROXY_NO_REVOKE_WORDS,
  PROXY_SOURCE_WORDS,
  SANDBOX_SOURCE_WORDS,
  REFUSED_WORDS,
  allowForPhaseWords,
  allowForRunWords,
  gitHostWords,
  heldRoleWords,
  reasonTypeWords,
} from './words.ts'
import { clockWords } from '../lib/format.ts'

/** What the host card calls: the three answers a host takes, each with the item's id. */
export interface HostActions {
  readonly allowHostForRun: (item: string) => Promise<void>
  readonly allowHostForPhase: (item: string) => Promise<void>
  readonly denyHost: (item: string) => Promise<void>
}

/**
 * "Why it asks": the kind of reason in words, then its text. Nothing when the call gave neither, never an empty line.
 * The text is the agent's own, so it is drawn as markdown that cannot run.
 */
export function WhyItAsks({ type, text }: { readonly type?: string | null; readonly text?: string | null }) {
  const label = reasonTypeWords(type)
  const words = text == null || text.trim() === '' ? null : text
  if (label === null && words === null) return null
  return (
    <div className="flex flex-col gap-1">
      <p className="flex flex-wrap items-center gap-2">
        <strong>Why it asks:</strong>
        {label === null ? null : <Badge variant="secondary">{label}</Badge>}
      </p>
      {words === null ? null : <Markdown text={words} />}
    </div>
  )
}

/**
 * A host the run wants. A host that serves git has Allow for this phase and Deny, and the warning; any other has Allow
 * for this run and Deny. Each answer says under its button what a yes covers and for how long.
 */
export function HostCard({
  item,
  sending,
  actions,
  refusal = null,
  onOpenHosts,
}: {
  readonly item: QueueItem
  readonly sending: boolean
  readonly actions: HostActions
  /** The daemon's words when it refused an answer to this card: the card keeps its place and its buttons. */
  readonly refusal?: string | null
  /** Opens Settings on the Hosts tab, where a person can allow hosts for every run (`run.hosts`, ts-0486-hk). */
  readonly onOpenHosts?: () => void
}) {
  const ask = item.host!
  const phase = item.phase ?? null
  const forRun = `${item.id}-for-run`
  const forPhase = `${item.id}-for-phase`
  const deny = `${item.id}-deny`
  return (
    <Card>
      <CardHeader>
        <CardTitle>
          <Badge variant="warning">{QUEUE_KIND_WORDS.network_host}</Badge>
        </CardTitle>
        <CardDescription>
          {`${item.run ?? 'The run'}, ${phase === null ? 'current' : phase} phase · ${ask.role} role`}
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3 text-base">
        <p>
          {'Wants to reach '}
          <code className="font-mono">{ask.host}</code>
        </p>
        <div className="flex flex-col gap-1">
          <p className="flex flex-wrap items-center gap-2">
            <strong>Why it asks:</strong>
            <Badge variant="secondary">{reasonTypeWords('host')}</Badge>
          </p>
          <p>{HOST_WHY_WORDS}</p>
        </div>
        {refusal === null ? null : <RefusalLine message={refusal} />}
        {ask.git ? (
          <p role="note" className="rounded-md border p-3">
            <strong>{GIT_HOST_WARNING}</strong>
            {` ${gitHostWords(ask.host)}`}
          </p>
        ) : null}
        <div className="flex flex-wrap items-start gap-4">
          {ask.git ? (
            <div className="flex max-w-xs flex-col gap-1">
              <Button
                variant="outline"
                disabled={sending}
                aria-describedby={forPhase}
                onClick={() => void actions.allowHostForPhase(item.id)}
              >
                Allow for this phase
              </Button>
              <small id={forPhase} className="text-muted-foreground">
                {allowForPhaseWords(ask.host, phase)}
              </small>
            </div>
          ) : (
            <div className="flex max-w-xs flex-col gap-1">
              <Button
                disabled={sending}
                aria-describedby={forRun}
                onClick={() => void actions.allowHostForRun(item.id)}
              >
                Allow for this run
              </Button>
              <small id={forRun} className="text-muted-foreground">
                {allowForRunWords(ask.host, ask.role)}
              </small>
            </div>
          )}
          <div className="flex max-w-xs flex-col gap-1">
            <Button
              variant="outline"
              disabled={sending}
              aria-describedby={deny}
              onClick={() => void actions.denyHost(item.id)}
            >
              Deny the host
            </Button>
            <small id={deny} className="text-muted-foreground">
              {DENY_HOST_WORDS}
            </small>
          </div>
        </div>
        {onOpenHosts === undefined ? null : (
          <div className="pt-1">
            <Button type="button" variant="link" size="sm" className="h-auto p-0" onClick={onOpenHosts}>
              Allow hosts for every run in Settings…
            </Button>
          </div>
        )}
      </CardContent>
    </Card>
  )
}

/** The red line of a refusal (mock note 74): what Collide refused, then the daemon's own words. */
function RefusalLine({ message }: { readonly message: string }) {
  return (
    <Callout tone="error" role="alert" className="p-3">
      <strong>{REFUSED_WORDS}</strong>
      {` ${message}`}
    </Callout>
  )
}

/**
 * The hosts a live run may reach: those the person allowed in Claude's sandbox, with Revoke, and those the run's proxy
 * let through, which its allowlist fixes. The rows are the daemon's (`run.record`), not a copy kept here. Nothing
 * shows when there are none.
 */
export function AllowedHosts({
  hosts,
  egress = [],
  sending,
  onRevoke,
  refusal = null,
}: {
  readonly hosts: readonly HeldHost[]
  readonly egress?: readonly EgressRecord[]
  readonly sending: boolean
  readonly onRevoke: (host: string) => Promise<void>
  /** The daemon's words when it refused a Revoke. The section stays while they show, with or without rows. */
  readonly refusal?: string | null
}) {
  // One row for each host the proxy let through, with the first time it did.
  const proxied = new Map<string, number>()
  for (const each of egress) {
    if (each.allowed) proxied.set(each.host, Math.min(each.at_ms, proxied.get(each.host) ?? each.at_ms))
  }
  if (hosts.length === 0 && proxied.size === 0 && refusal === null) return null
  return (
    <section aria-labelledby="allowed-hosts-heading" className="flex flex-col gap-2">
      <h2 id="allowed-hosts-heading" className="text-lg font-semibold">
        Allowed hosts
      </h2>
      <div className="overflow-x-auto">
        <table className="w-full text-left text-sm">
          <thead>
            <tr className="text-muted-foreground">
              <th className="py-1 pr-3 font-medium">Host</th>
              <th className="py-1 pr-3 font-medium">Source</th>
              <th className="py-1 pr-3 font-medium">For</th>
              <th className="py-1 pr-3 font-medium">Since</th>
              <th className="py-1 font-medium">
                <span className="sr-only">Revoke</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {hosts.map((held) => (
              <tr key={`${held.host}\n${held.role}`}>
                <td className="py-1 pr-3">
                  <code className="font-mono">{held.host}</code>
                </td>
                <td className="py-1 pr-3">{SANDBOX_SOURCE_WORDS}</td>
                <td className="py-1 pr-3">{heldRoleWords(held)}</td>
                <td className="py-1 pr-3">{clockWords(held.since_ms)}</td>
                <td className="py-1">
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={sending}
                    aria-label={`Revoke ${held.host}`}
                    onClick={() => void onRevoke(held.host)}
                  >
                    Revoke the host
                  </Button>
                </td>
              </tr>
            ))}
            {[...proxied].map(([host, since]) => (
              <tr key={`proxy\n${host}`}>
                <td className="py-1 pr-3">
                  <code className="font-mono">{host}</code>
                </td>
                <td className="py-1 pr-3">{PROXY_SOURCE_WORDS}</td>
                <td className="py-1 pr-3">the run</td>
                <td className="py-1 pr-3">{clockWords(since)}</td>
                <td className="py-1 text-muted-foreground">{PROXY_NO_REVOKE_WORDS}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {refusal === null ? null : <RefusalLine message={refusal} />}
      {hosts.length === 0 ? null : <small className="text-muted-foreground">{HELD_HOSTS_CAPTION}</small>}
    </section>
  )
}
