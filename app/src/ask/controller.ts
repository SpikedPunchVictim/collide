// The ask box's controller (ts-0203-xn): it starts an ask, follows its stream, writes the box's lines from the calls
// the window answers, and says who made a chip. It holds no React, so a test drives it over a fake owner; `useAsk.ts`
// mounts it for the window.
import type { OwnerClient, Unsubscribe } from '../owner/client.ts'
import { countWords } from '../lib/format.ts'
import type { AskLookup } from '../ui/call.ts'
import type { AnsweredCall } from '../ui/serve.ts'
import { cleanText } from '../ui/validate.ts'
import { type DescribeView, describeRequest } from './describe.ts'
import { type AskAction, type AskKind, type AskState, type Standing, askReducer, initialAsk } from './model.ts'

export interface AskDeps {
  readonly owner: OwnerClient
  /** The board the window shows, read at each ask. */
  readonly board: () => string | null
  /** The window's clock, in ms. */
  readonly now?: () => number
  /** Makes the id of an ask. It is never `external`, which names a client outside the window. */
  readonly newId?: () => string
}

export interface AskController {
  readonly get: () => AskState
  readonly subscribe: (listener: () => void) => () => void
  /** Opens the box, and reads which agent it will ask. */
  readonly open: () => Promise<void>
  readonly close: () => void
  readonly start: (request: string) => Promise<void>
  /**
   * Describe what to show (ts-0206-nf): an ask from the filter bar's box, scoped to the Tasks page's view. The request
   * names the view in a preamble Collide writes (`describeRequest`), and the window answers only `query` and
   * `set_view`.
   */
  readonly describe: (words: string, view: DescribeView) => Promise<void>
  readonly cancel: () => Promise<void>
  /** The window is closing or reloading: the ask is cancelled, and the box says why. */
  readonly windowClosing: () => void
  /** A chip was saved as a view of this name. */
  readonly savedAs: (chip: string, name: string) => void
  /** Who made the change of an ask, for the chip (`ToolsView.ask`). */
  readonly lookup: AskLookup
  /** Writes the line of a call the window answered (`ToolsView.answered`). */
  readonly answered: (call: AnsweredCall) => void
  /** Starts listening for the asks' stream. */
  readonly attach: () => Promise<Unsubscribe>
}

/** How the box names a kind of agent entry (0.7). */
const KIND_WORDS: Readonly<Record<string, string>> = {
  'claude-code': 'Claude Code',
  acp: 'ACP agent',
  external: 'External client',
}

interface Agent {
  readonly id: string
  readonly model: string
  readonly standing: Standing
  /** `claude-haiku (Claude Code, haiku)`. */
  readonly label: string
}

const messageOf = (failure: unknown) => (failure instanceof Error ? failure.message : String(failure))

/**
 * Whether the agent is confined, from its last test and its kind (see [`Standing`]). A usage that cannot be read is
 * `unknown`.
 */
async function confinementOf(owner: OwnerClient, agent: string, kind: string): Promise<Standing['confinement']> {
  try {
    const { agents } = await owner.rpc('ask.usage', { agents: [agent] })
    const probe = agents.find((each) => each.agent === agent)?.test.probe
    if (probe === undefined) return 'unknown'
    if (probe === 'red') return 'red'
    if (probe === 'green') return 'confined'
    return kind === 'claude-code' ? 'confined' : 'unchecked'
  } catch {
    // The box does not claim a confinement it could not check.
    return 'unknown'
  }
}

/** The agent `ask.agent` names for the board, with its kind and model. The settings say which: no picker. */
async function readAgent(owner: OwnerClient, board: string): Promise<Agent> {
  const asked = await owner.rpc('config.get', { key: 'ask.agent', board })
  const named = asked.entries.find((entry) => entry.key === 'ask.agent')?.value
  if (typeof named !== 'string' || named === '') throw new Error('ask.agent names no agent')
  const id = cleanText(named, 80)
  let kind = ''
  let model = ''
  let acknowledgedOn: string | null = null
  try {
    const found = await owner.rpc('config.get', { key: `agents.${named}`, board })
    const value = (field: string) => found.entries.find((entry) => entry.key === `agents.${named}.${field}`)?.value
    if (typeof value('kind') === 'string') kind = value('kind') as string
    if (typeof value('model') === 'string') model = cleanText(value('model') as string, 80)
    const date = value('acknowledged_unconfined')
    if (typeof date === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(date)) acknowledgedOn = date
  } catch {
    // The entry is named by its id alone; the ask itself says what is wrong with it.
  }
  const word = kind === '' ? '' : (KIND_WORDS[kind] ?? cleanText(kind, 40))
  const detail = [word, model].filter((each) => each !== '').join(', ')
  const confinement = await confinementOf(owner, named, kind)
  const label = detail === '' ? id : `${id} (${detail})`
  return { id, model, label, standing: { agent: id, confinement, acknowledgedOn } }
}

