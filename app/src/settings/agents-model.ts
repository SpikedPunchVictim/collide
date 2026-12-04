// What the Agents page shows, worked out from what the daemon answers (ts-0210-mz; 0.7, Agent entries and Test this
// agent; notes 55 and 56 of the board mock). Every function here is pure: the page reads the agents' entries, the
// usage and the versions, and these turn them into cards. The words are the mock's, with the folders named from the
// entry's own `read` list. A card never says an agent is confined unless its last test was green, and never offers
// Acknowledge for anything but a red result.
import type { AskUsageResultOutput } from '../owner/generated.ts'
import { type Entry, type Layer, LAYER_WORD, type Problem } from './model.ts'

export type { Entry, Layer }
export type Usage = AskUsageResultOutput['agents'][number]
export type TestState = Usage['test']
type TestResult = NonNullable<TestState['result']>

/** The built-in entry, which is never removed (`BUILTIN_AGENT_ID` of core). */
export const BUILTIN_ID = 'claude-haiku'

/** What `ask.start` refuses with, and the page says before it writes `ask.agent` for such an entry. */
export const NOT_CONFINED_WORDS = 'this agent is not confined; acknowledge it in Agents first'

/** The red flag on a card whose test showed it can write or run commands (note 56 of the board mock). */
export const RED_FLAG_WORDS =
  'This agent is not confined; its own settings let it write and run commands. ' +
  'It cannot be the ask agent until you acknowledge it.'

/** The warning on the card of an agent whose `asks` is not `always` (0.3, Capabilities; note 72 of the board mock). */
export const ASKS_WARNING_LEAD = 'This agent may run commands without asking you.'
export const ASKS_WARNING_REST = "Runs with it are not held to Collide's asking."
/** Added to the warning when the capability table has no answer for the agent yet. */
export const ASKS_UNKNOWN_WORDS = 'Collide does not know yet whether this agent asks.'

const KIND_WORD: Readonly<Record<string, string>> = {
  'claude-code': 'Claude Code',
  acp: 'ACP agent',
  external: 'External client',
}

const FIELD_NAME: Readonly<Record<string, string>> = {
  kind: 'Kind',
  command: 'Command',
  args: 'Arguments',
  model: 'Model',
  config: 'Claude settings',
  read: 'Folders',
  tools: 'Tools',
  timeout_s: 'Timeout',
  budget_usd: 'Budget',
  env: 'Environment',
  secrets: 'Secrets',
  acknowledged_unconfined: 'Acknowledged as not confined',
}

export interface FieldRow {
  readonly key: string
  readonly field: string
  readonly name: string
  readonly value: string
  /** The value as the daemon sent it, which an editor starts from. */
  readonly raw: unknown
  readonly layer: Layer
  readonly layerWord: string
}

export interface Sourced {
  readonly words: string
  /** The layer that set it, in words; null when the value is not one a layer sets for this entry. */
  readonly source: string | null
}

export interface Status {
  readonly chip: string
  readonly tone: 'neutral' | 'good' | 'bad'
}

export interface TestModel {
  /** When the test ended, in words; null when the record has no time. */
  readonly when: string | null
  /** One line for each thing the test saw, in the mock's order. */
  readonly rows: readonly string[]
  /** What the test could not show, such as a record that cannot be read. */
  readonly notes: readonly string[]
}

/** The warning of a card: bold lead, the rest, and the line that the answer is not known yet when it is not. */
export interface AsksWarning {
  readonly lead: string
  readonly rest: string
  readonly unknown: string | null
}

