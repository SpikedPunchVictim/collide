// The window's answer to the endpoint (0.2): each `ui_tools.request` the shell sends is a `tools/call` an agent made.
// `serveTools` reads the call, applies it to the live UI state and sends the result with the rpc `ui_tools.reply`.
// It holds no React, so a test drives it over a fake owner; `useUiTools` mounts it for the life of the window.
import type { Task } from '../field/types.ts'
import type { OwnerClient, Unsubscribe } from '../owner/client.ts'
import type { UiToolsRequestOutput } from '../owner/generated.ts'
import { type AskLookup, answerToolCall, corpusOf } from './call.ts'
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
  /** The Field's scope (`fieldScopeOf`): its filter, sort and grouping are those of this board and view. */
  readonly scope: string
  /** Every task of the board the window holds. */
  readonly tasks: readonly Task[]
  /** The Field's tasks through its view, before the filter bar; every task when it is left out. */
  readonly inView?: readonly Task[]
  readonly ask?: AskLookup
  /** Told of each call the window answered, so the ask box can write its line. */
  readonly answered?: (call: AnsweredCall) => void
}

/**
 * Answers one request and gives the reply's params. The corpus and the Field's scope are brought up to date first, so
 * the call is checked against what the window shows now (0.9). A request past its deadline is not answered: the shell
 * has told the agent that the window was silent.
 */
export function replyTo(store: UiStore, request: UiToolsRequestOutput, view: ToolsView, now: Date) {
  if (now.getTime() > request.deadline) return null
  store.dispatch({ type: 'user/corpus_loaded', corpus: corpusOf(view.tasks, view.inView) })
  store.dispatch({ type: 'user/field_scoped', scope: view.scope })
  const before = store.get().chips.length
  const reply = answerToolCall(
    store,
    { caller: request.caller, message: request.message },
    { tasks: view.tasks, at: now.toISOString(), ask: view.ask },
  )
  const chips = store.get().chips
  const chip = chips.length > before ? (chips.at(-1) ?? null) : null
  view.answered?.({ caller: request.caller, message: request.message, reply, chip })
  return { requestId: request.requestId, ...reply }
}

/** Starts answering. `view` is called for each request. The result stops it. */
export async function serveTools(
  owner: OwnerClient,
  store: UiStore,
  view: () => ToolsView,
  clock: () => Date = () => new Date(),
): Promise<Unsubscribe> {
  return owner.subscribe((event) => {
    if (event.method !== 'ui_tools.request') return
    const params = replyTo(store, event.params, view(), clock())
    if (params === null) return
    owner.rpc('ui_tools.reply', params).catch((error: unknown) => {
      console.error('collide: could not send the answer to a tools/call', error)
    })
  })
}
