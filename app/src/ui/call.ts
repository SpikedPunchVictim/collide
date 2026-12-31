// An agent's `tools/call`, answered by the window (0.2, 0.11). The shell forwards only `tools/call`, as the event
// `ui_tools.request`; `answerToolCall` reads the message, makes the typed action the reducer takes, applies it to the
// live state and writes the MCP `CallToolResult`. The text is Collide's, never the agent's (0.9). The result is written
// here by hand: its shape is two fields, and the tools answer in text, so no MCP SDK is needed.
//
// It is a pure function over the state and the rows the window holds, so a test needs no browser and no shell.
import { distinct } from '../epics/model.ts'
import { type Filters, NO_FILTERS } from '../filters/model.ts'
import type { QueueItem, RunSummary } from '../loop/types.ts'
import { sourceOf } from '../tasks/model.ts'
import { trustedOf } from '../tasks/trust.ts'
import type { Task } from '../tasks/types.ts'
import type { UiToolsReplyParamsInput } from '../owner/generated.ts'
import type { AgentAction } from './actions.ts'
import {
  MAX_BODY_IDS,
  PAGE_TOKENS,
  STALE_CURSOR,
  byteLength,
  cursorOf,
  cutBody,
  readCursor,
} from './page.ts'
import { type ActionSource, type Corpus, NO_CORPUS, type ToolName, type TracksFilter } from './state.ts'
import type { UiStore } from './store.ts'
import { TOOL_NAMES } from './tools.ts'
import { RUN_QUERY_FIELDS, type RunQueryField, matchesRun, phasesOfRuns, runRowOf } from './tracks.ts'
import { MAX_ROWS, QUERY_FIELDS, type QueryField, queryOf } from './validate.ts'

/** What the window answers with: `ui_tools.reply` without its request id. `isError` is true for a refusal (0.9). */
export type ToolReply = Omit<UiToolsReplyParamsInput, 'requestId'>

/**
 * The ask a call came from, as the window knows it: who the chip says made the change (0.11, Chips).
 */
export type AskLookup = (askId: string) => {
  readonly agent: string
  readonly model: string
  readonly describe?: boolean
} | null

/** The tools a Describe ask may call (ts-0206-nf): it only sets filters, and reads the tasks to do it. */
export const DESCRIBE_TOOLS: readonly ToolName[] = ['query', 'set_view']

/** What a Describe ask is told when it calls another tool. */
export const DESCRIBE_REFUSAL = 'Describe what to show only sets filters; use Ask for groups'

export interface ToolCall {
  /** An ask's id, or `external` (0.7). */
  readonly caller: string
  /** The `tools/call` message as the agent sent it. It is untrusted. */
  readonly message: unknown
  /**
   * Whether the caller's untrusted bodies are not shown to it: `query` gives it no body, whatever `fields` says
   * (ts-0207-en). It is the flag on the `ui_tools.request`, which the shell sets from the daemon's answer to the ask's
   * `ask.start` (a red agent the person acknowledged; ts-0209-kb), and the one source of it. A call of `external` is
   * never withheld.
   */
  readonly withheld?: boolean
}

export interface CallContext {
  /** Every task the window holds. `query` reads them, and the state's corpus is made from them (`corpusOf`). */
  readonly tasks: readonly Task[]
  /** Every run the window holds, for `query(subject: 'runs')` and Tracks validation. */
  readonly runs?: readonly RunSummary[]
  /** Every Queue item the window holds, for `highlight` and `open` on the Queue. */
  readonly queueItems?: readonly QueueItem[]
  /** Declared phase names across the board's workflows (union of run phases when omitted). */
  readonly phases?: readonly string[]
  /** Current wall-clock time in ms, for durations of live runs. */
  readonly nowMs?: number
  /** Wait time in ms per run id (e.g. from `run.usage`). Absent or null means unknown (`null`). */
  readonly waitMsByRun?: ReadonlyMap<string, number | null>
  /** When the call is answered, as an ISO time. It goes into the action, so the reducer stays pure. */
  readonly at: string
  /** The asks the window started. A caller that is not there is named by its id, with the model `unknown`. */
  readonly ask?: AskLookup
  /**
   * The bodies of the tasks a `query` asks a body of, by key (`bodiesWanted`). The window does not hold bodies, so the
   * caller reads them with `task.get` first (`serve.ts`). A task that is not here is read as having none.
   */
  readonly bodies?: ReadonlyMap<string, string | null>
}

const EXTERNAL = 'external'