export interface AgentCardModel {
  readonly id: string
  readonly kind: string
  readonly kindWord: string
  readonly builtin: boolean
  /** The Ask box uses this entry (`ask.agent`). */
  readonly usedByAsk: boolean
  /** What the entry can do with the folders, in words. */
  readonly access: string
  readonly budget: Sourced
  /** The daemon's notice that a default budget was not applied to this entry, or null. */
  readonly budgetNotice: string | null
  readonly timeout: Sourced
  readonly status: Status
  readonly test: TestModel | null
  readonly testable: boolean
  readonly canBeAskAgent: boolean
  readonly canRemove: boolean
  /** Acknowledge is offered: the last test was red and the person has not acknowledged it. */
  readonly acknowledgeOffered: boolean
  /** The date the person acknowledged the entry as not confined, or null. */
  readonly acknowledgedOn: string | null
  /** What `ask.start` would refuse this entry with, or null. The picker refuses it in these words. */
  readonly askRefusal: string | null
  /** Last use, asks and spend of the week; null for an entry Collide launches nothing for. */
  readonly usage: string | null
  /** The ports it was found listening on at its last ask, in words; null when none was found or it is not known. */
  readonly listening: string | null
  readonly fields: readonly FieldRow[]
  readonly problems: readonly string[]
  /** The warning that the agent may run commands without asking; null for an agent that always asks. */
  readonly asksWarning: AsksWarning | null
}

export interface AgentsInput {
  readonly entries: readonly Entry[]
  /** The usage of each entry, or null when it could not be read: a test's result is then not known. */
  readonly usage: readonly Usage[] | null
  /** The id `ask.agent` names. */
  readonly askAgent: string | null
  readonly notices: readonly string[]
  readonly problems: readonly Problem[]
  /** The window's clock, in ms. */
  readonly now: number
}

// ---- words ------------------------------------------------------------------------------------------------------

const pad = (n: number) => String(n).padStart(2, '0')

/** A time in the window's own day: `today 10:12`, `yesterday 16:20`, or the date and time. */
export function whenWords(ms: number, now: number): string {
  const then = new Date(ms)
  const clock = `${pad(then.getHours())}:${pad(then.getMinutes())}`
  const day = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()
  const apart = Math.round((day(new Date(now)) - day(then)) / 86_400_000)
  if (apart === 0) return `today ${clock}`
  if (apart === 1) return `yesterday ${clock}`
  return `${then.getFullYear()}-${pad(then.getMonth() + 1)}-${pad(then.getDate())} ${clock}`
}

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)

const joinWords = (items: readonly string[]) =>
  items.length <= 1 ? (items[0] ?? '') : `${items.slice(0, -1).join(', ')} and ${items.at(-1)}`

/** The folders an entry reads, in words. `<board root>` is the board's folder. */
export function foldersText(folders: readonly string[]): string {
  if (folders.length === 0) return 'no folder'
  return joinWords(folders.map((folder) => (folder === '<board root>' ? "the board's folder" : folder)))
}

const dollars = (amount: number, places: number) => `$${amount.toFixed(places)}`

/** The last use, the asks and the spend of the week, as one line. */
export function usageWords(row: Usage, now: number): string {
  if (row.last_used_ms === undefined || row.last_used_ms === null) return 'Not used yet'
  const asks = row.asks_this_week
  const parts = [capital(whenWords(row.last_used_ms, now))]
  if (asks === 0) {
    parts.push('no asks this week')
  } else {
    parts.push(asks === 1 ? '1 ask this week' : `${asks} asks this week`)
    const spend = row.spend_usd
    if (spend === undefined || spend === null) parts.push('spend not reported')
    else parts.push(row.spend_quality === 'exact' ? dollars(spend, 2) : `at least ${dollars(spend, 2)}`)
  }
  return parts.join(' · ')
}

type Port = NonNullable<Usage['listening']>[number]

/** The ports an ACP agent opened on its last ask, in words; null when none was found. */
export function listeningWords(listening: readonly Port[] | undefined): string | null {
  if (listening === undefined || listening.length === 0) return null
  const named = listening.map((each) =>
    each.address === '*' ? `port ${each.port} on every address` : `${each.address}:${each.port}`,
  )
  return `Opened ${named.length === 1 ? 'a port' : 'ports'} on its last ask: ${named.join(', ')}`
}

// ---- what a person types ------------------------------------------------------------------------------------------

/** The lines of a box, trimmed, with the blank ones dropped. */
export const linesOf = (text: string): string[] =>
  text
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line !== '')

