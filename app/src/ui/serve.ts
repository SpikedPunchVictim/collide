// The window's answer to the endpoint (0.2): each `ui_tools.request` the shell sends is a `tools/call` an agent made.
// `serveTools` reads the call, applies it to the live UI state and sends the result with the rpc `ui_tools.reply`.
// It holds no React, so a test drives it over a fake owner; `useUiTools` mounts it for the life of the window.
import type { QueueItem, RunSummary } from '../loop/types.ts'
import type { Task } from '../tasks/types.ts'
import type { OwnerClient, Unsubscribe } from '../owner/client.ts'
import type { UiToolsRequestOutput } from '../owner/generated.ts'
import { type AskLookup, answerToolCall, bodiesWanted, corpusOf, refusal } from './call.ts'
import type { Chip } from './state.ts'
import type { UiStore } from './store.ts'

/** A call the window answered: whose it was, what it said, what came back, and its chip if it changed the screen. */
export interface AnsweredCall {
  readonly caller: string
  readonly message: unknown
  readonly reply: ReturnType<typeof answerToolCall>
  readonly chip: Chip | null
}

/** What the window shows that a call is answered against. It is read at each call, so it is never stale. */
export interface ToolsView {
  /** The Tasks page's scope (`tasksScopeOf`): its filter, sort and grouping are those of this board and view. */
  readonly scope: string
  /** Every task of the board the window holds. */
  readonly tasks: readonly Task[]
  /** The Tasks page's tasks through its view, before the filter bar; every task when it is left out. */
  readonly inView?: readonly Task[]
  /** Every run the window holds, for `query(subject: 'runs')` and Tracks tools. */
  readonly runs?: readonly RunSummary[]
  /** Every Queue item the window holds, for `highlight` and `open` on the Queue. */
  readonly queueItems?: readonly QueueItem[]
  /** Declared phase names across the board's workflows (union of run phases when omitted). */
  readonly phases?: readonly string[]
  /** Wait time in ms per run id (e.g. from `run.usage`). */
  readonly waitMsByRun?: ReadonlyMap<string, number | null>
  readonly ask?: AskLookup
  /** The board the window shows, which a body is read from. Null when none is open. */
  readonly board?: string | null
  /** Told of each call the window answered, so the ask box can write its line. */
  readonly answered?: (call: AnsweredCall) => void
}

/**
 * Answers one request and gives the reply's params. The corpus and the Tasks page's scope are brought up to date first,
 * so the call is checked against what the window shows now (0.9). A request past its deadline is not answered: the
 * shell has told the agent that the window was silent.
 */
export function replyTo(
  store: UiStore,
  request: UiToolsRequestOutput,
  view: ToolsView,
  now: Date,
  bodies?: ReadonlyMap<string, string | null>,
) {
  if (now.getTime() > request.deadline) return null
  store.dispatch({
    type: 'user/corpus_loaded',
    corpus: corpusOf(view.tasks, view.inView, {
      runs: view.runs,
      queueItems: view.queueItems,
      phases: view.phases,
    }),
  })
  store.dispatch({ type: 'user/tasks_scoped', scope: view.scope })
  const before = store.get().chips.length
  const reply = answerToolCall(
    store,
    { caller: request.caller, message: request.message, withheld: request.withheld },
    {
      tasks: view.tasks,
      runs: view.runs,
      queueItems: view.queueItems,
      phases: view.phases,
      nowMs: now.getTime(),
      waitMsByRun: view.waitMsByRun,
      at: now.toISOString(),
      ask: view.ask,
      bodies,
    },
  )
  const chips = store.get().chips
  const chip = chips.length > before ? (chips.at(-1) ?? null) : null
  view.answered?.({ caller: request.caller, message: request.message, reply, chip })
  return { requestId: request.requestId, ...reply }
}

/**
 * The bodies of `ids`, read with one `task.bodies`: each as `task.get` gives it, the board's line loaded once for all.
 * The window's own rows carry none. An id the daemon gave no body for has none here.
 */
async function readBodies(owner: OwnerClient, board: string, ids: readonly string[]) {
  const { bodies } = await owner.rpc('task.bodies', { board, ids: [...ids] })
  return new Map(ids.map((id) => [id, bodies.find((each) => each.id === id)?.body ?? null] as const))
}

/**
 * Starts answering. `view` is called for each request. The result stops it. A `query` that asks for bodies waits for
 * them, and any other call is answered at once.
 */
export async function serveTools(
  owner: OwnerClient,
  store: UiStore,
  view: () => ToolsView,
  clock: () => Date = () => new Date(),
): Promise<Unsubscribe> {
  const send = (params: ReturnType<typeof replyTo>) => {
    if (params === null) return
    owner.rpc('ui_tools.reply', params).catch((error: unknown) => {
      console.error('collide: could not send the answer to a tools/call', error)
    })
  }
  return owner.subscribe((event) => {
    if (event.method !== 'ui_tools.request') return
    const request = event.params
    const now = view()
    const wanted = bodiesWanted(
      { caller: request.caller, message: request.message, withheld: request.withheld },
      now,
    )
    if (wanted.length === 0) return send(replyTo(store, request, now, clock()))
    const failed = (message: string) =>
      clock().getTime() > request.deadline ? null : { requestId: request.requestId, ...refusal(message) }
    if (now.board == null) return send(failed('no board is open, so no body can be read'))
    readBodies(owner, now.board, wanted).then(
      (bodies) => send(replyTo(store, request, view(), clock(), bodies)),
      (failure: unknown) =>
        send(failed(`a body could not be read: ${failure instanceof Error ? failure.message : String(failure)}`)),
    )
  })
}