/** What the window knows of its tasks that a call is checked against: ids, epics, statuses, labels and sources. */
/** Feature rows of non-dropped proposals, for `corpusOf` and `query(subject: 'features')`. */
function featureItemsOf(tasks: readonly Task[]) {
  return distinct(tasks)
    .filter((task) => task.kind === 'proposal' && task.state.category !== 'dropped')
    .flatMap((proposal) =>
      (proposal.features ?? []).map((feature) => ({
        id: `${proposal.key}#${feature.id}`,
        featureId: feature.id,
        proposal: proposal.key,
        proposalTitle: proposal.title,
        section: feature.section.trim(),
        title: feature.title,
        summary: feature.summary,
      })),
    )
}

export interface TracksCorpusInput {
  readonly runs?: readonly RunSummary[]
  readonly queueItems?: readonly Pick<QueueItem, 'id'>[]
  readonly phases?: readonly string[]
}

export function corpusOf(
  tasks: readonly Task[],
  inView: readonly Task[] = tasks,
  tracks: TracksCorpusInput = {},
): Corpus {
  const unique = (values: readonly string[]) => [...new Set(values)]
  const runs = tracks.runs ?? []
  const queueItems = tracks.queueItems ?? []
  const phases = unique([...(tracks.phases ?? []), ...phasesOfRuns(runs)])
  return {
    ...NO_CORPUS,
    tasks: tasks.map((task) => task.key),
    inView: inView.map((task) => task.key),
    runs: runs.map((run) => run.id),
    runTasks: unique(runs.flatMap((run) => run.tasks.map((task) => task.key))),
    phases,
    queueItems: queueItems.map((item) => item.id),
    features: unique(featureItemsOf(tasks).map((item) => item.id)),
    epics: unique(tasks.flatMap((task) => task.collections)),
    statuses: unique(tasks.map((task) => task.state.status)),
    labels: unique(tasks.flatMap((task) => task.labels)),
    sources: unique(tasks.map((task) => sourceOf(task.key))),
  }
}

const text = (body: string, isError: boolean): ToolReply => ({ content: [{ type: 'text', text: body }], isError })
export const refusal = (message: string): ToolReply => text(`Error: ${message}`, true)

function sourceOfCall(caller: string, ask: AskLookup | undefined): ActionSource {
  if (caller === EXTERNAL) return { kind: 'external' }
  const found = ask?.(caller) ?? null
  return { kind: 'agent', agent: found?.agent ?? caller, model: found?.model ?? 'unknown' }
}

/** The name and arguments of a `tools/call` message, or what is wrong with it. */
function readCall(message: unknown): { name: string; args: unknown } | string {
  if (typeof message !== 'object' || message === null || Array.isArray(message)) return 'the request is not an object'
  const { method, params } = message as { method?: unknown; params?: unknown }
  if (method !== 'tools/call') return 'only tools/call reaches the window'
  if (typeof params !== 'object' || params === null || Array.isArray(params)) return 'tools/call needs params'
  const { name, arguments: args } = params as { name?: unknown; arguments?: unknown }
  if (typeof name !== 'string') return 'tools/call needs the name of a tool'
  return { name, args: args === undefined ? {} : args }
}

const isTool = (name: string): name is ToolName => (TOOL_NAMES as readonly string[]).includes(name)

/** Whether a task stays under the filter bar's choices, as the daemon would read the same expression. */
export function matches(task: Task, filter: Filters): boolean {
  const { epics, categories, statuses, sources, labels, ids, text: words } = filter
  const some = (wanted: readonly string[], have: readonly string[]) => wanted.some((each) => have.includes(each))
  if (epics.length > 0 && !some(epics, task.collections)) return false
  if (categories.length > 0 && !categories.includes(task.state.category)) return false
  if (statuses.length > 0 && !statuses.includes(task.state.status)) return false
  if (sources.length > 0 && !sources.includes(sourceOf(task.key))) return false
  if (labels.length > 0 && !some(labels, task.labels)) return false
  if (ids.length > 0 && !ids.includes(task.key)) return false
  const needle = words.trim().toLowerCase()
  return needle === '' || task.title.toLowerCase().includes(needle) || task.key.toLowerCase().includes(needle)
}

/** The link types that say a task waits on another (0.10, Views): `blocked-by` and `depends_on`. */
const WAITS = ['blocked-by', 'depends_on']

/** One task as `query` gives it: every key but the body (0.11). */
function rowOf(task: Task): Record<Exclude<QueryField, 'body'>, unknown> {
  return {
    id: task.key,
    title: task.title,
    epic: task.collections[0] ?? null,
    status: task.state.status,
    labels: task.labels,
    source: sourceOf(task.key),
    depends_on: task.links
      .filter((link) => WAITS.includes(link.type) && link.blocking !== false)
      .map((link) => link.to),
    trusted: trustedOf(task),
  }
}