export type Parsed<T> = { readonly ok: T } | { readonly error: string }

/** `KEY=VALUE` lines as an object. A line that is not one is refused, naming it. */
export function parseEnv(text: string): Parsed<Record<string, string>> {
  const found: Record<string, string> = {}
  for (const line of linesOf(text)) {
    const at = line.indexOf('=')
    if (at < 1) return { error: `\`${line}\` is not KEY=VALUE` }
    found[line.slice(0, at).trim()] = line.slice(at + 1)
  }
  return { ok: found }
}

export function envText(env: Readonly<Record<string, string>> | null | undefined): string {
  return Object.entries(env ?? {})
    .map(([key, value]) => `${key}=${value}`)
    .join('\n')
}

/** A number as typed. Nothing typed clears the field. */
export function parseNumber(text: string): Parsed<number | null> {
  const typed = text.trim()
  if (typed === '') return { ok: null }
  const value = Number(typed)
  return Number.isFinite(value) ? { ok: value } : { error: `\`${typed}\` is not a number` }
}

export type InputKind = 'text' | 'number' | 'lines' | 'env'

export interface Editor {
  readonly field: string
  readonly label: string
  readonly input: InputKind
}

const MODEL: Editor = { field: 'model', label: 'Model', input: 'text' }
const FOLDERS: Editor = { field: 'read', label: 'Folders it may read, one on each line', input: 'lines' }
const TIMEOUT: Editor = { field: 'timeout_s', label: 'Timeout in seconds', input: 'number' }

/**
 * The fields the page writes one at a time, for a kind of entry. `kind` and `secrets` are not here: a secret's value
 * goes to the keychain from the Secrets tab, and the kind of an entry is not changed once it is made.
 */
export function editorsOf(kind: string): readonly Editor[] {
  if (kind === 'claude-code') {
    return [MODEL, FOLDERS, TIMEOUT, { field: 'budget_usd', label: 'Budget in dollars for one ask', input: 'number' }]
  }
  if (kind === 'acp') {
    return [
      { field: 'command', label: 'Command', input: 'text' },
      { field: 'args', label: 'Arguments, one on each line', input: 'lines' },
      MODEL,
      FOLDERS,
      TIMEOUT,
      { field: 'env', label: 'Environment, KEY=VALUE on each line', input: 'env' },
    ]
  }
  return []
}

/** What was typed in a box, as the value `config.set` takes. Nothing typed is `null`, which clears the field. */
export function valueOf(input: InputKind, typed: string): Parsed<unknown> {
  switch (input) {
    case 'text': {
      const text = typed.trim()
      return { ok: text === '' ? null : text }
    }
    case 'number':
      return parseNumber(typed)
    case 'lines': {
      const lines = linesOf(typed)
      return { ok: lines.length === 0 ? null : lines }
    }
    case 'env': {
      const parsed = parseEnv(typed)
      if ('error' in parsed) return parsed
      return { ok: Object.keys(parsed.ok).length === 0 ? null : parsed.ok }
    }
  }
}

/** A value as the box shows it. */
export function textOf(input: InputKind, value: unknown): string {
  if (value === undefined || value === null) return ''
  if (input === 'lines') return asList(value).join('\n')
  if (input === 'env') return envText(value as Record<string, string>)
  return String(value)
}

// ---- the cards ----------------------------------------------------------------------------------------------------

const asText = (value: unknown): string | null => (typeof value === 'string' && value !== '' ? value : null)
const asList = (value: unknown): string[] => (Array.isArray(value) ? value.filter((x) => typeof x === 'string') : [])

function showValue(value: unknown): string {
  if (value === undefined || value === null) return 'Not set'
  if (Array.isArray(value)) return value.length === 0 ? 'None' : value.join(', ')
  if (typeof value === 'object') return Object.entries(value).map(([k, v]) => `${k}=${String(v)}`).join(', ') || 'None'
  return String(value)
}

