// An agent's `tools/call`, answered by the window (0.2, 0.11). The shell forwards only `tools/call`, as the event
// `ui_tools.request`; `answerToolCall` reads the message, makes the typed action the reducer takes, applies it to the
// live state and writes the MCP `CallToolResult`. The text is Collide's, never the agent's (0.9). The result is written
// here by hand: its shape is two fields, and the tools answer in text, so no MCP SDK is needed.
//
// It is a pure function over the state and the rows the window holds, so a test needs no browser and no shell.
import type { Filters } from '../filters/model.ts'
import { sourceOf } from '../field/model.ts'
import type { Task } from '../field/types.ts'
import type { UiToolsReplyParamsInput } from '../owner/generated.ts'
import type { AgentAction } from './actions.ts'
import { type ActionSource, type Corpus, NO_CORPUS, type ToolName } from './state.ts'
import type { UiStore } from './store.ts'
import { TOOL_NAMES } from './tools.ts'
import { queryOf } from './validate.ts'

/** What the window answers with: `ui_tools.reply` without its request id. `isError` is true for a refusal (0.9). */
export type ToolReply = Omit<UiToolsReplyParamsInput, 'requestId'>

/** The ask a call came from, as the window knows it: who the chip says made the change (0.11, Chips). */
export type AskLookup = (
  askId: string,
) => { readonly agent: string; readonly model: string; readonly describe?: boolean } | null

/** The tools a Describe ask may call (ts-0206-nf): it only sets filters, and reads the tasks to do it. */
export const DESCRIBE_TOOLS: readonly ToolName[] = ['query', 'set_view']

/** What a Describe ask is told when it calls another tool. */
export const DESCRIBE_REFUSAL = 'Describe what to show only sets filters; use Ask for groups'

export interface ToolCall {
  /** An ask's id, or `external` (0.7). */
  readonly caller: string
  /** The `tools/call` message as the agent sent it. It is untrusted. */
  readonly message: unknown
}

export interface CallContext {
  /** Every task the window holds. `query` reads them, and the state's corpus is made from them (`corpusOf`). */
  readonly tasks: readonly Task[]
  /** When the call is answered, as an ISO time. It goes into the action, so the reducer stays pure. */
  readonly at: string
  /** The asks the window started. A caller that is not there is named by its id, with the model `unknown`. */
  readonly ask?: AskLookup
}

const EXTERNAL = 'external'

/** What the window knows of its tasks that a call is checked against: ids, epics, statuses, labels and sources. */
export function corpusOf(tasks: readonly Task[], inView: readonly Task[] = tasks): Corpus {
  const distinct = (values: readonly string[]) => [...new Set(values)]
  return {
    ...NO_CORPUS,
    tasks: tasks.map((task) => task.key),
    inView: inView.map((task) => task.key),
    epics: distinct(tasks.flatMap((task) => task.collections)),
    statuses: distinct(tasks.map((task) => task.state.status)),
    labels: distinct(tasks.flatMap((task) => task.labels)),
    sources: distinct(tasks.map((task) => sourceOf(task.key))),
  }
}

const text = (body: string, isError: boolean): ToolReply => ({ content: [{ type: 'text', text: body }], isError })
const refusal = (message: string): ToolReply => text(`Error: ${message}`, true)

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

/** One task as `query` gives it: no body (0.11). `trusted` waits for the author on the wire (ts-0207-en). */
function rowOf(task: Task) {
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
  }
}

function answerQuery(store: UiStore, ctx: CallContext, input: unknown): ToolReply {
  const query = queryOf(input, store.get().corpus)
  if (!query.ok) return refusal(query.error.message)
  const found = ctx.tasks.filter((task) => matches(task, query.value.filter))
  const rows = found.slice(0, query.value.limit).map(rowOf)
  const more = found.length - rows.length
  return text(JSON.stringify({ total: found.length, returned: rows.length, more, rows }), false)
}

/** What a screen-changing call says back: what changed, in Collide's words, and that a person can undo it. */
function saidOf(store: UiStore, changed: boolean): string {
  const chip = store.get().chips.at(-1)
  if (!changed || chip === undefined) return 'Done. The screen already showed this, so nothing changed.'
  return `Done. ${chip.statement}. The person can undo it.`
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
  if (read.name === 'query') return answerQuery(store, ctx, read.args)
  const action = {
    type: `agent/${read.name}`,
    source: sourceOfCall(call.caller, ctx.ask),
    at: ctx.at,
    input: read.args,
  } as AgentAction
  const result = store.dispatch(action)
  return result.ok ? text(saidOf(store, result.changed), false) : refusal(result.error.message)
}