/** A body as a row has it: cut, with its full size, or null for a task with none. */
function bodyOf(body: string | null): Record<string, unknown> {
  if (body === null) return { body: null }
  const cut = cutBody(body)
  return { body: cut.text, body_bytes: cut.bytes, body_cut: cut.cut }
}

/** The row of a page: the keys asked for in the order of `QUERY_FIELDS`, with `id` always. */
function pageRow(task: Task, keys: readonly QueryField[], bodies: CallContext['bodies']): Record<string, unknown> {
  const whole = rowOf(task)
  const row: Record<string, unknown> = {}
  for (const key of QUERY_FIELDS) {
    if (key !== 'body' && (key === 'id' || keys.includes(key))) row[key] = whole[key]
  }
  return keys.includes('body') ? { ...row, ...bodyOf(bodies?.get(task.key) ?? null) } : row
}

/** Whether a call's bodies are withheld: the request says so. A client of the token is not an ask. */
function withheld(call: ToolCall): boolean {
  return call.caller !== EXTERNAL && call.withheld === true
}

/**
 * The keys of the tasks a `query` call will return a body of, for the caller to read before it is answered: the
 * filter's ids when `fields` names `body`. None when the call is not such a query, its caller's bodies are
 * withheld, it names more ids than a body is returned for (the answer is a refusal), or an id is not held.
 */
export function bodiesWanted(call: ToolCall, ctx: Pick<CallContext, 'tasks' | 'ask'>): readonly string[] {
  const read = readCall(call.message)
  if (typeof read === 'string' || read.name !== 'query' || withheld(call)) return []
  const args = read.args as { fields?: unknown; filter?: { ids?: unknown } | null } | null
  const ids = args?.filter?.ids
  if (!Array.isArray(args?.fields) || !args.fields.includes('body') || !Array.isArray(ids)) return []
  if (ids.length > MAX_BODY_IDS || ids.some((id) => typeof id !== 'string')) return []
  const held = new Set(ctx.tasks.map((task) => task.key))
  return [...new Set(ids as string[])].filter((id) => held.has(id))
}

/** The room kept for a cursor in a page: a task id of up to about 180 bytes. */
const CURSOR_ROOM = 256
const WITHHELD_NOTE = 'bodies are withheld from this caller'

/** What a page's text adds to its rows: the counts, a cursor and a note, at their longest. */
function envelopeBytes(total: number, note: string | null): number {
  const room = { total, returned: MAX_ROWS, more: total, next_cursor: 'x'.repeat(CURSOR_ROOM), note, rows: [] }
  return byteLength(JSON.stringify(room))
}

function answerFeatureQuery(
  ctx: CallContext,
  query: { readonly limit: number; readonly cursor: string | null },
): ToolReply {
  const found = featureItemsOf(ctx.tasks)
  let start = 0
  if (query.cursor !== null) {
    const cursor = readCursor(query.cursor, NO_FILTERS)
    if (!cursor.ok) return refusal(cursor.message)
    const at = found.findIndex((item) => item.id === cursor.after)
    if (at < 0) return refusal(STALE_CURSOR)
    start = at + 1
  }
  const rows: Record<string, unknown>[] = []
  let bytes = envelopeBytes(found.length, null)
  for (const item of found.slice(start, start + query.limit)) {
    const size = byteLength(JSON.stringify(item)) + 1
    if (rows.length > 0 && (bytes + size) / 3 >= PAGE_TOKENS) break
    rows.push(item)
    bytes += size
  }
  const more = found.length - start - rows.length
  const last = rows.at(-1)?.id
  return text(
    JSON.stringify({
      total: found.length,
      returned: rows.length,
      more,
      ...(more > 0 && typeof last === 'string' ? { next_cursor: cursorOf(NO_FILTERS, last) } : {}),
      rows,
    }),
    false,
  )
}

function answerRunQuery(
  ctx: CallContext,
  query: {
    readonly filter: TracksFilter
    readonly limit: number
    readonly fields: readonly RunQueryField[] | null
    readonly cursor: string | null
  },
): ToolReply {
  const { filter, fields, limit, cursor } = query
  const keys = fields ?? RUN_QUERY_FIELDS
  const found = (ctx.runs ?? []).filter((run) => matchesRun(run, filter))
  let start = 0
  if (cursor !== null) {
    const read = readCursor(cursor, filter)
    if (!read.ok) return refusal(read.message)
    const at = found.findIndex((run) => run.id === read.after)
    if (at < 0) return refusal(STALE_CURSOR)
    start = at + 1
  }
  const rows: Record<string, unknown>[] = []
  let bytes = envelopeBytes(found.length, null)
  for (const run of found.slice(start, start + limit)) {
    const whole = runRowOf(run, { nowMs: ctx.nowMs, waitMsByRun: ctx.waitMsByRun })
    const row: Record<string, unknown> = {}
    for (const key of RUN_QUERY_FIELDS) {
      if (key === 'id' || keys.includes(key)) row[key] = whole[key]
    }
    const size = byteLength(JSON.stringify(row)) + 1
    if (rows.length > 0 && (bytes + size) / 3 >= PAGE_TOKENS) break
    rows.push(row)
    bytes += size
  }
  const more = found.length - start - rows.length
  const last = rows.at(-1)?.id
  return text(
    JSON.stringify({
      total: found.length,
      returned: rows.length,
      more,
      ...(more > 0 && typeof last === 'string' ? { next_cursor: cursorOf(filter, last) } : {}),
      rows,
    }),
    false,
  )
}