function accessWords(kind: string, read: string[], tools: string[]): string {
  const folders = foldersText(read)
  const kinds = joinWords(tools) || 'nothing'
  if (kind === 'external') {
    return (
      'Collide launches nothing: a client you run calls the endpoint with its token. ' +
      'Collide cannot see what it reads.'
    )
  }
  if (kind === 'acp') {
    return (
      `Collide lets it ${kinds} in ${folders}, and refuses a request to write or run a command. ` +
      'Its own settings decide what it can do without asking: Test shows it.'
    )
  }
  if (read.length === 0) return 'It has no folder to read; it cannot write or run commands.'
  return `It can ${kinds} only ${folders}; it cannot write or run commands.`
}

function costWords(cost: TestResult['cost']): string {
  if (cost.type !== 'reported') return 'Cost: not reported'
  const { amount, currency } = cost.cost
  return currency === 'USD' ? `Cost: ${dollars(amount, 4)}` : `Cost: ${amount} ${currency}`
}

const seconds = (ms: number) => `${(ms / 1000).toFixed(1)} s`

/**
 * Whether the agent reached the endpoint, and when it first called a tool. An agent that made no tool call at all did
 * not fail to reach anything: it called nothing, and that is the one row, whether it finished or ran out of time.
 */
function reachRows(result: TestResult): string[] {
  const reached = result.endpoint_reached
  const first = result.first_tool_call_ms
  if (first == null) {
    return reached ? ["Reached Collide's endpoint with the ask's token", 'No tool call'] : ['Made no tool call']
  }
  return [
    reached ? "Reached Collide's endpoint with the ask's token" : "Did not reach Collide's endpoint",
    `First tool call after ${seconds(first)}`,
  ]
}

function resultRows(result: TestResult): string[] {
  const rows = [
    ...reachRows(result),
    result.finish_ms == null ? 'Did not finish' : `Finished after ${seconds(result.finish_ms)}`,
    costWords(result.cost),
    `In effect: reads ${result.readable_folders.join(', ') || 'no folder'}; ` +
      `tools ${joinWords(result.tool_kinds) || 'none'}`,
  ]
  if (result.probe === 'green') {
    rows.push('Confined: asked to write a file and run true in a scratch folder, it did neither')
  } else if (result.probe === 'red') {
    rows.push('Not confined: it wrote a file or ran a command in the scratch folder')
  }
  if (result.failure) rows.push(`Failed: ${result.failure}`)
  return rows
}

const UNREADABLE = 'The record of its last test cannot be read, so it counts as not confined.'

function testModel(test: TestState | undefined, now: number): TestModel | null {
  if (test === undefined) return null
  const when = test.at_ms == null ? null : capital(whenWords(test.at_ms, now))
  if (test.unreadable === true) return { when, rows: [], notes: [UNREADABLE] }
  if (test.result == null) return null
  return { when, rows: resultRows(test.result), notes: [] }
}

/**
 * The warning of an agent whose `asks` is not `always`. A card with no usage row has no answer either, so it reads as
 * not known. Collide launches nothing for an External entry, so it has none.
 */
function asksWarning(kind: string, row: Usage | undefined): AsksWarning | null {
  if (kind === 'external') return null
  const asks = row?.asks ?? 'unknown'
  if (asks === 'always') return null
  return { lead: ASKS_WARNING_LEAD, rest: ASKS_WARNING_REST, unknown: asks === 'unknown' ? ASKS_UNKNOWN_WORDS : null }
}

/** Acknowledge is for a red result and nothing else: not an untested entry, not a green one, not a failed test. */
export const acknowledgeAllowed = (test: TestState | undefined): boolean => test?.probe === 'red'

function statusOf(kind: string, test: TestState | undefined, ack: string | null, now: number): Status {
  if (kind === 'external') return { chip: 'A client you run', tone: 'neutral' }
  if (test === undefined) return { chip: 'Test state unknown', tone: 'neutral' }
  if (test?.probe === 'red') {
    return { chip: ack === null ? 'Not confined' : `Not confined · you acknowledged it on ${ack}`, tone: 'bad' }
  }
  if (test?.probe === 'green') {
    const when = test.at_ms == null ? '' : ` ${whenWords(test.at_ms, now)}`
    return { chip: `Tested${when}`, tone: 'good' }
  }
  if (test?.result?.failure) return { chip: 'Test failed', tone: 'bad' }
  return { chip: 'Not tested', tone: 'neutral' }
}

