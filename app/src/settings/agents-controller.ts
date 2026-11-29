// The Agents page's controller (ts-0210-mz; 0.7, Agent entries and Test this agent): it reads the agents' entries, the
// usage of each and the versions, and writes what the person changes with `config.set` as it is set. There is no
// unsaved state and no Save: a field is a call. It holds no React, so a test drives it over a fake owner;
// `useAgents.ts` mounts it for the page.
//
// Writes go to the user's own settings (`layer: 'user'`, no board), where agents live: a command in a file a repo
// commits would run on a teammate's Mac. A refusal is kept as the daemon worded it, under the field it came from.
import type { AgentVersions } from '../loop/types.ts'
import { type OwnerClient, toOwnerError } from '../owner/index.ts'
import type { Entry, Usage } from './agents-model.ts'
import { NOT_CONFINED_WORDS, acknowledgeAllowed } from './agents-model.ts'
import type { Problem } from './model.ts'

export interface AgentsData {
  readonly entries: readonly Entry[]
  /** The usage of each entry, or null when `ask.usage` could not be read (see `AgentsState.usageError`). */
  readonly usage: readonly Usage[] | null
  readonly askAgent: string | null
  readonly notices: readonly string[]
  readonly problems: readonly Problem[]
  /** The `claude` versions the chips show; null when the daemon could not say. */
  readonly versions: AgentVersions | null
}

export interface AgentsState {
  readonly phase: 'loading' | 'ready' | 'failed'
  /** Why the entries could not be read. */
  readonly error: string | null
  readonly data: AgentsData | null
  /** Why the usage could not be read: no test result is then known, and no card says one is green. */
  readonly usageError: string | null
  /** The last refusal of each key (`agents.<id>.<field>`, or `agents.<id>` for a removal), in the daemon's words. */
  readonly refused: Readonly<Record<string, string>>
  /** The agent being tested now, or null. */
  readonly testing: string | null
  /** Why the last test of an agent could not run, by id. */
  readonly testErrors: Readonly<Record<string, string>>
  /** What the last change that worked did, in a sentence. */
  readonly said: string | null
  /** Why the Ask box's agent was not changed. */
  readonly pickRefusal: string | null
}

export interface NewAgent {
  readonly kind: 'acp' | 'external'
  readonly id: string
  /** The command Collide starts (ACP only). */
  readonly command?: string
  /** Its arguments (ACP only), one each. */
  readonly args?: readonly string[]
}

export interface AgentsDeps {
  readonly owner: OwnerClient
  /** The board the page is for, read at each call. */
  readonly board: () => string | null
  /** The window's clock, in ms. */
  readonly now?: () => number
  /** Makes the id of a test's ask. It is never `external`. */
  readonly newId?: () => string
  /** A change was written: the rest of Settings reads again. */
  readonly changed?: () => void
}

export interface AgentsController {
  readonly get: () => AgentsState
  readonly subscribe: (listener: () => void) => () => void
  readonly load: () => Promise<void>
  /** Sets one field of an entry. `null` clears it. True when the daemon took it. */
  readonly setField: (id: string, field: string, value: unknown) => Promise<boolean>
  /** Adds an entry. The daemon's words when it was refused, or null. */
  readonly add: (agent: NewAgent) => Promise<string | null>
  /** Removes an entry. The daemon's words when it was refused, or null. */
  readonly remove: (id: string) => Promise<string | null>
  /** Makes `id` the agent the Ask box uses. */
  readonly pick: (id: string) => Promise<void>
  /** Runs Test this agent, then reads the usage, which holds the result. */
  readonly test: (id: string) => Promise<void>
  /** Writes today's date as the acknowledgement of a red agent. The words of a refusal, or null. */
  readonly acknowledge: (id: string) => Promise<string | null>
}

const START: AgentsState = {
  phase: 'loading',
  error: null,
  data: null,
  usageError: null,
  refused: {},
  testing: null,
  testErrors: {},
  said: null,
  pickRefusal: null,
}

const NO_BOARD = 'Open a board to see its agents.'
const NOT_RED = 'Only an agent whose test was red is acknowledged.'

let counter = 0
const freshId = () => `test-${Date.now().toString(36)}-${(counter += 1)}`

const pad = (n: number) => String(n).padStart(2, '0')
const dateOf = (ms: number) => {
  const day = new Date(ms)
  return `${day.getFullYear()}-${pad(day.getMonth() + 1)}-${pad(day.getDate())}`
}

/** The ids the listing names, in order. */
function idsOf(entries: readonly Entry[]): string[] {
  const ids: string[] = []
  for (const entry of entries) {
    const id = /^agents\.([^.]+)\./.exec(entry.key)?.[1]
    if (id !== undefined && !ids.includes(id)) ids.push(id)
  }
  return ids
}