function answerQuery(store: UiStore, ctx: CallContext, call: ToolCall, input: unknown): ToolReply {
  const query = queryOf(input, store.get().corpus)
  if (!query.ok) return refusal(query.error.message)
  if (query.value.subject === 'features') return answerFeatureQuery(ctx, query.value)
  if (query.value.subject === 'runs') return answerRunQuery(ctx, query.value)
  const { filter, fields } = query.value
  const withheldBody = withheld(call) && fields?.includes('body') === true
  const asked = fields ?? QUERY_FIELDS.filter((key) => key !== 'body')
  const keys = asked.filter((key) => !(withheldBody && key === 'body'))
  if (keys.includes('body')) {
    if (filter.ids.length === 0) {
      return refusal(`a body is returned only for ids: name at most ${MAX_BODY_IDS} in filter.ids`)
    }
    if (filter.ids.length > MAX_BODY_IDS) {
      return refusal(`a body is returned for at most ${MAX_BODY_IDS} ids; the filter names ${filter.ids.length}`)
    }
  }
  const found = ctx.tasks.filter((task) => matches(task, filter))
  let start = 0
  if (query.value.cursor !== null) {
    const cursor = readCursor(query.value.cursor, filter)
    if (!cursor.ok) return refusal(cursor.message)
    const at = found.findIndex((task) => task.key === cursor.after)
    if (at < 0) return refusal(STALE_CURSOR)
    start = at + 1
  }
  // A page ends at the limit, or before its estimated size reaches `PAGE_TOKENS`. It holds one row at least, so the
  // cursor always goes on.
  const note = withheldBody ? WITHHELD_NOTE : null
  const rows: Record<string, unknown>[] = []
  let bytes = envelopeBytes(found.length, note)
  for (const task of found.slice(start, start + query.value.limit)) {
    const row = pageRow(task, keys, ctx.bodies)
    const size = byteLength(JSON.stringify(row)) + 1
    if (rows.length > 0 && (bytes + size) / 3 >= PAGE_TOKENS) break
    rows.push(row)
    bytes += size
  }
  const more = found.length - start - rows.length
  const last = rows.at(-1)?.id
  return text(
    JSON.stringify({
      total: found.length,
      returned: rows.length,
      more,
      ...(more > 0 && typeof last === 'string' ? { next_cursor: cursorOf(filter, last) } : {}),
      ...(note === null ? {} : { note }),
      rows,
    }),
    false,
  )
}

/** What a screen-changing call says back: what changed, in Collide's words, and that a person can undo it. */
function saidOf(store: UiStore, changed: boolean): string {
  const chip = store.get().chips.at(-1)
  if (!changed || chip === undefined) return 'Done. The screen already showed this, so nothing changed.'
  const columns = chip.statement.includes('grouped by') ? ' The columns are also in the Columns menu.' : ''
  return `Done. ${chip.statement}.${columns} The person can undo it.`
}

/**
 * The window's answer to one `tools/call`: the typed action is applied to the live state in `store`. A call the reducer
 * refuses changes nothing, and the refusal's words come back (0.9). `query` never changes the state.
 */
export function answerToolCall(store: UiStore, call: ToolCall, ctx: CallContext): ToolReply {
  const read = readCall(call.message)
  if (typeof read === 'string') return refusal(read)
  if (!isTool(read.name)) {
    return refusal(`unknown tool "${read.name.slice(0, 40)}"; known: ${TOOL_NAMES.join(', ')}`)
  }
  if (call.caller !== EXTERNAL && ctx.ask?.(call.caller)?.describe === true && !DESCRIBE_TOOLS.includes(read.name)) {
    return refusal(DESCRIBE_REFUSAL)
  }
  if (read.name === 'query') return answerQuery(store, ctx, call, read.args)
  const action = {
    type: `agent/${read.name}`,
    source: sourceOfCall(call.caller, ctx.ask),
    at: ctx.at,
    input: read.args,
  } as AgentAction
  const result = store.dispatch(action)
  return result.ok ? text(saidOf(store, result.changed), false) : refusal(result.error.message)
}
