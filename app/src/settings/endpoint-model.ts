// The words of the endpoint card (ts-0211-xg; notes 57 of the board mock): the last call, a client seen and the list
// the Rotate prompt names. Pure, so a test reads them without a page. A client's name and a tool's name are the
// client's own text: they come out as text, and the card draws them as text.
import type { UiToolsStatusResultOutput } from '../owner/generated.ts'
import { whenWords } from './agents-model.ts'

export type LastCall = NonNullable<UiToolsStatusResultOutput['lastCall']>
export type ClientSeen = UiToolsStatusResultOutput['clients'][number]

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)

/** Who made a call: a client the person runs (the endpoint token), or an ask of Collide's own. */
const fromWords = (caller: string) => (caller === 'external' ? 'a client you run' : `the ask ${caller}`)

/** The last call as one line: `Today 09:30 · set_view · from a client you run`. */
export function lastCallWords(call: LastCall, now: number): string {
  return `${capital(whenWords(call.atMs, now))} · ${call.tool} · from ${fromWords(call.caller)}`
}

/** A client as it named itself: its name, then its version when it gave one. */
export const clientName = (client: ClientSeen): string =>
  client.version === undefined || client.version === null ? client.name : `${client.name} ${client.version}`

/** When a client was last seen: `last seen today 09:30`. */
export const lastSeenWords = (client: ClientSeen, now: number): string => `last seen ${whenWords(client.atMs, now)}`

/** The lines of the Rotate prompt that name the clients that will stop working: the name it gave, and when. */
export const rotateClients = (clients: readonly ClientSeen[], now: number): string[] =>
  clients.map((client) => `${clientName(client)}: ${lastSeenWords(client, now)}`)