export function createAgents(deps: AgentsDeps): AgentsController {
  const { owner, board } = deps
  const now = deps.now ?? Date.now
  const newId = deps.newId ?? freshId
  let state = START
  const listeners = new Set<() => void>()
  const set = (change: Partial<AgentsState>) => {
    state = { ...state, ...change }
    for (const listener of [...listeners]) listener()
  }

  async function readVersions(): Promise<AgentVersions | null> {
    try {
      const { agents } = await owner.rpc('daemon.agent_versions')
      return agents.find((each) => each.agent === 'claude') ?? agents[0] ?? null
    } catch {
      // The chips are an extra: a daemon that cannot read the versions leaves the page working.
      return null
    }
  }

  async function readUsage(ids: readonly string[]): Promise<{ usage: readonly Usage[] | null; why: string | null }> {
    try {
      return { usage: (await owner.rpc('ask.usage', { agents: [...ids] })).agents, why: null }
    } catch (failure) {
      return { usage: null, why: toOwnerError(failure).message }
    }
  }

  async function load(): Promise<void> {
    const at = board()
    if (at === null) {
      set({ phase: 'failed', error: NO_BOARD })
      return
    }
    if (state.data === null) set({ phase: 'loading' })
    try {
      const [listed, asked, versions] = await Promise.all([
        owner.rpc('config.get', { board: at, key: 'agents', with_problems: true }),
        owner.rpc('config.get', { board: at, key: 'ask.agent' }),
        readVersions(),
      ])
      const named = asked.entries.find((each) => each.key === 'ask.agent')?.value
      const { usage, why } = await readUsage(idsOf(listed.entries))
      set({
        phase: 'ready',
        error: null,
        usageError: why,
        data: {
          entries: listed.entries,
          usage,
          askAgent: typeof named === 'string' ? named : null,
          notices: listed.notices ?? [],
          problems: listed.problems ?? [],
          versions,
        },
      })
    } catch (failure) {
      set({ phase: 'failed', error: toOwnerError(failure).message })
    }
  }

  /** One `config.set` of the user's layer. The daemon's words when it was refused, or null. */
  async function write(key: string, value: unknown): Promise<string | null> {
    try {
      await owner.rpc('config.set', { key, value, layer: 'user', secret: false })
    } catch (failure) {
      return toOwnerError(failure).message
    }
    return null
  }

  const kept = async () => {
    await load()
    deps.changed?.()
  }

  const without = (key: string) => {
    const { [key]: _gone, ...rest } = state.refused
    return rest
  }

  const rowOf = (id: string) => state.data?.usage?.find((each) => each.agent === id)

  return {
    get: () => state,
    subscribe(listener) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
    load,
    async setField(id, field, value) {
      const key = `agents.${id}.${field}`
      set({ said: null })
      const refused = await write(key, value)
      if (refused !== null) {
        set({ refused: { ...state.refused, [key]: refused } })
        return false
      }
      set({ refused: without(key) })
      await kept()
      return true
    },
    async add(agent) {
      const id = agent.id.trim()
      if (id === '') return 'Give the agent a name.'
      const command = (agent.command ?? '').trim()
      if (agent.kind === 'acp' && command === '') return 'Give the command Collide starts.'
      const value =
        agent.kind === 'external'
          ? { kind: 'external' }
          : {
              kind: 'acp',
              command,
              ...((agent.args ?? []).length === 0 ? {} : { args: agent.args }),
              read: ['<board root>'],
              tools: ['read', 'search'],
            }
      set({ said: null })
      const refused = await write(`agents.${id}`, value)
      if (refused !== null) return refused
      set({ said: `Added ${id} to your settings. Test it before you ask with it.` })
      await kept()
      return null
    },
    async remove(id) {
      const key = `agents.${id}`
      set({ said: null })
      const refused = await write(key, null)
      if (refused !== null) {
        set({ refused: { ...state.refused, [key]: refused } })
        return refused
      }
      set({ refused: without(key), said: `Removed ${id} from your settings.` })
      await kept()
      return null
    },
    async pick(id) {
      set({ said: null, pickRefusal: null })
      const test = rowOf(id)?.test
      const acknowledged = state.data?.entries.some(
        (each) => each.key === `agents.${id}.acknowledged_unconfined` && typeof each.value === 'string',
      )
      if (test?.probe === 'red' && acknowledged !== true) {
        set({ pickRefusal: NOT_CONFINED_WORDS })
        return
      }
      const refused = await write('ask.agent', id)
      if (refused !== null) {
        set({ pickRefusal: refused })
        return
      }
      set({ said: `The Ask box uses ${id} from now on.` })
      await kept()
    },
    async test(id) {
      const kind = state.data?.entries.find((each) => each.key === `agents.${id}.kind`)?.value
      if (state.testing !== null || kind === 'external') return
      const { [id]: _old, ...otherErrors } = state.testErrors
      set({ testing: id, testErrors: otherErrors, said: null })
      let notRun: string | null = null
      try {
        const result = await owner.rpc('ask.test', { ask: newId(), agent: id })
        notRun = result.failure ?? null
      } catch (failure) {
        notRun = toOwnerError(failure).message
      }
      // A test that ran is kept by the daemon with the agent's other asks: the page reads it back from the usage. One
      // that did not run, for want of a board or of the agent, leaves no record, so its words come from the answer.
      const ids = idsOf(state.data?.entries ?? [])
      const { usage, why } = await readUsage(ids)
      const kept = usage?.find((each) => each.agent === id)?.test.result != null
      set({
        testing: null,
        usageError: why,
        ...(notRun === null || kept ? {} : { testErrors: { ...state.testErrors, [id]: notRun } }),
        ...(state.data === null ? {} : { data: { ...state.data, usage } }),
      })
    },
    async acknowledge(id) {
      if (!acknowledgeAllowed(rowOf(id)?.test)) return NOT_RED
      const refused = await write(`agents.${id}.acknowledged_unconfined`, dateOf(now()))
      if (refused !== null) return refused
      await kept()
      return null
    },
  }
}