/** The name of the tool of a `tools/call` message, as plain text. */
function toolOf(message: unknown): string {
  const params = (message as { params?: { name?: unknown } } | null)?.params
  return typeof params?.name === 'string' ? cleanText(params.name, 40) : 'call'
}

/** The line for a call the window answered: Collide's words, from the reply and the chip, not the agent's. */
function lineOf(call: AnsweredCall): string {
  const name = toolOf(call.message)
  const said = call.reply.content[0]?.text ?? ''
  if (call.reply.isError) return `${name}: refused, ${said.replace(/^Error: /, '')}`
  if (call.chip !== null) return call.chip.statement
  if (name === 'query') {
    const found = JSON.parse(said) as { total: number; returned: number }
    const rows = found.returned === found.total
      ? countWords(found.returned)
      : `${countWords(found.returned)} of ${countWords(found.total)}`
    return `query tasks: ${rows} rows`
  }
  return `${name}: nothing changed`
}

let counter = 0
const freshId = () => `ask-${Date.now().toString(36)}-${(counter += 1)}`

export function createAsk(deps: AskDeps): AskController {
  const { owner, board } = deps
  const now = deps.now ?? Date.now
  const newId = deps.newId ?? freshId
  let state = initialAsk()
  let starting = false
  const listeners = new Set<() => void>()
  const dispatch = (action: AskAction) => {
    const next = askReducer(state, action)
    if (next === state) return
    state = next
    for (const listener of [...listeners]) listener()
  }
  const running = () => (state.phase === 'run' ? (state.runs.at(-1) ?? null) : null)
  const cancelAsk = (id: string) =>
    owner.rpc('ask.cancel', { ask: id }).then(
      () => undefined,
      (failure: unknown) => {
        console.error('collide: could not cancel the ask', failure)
      },
    )

  /** Starts an ask from a box. `wire` makes the request the daemon gets from the person's words. */
  async function launch(request: string, kind: AskKind, wire: (text: string) => string): Promise<void> {
    const text = request.trim()
    if (text === '' || starting || state.phase === 'run') return
    starting = true
    try {
      const at = board()
      if (at === null) {
        dispatch({ type: 'ask/refused', request: text, text: 'no board is open; open a folder first', kind })
        return
      }
      let agent: Agent
      try {
        agent = await readAgent(owner, at)
      } catch (failure) {
        const why = `could not read the ask agent: ${messageOf(failure)}`
        dispatch({ type: 'ask/refused', request: text, text: why, kind })
        return
      }
      const id = newId()
      dispatch({ type: 'ask/agent_read', agent: agent.label, standing: agent.standing })
      dispatch({
        type: 'ask/started',
        id,
        request: text,
        agentId: agent.id,
        model: agent.model,
        agent: agent.label,
        at: now(),
        kind,
      })
      try {
        const started = await owner.rpc('ask.start', { ask: id, board: at, agent: agent.id, request: wire(text) })
        if (started.withheld === true) dispatch({ type: 'ask/withheld', id })
      } catch (failure) {
        dispatch({ type: 'ask/refused', request: text, text: messageOf(failure), kind })
      }
    } finally {
      starting = false
    }
  }

  return {
    get: () => state,
    subscribe(listener) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
    async open() {
      dispatch({ type: 'ask/opened' })
      const at = board()
      if (at === null) return
      try {
        const agent = await readAgent(owner, at)
        dispatch({ type: 'ask/agent_read', agent: agent.label, standing: agent.standing })
      } catch {
        // Starting an ask says what is wrong with the settings; the box only names the agent when it can.
      }
    },
    close: () => dispatch({ type: 'ask/closed' }),
    start: (request) => launch(request, 'ask', (text) => text),
    describe: (words, view) => launch(words, 'describe', (text) => describeRequest(view, text)),
    async cancel() {
      const run = running()
      if (run !== null) await cancelAsk(run.id)
    },
    windowClosing() {
      const run = running()
      if (run === null) return
      dispatch({ type: 'ask/window_closing', id: run.id, at: now() })
      void cancelAsk(run.id)
    },
    savedAs: (chip, name) => dispatch({ type: 'ask/view_saved', chip, name }),
    lookup(askId) {
      const run = state.runs.find((each) => each.id === askId)
      if (run === undefined) return null
      const model = run.model === '' ? 'unknown' : run.model
      return { agent: run.agentId, model, ...(run.kind === 'describe' ? { describe: true } : {}) }
    },
    answered(call) {
      const run = running()
      if (run === null || run.id !== call.caller) return
      dispatch({
        type: 'ask/answered',
        id: run.id,
        text: lineOf(call),
        chip: call.chip?.id ?? null,
        at: now(),
      })
    },
    attach() {
      return owner.subscribe((event) => {
        if (event.method === 'ask.event') {
          dispatch({ type: 'ask/event', id: event.params.ask, event: event.params.event, at: now() })
        } else if (event.method === 'ask.outcome') {
          dispatch({ type: 'ask/ended', id: event.params.ask, outcome: event.params.outcome, at: now() })
        }
      })
    },
  }
}