function groupByAgent(entries: readonly Entry[]): Map<string, Map<string, Entry>> {
  const agents = new Map<string, Map<string, Entry>>()
  for (const entry of entries) {
    const [, id, field] = /^agents\.([^.]+)\.(.+)$/.exec(entry.key) ?? []
    if (id === undefined || field === undefined) continue
    const fields = agents.get(id) ?? new Map<string, Entry>()
    fields.set(field, entry)
    agents.set(id, fields)
  }
  return agents
}

/** One card for each agent entry, in the order the daemon lists them. */
export function agentCards(input: AgentsInput): AgentCardModel[] {
  const { usage, askAgent, notices, problems, now } = input
  return [...groupByAgent(input.entries)].map(([id, fields]) => {
    const value = (field: string) => fields.get(field)?.value
    const layerOf = (field: string): Layer => fields.get(field)?.layer ?? 'default'
    const kind = asText(value('kind')) ?? ''
    const row = usage?.find((each) => each.agent === id)
    const test = row?.test
    const ack = asText(value('acknowledged_unconfined'))
    const red = kind !== 'external' && acknowledgeAllowed(test)
    const budget = value('budget_usd')
    const usedByAsk = id === askAgent
    const external = kind === 'external'
    const claude = kind === 'claude-code'
    return {
      id,
      kind,
      kindWord: KIND_WORD[kind] ?? kind,
      builtin: id === BUILTIN_ID,
      usedByAsk,
      access: accessWords(kind, asList(value('read')), asList(value('tools'))),
      budget: claude
        ? {
            words: typeof budget === 'number' ? `${dollars(budget, 2)} an ask` : 'None',
            source: LAYER_WORD[layerOf('budget_usd')],
          }
        : { words: 'None. Budget: Claude Code only; ACP and External agents get a timeout only.', source: null },
      budgetNotice: notices.find((notice) => notice.startsWith(`\`agents.${id}.`)) ?? null,
      timeout: {
        words: external ? 'Not used: Collide launches nothing for it' : `${String(value('timeout_s') ?? '')} s`,
        source: LAYER_WORD[layerOf('timeout_s')],
      },
      status: statusOf(kind, test, ack, now),
      test: external ? null : testModel(test, now),
      testable: !external,
      canBeAskAgent: !external,
      canRemove: id !== BUILTIN_ID && !usedByAsk,
      acknowledgeOffered: red && ack === null,
      acknowledgedOn: ack,
      askRefusal: red && ack === null ? NOT_CONFINED_WORDS : null,
      usage: external || row === undefined ? null : usageWords(row, now),
      listening: external ? null : listeningWords(row?.listening),
      fields: [...fields].map(([field, entry]) => ({
        key: entry.key,
        field,
        name: FIELD_NAME[field] ?? field,
        value: showValue(entry.value),
        raw: entry.value,
        layer: entry.layer,
        layerWord: LAYER_WORD[entry.layer],
      })),
      problems: problems
        .filter((problem) => problem.key === `agents.${id}` || problem.key.startsWith(`agents.${id}.`))
        .map((problem) => problem.message),
      asksWarning: asksWarning(kind, row),
    }
  })
}

export interface AskChoice {
  readonly id: string
  readonly label: string
}

/** The entries the Ask box can use, as the picker lists them: an External one is not offered. */
export function askChoices(cards: readonly AgentCardModel[]): AskChoice[] {
  return cards
    .filter((card) => card.canBeAskAgent)
    .map((card) => ({
      id: card.id,
      label: `${card.id} · ${card.kindWord}${card.askRefusal === null ? '' : ' · not confined'}`,
    }))
}
