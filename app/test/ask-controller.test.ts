import { describe, expect, test } from 'vitest'
import { type AskController, createAsk } from '../src/ask/controller.ts'
import { runOfChip } from '../src/ask/model.ts'
import { FakeOwner } from '../src/owner/fake.ts'
import { OwnerError } from '../src/owner/client.ts'
import type { AgentEventOutput, AskOutcomeOutput, ConfigGetResultOutput } from '../src/owner/generated.ts'
import { type ToolsView, type UiStore, corpusOf, createUiStore, replyTo } from '../src/ui/index.ts'
import { LARDER_TASKS, larder } from './support/larder.ts'

// The ask box over a fake owner (ts-0203-xn; 0.11, The ask box): the window starts an ask with `ask.start`, answers the
// agent's calls as `serveTools` does, follows the stream, and writes what happened. The ports of S6's `mcp.test.ts`
// ("launches the configured agent, relays its tool calls and the end" and "reports an agent that read but changed
// nothing, and a failure") are here and in `browser/bridge-ask.spec.ts`, which runs the same ask through a daemon.

const BOARD = 'b-larder'
const SCOPE = `${BOARD}\n`
const ASK = 'ask-1'

type ConfigEntry = ConfigGetResultOutput['entries'][number]
const entry = (key: string, value: unknown): ConfigEntry => ({ key, layer: 'default', secret: false, value })

interface Rig {
  readonly owner: FakeOwner
  readonly store: UiStore
  readonly ask: AskController
  readonly view: ToolsView
  /** The ms the window's clock shows. */
  clock: number
  /** The agent calls a tool: the request reaches the window as `ui_tools.request`. */
  readonly call: (name: string, args: unknown, caller?: string) => void
  readonly event: (event: AgentEventOutput) => void
  readonly outcome: (outcome: AskOutcomeOutput) => void
  readonly starts: () => Array<Record<string, unknown>>
}

const FINISHED: AskOutcomeOutput = {
  end: { type: 'finished' },
  cost: { type: 'reported', cost: { amount: 0.006, currency: 'USD' } },
  quality: 'exact',
}

async function rig(agent: { id: string; kind: string; model: string | null } = ROW): Promise<Rig> {
  const owner = new FakeOwner()
  owner.handle('config.get', (params) => {
    if (params.key === 'ask.agent') return { entries: [entry('ask.agent', agent.id)] }
    if (params.key === `agents.${agent.id}`) {
      return {
        entries: [entry(`agents.${agent.id}.kind`, agent.kind), entry(`agents.${agent.id}.model`, agent.model)],
      }
    }
    throw new OwnerError(-32602, `no setting \`${String(params.key)}\``)
  })
  owner.handle('ask.start', () => ({}))
  owner.handle('ask.cancel', () => ({}))
  const store = createUiStore()
  const state = { clock: 1_000 }
  const ask = createAsk({ owner, board: () => BOARD, now: () => state.clock, newId: () => ASK })
  await ask.attach()
  const view: ToolsView = { scope: SCOPE, tasks: LARDER_TASKS, ask: ask.lookup, answered: ask.answered }
  const out: Rig = {
    owner,
    store,
    ask,
    view,
    get clock() {
      return state.clock
    },
    set clock(ms: number) {
      state.clock = ms
    },
    call(name, args, caller = ASK) {
      const message = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }
      const request = { requestId: 'r1', caller, message, deadline: state.clock + 10_000 }
      replyTo(store, request as never, view, new Date(state.clock))
    },
    event(event) {
      owner.push({ method: 'ask.event', params: { ask: ASK, event } })
    },
    outcome(outcome) {
      owner.push({ method: 'ask.outcome', params: { ask: ASK, outcome } })
    },
    starts: () => owner.calls.filter((each) => each.method === 'ask.start').map((each) => each.params as never),
  }
  return out
}
const ROW = { id: 'claude-haiku', kind: 'claude-code', model: 'haiku' }

const latest = (r: Rig) => r.ask.get().runs.at(-1)!
const lines = (r: Rig) => latest(r).lines.map((line) => line.text)

describe('starting an ask', () => {
  test('sends the window board, the agent ask.agent names and the request, with an id of its own', async () => {
    const r = await rig()
    await r.ask.start('  show the larder  ')
    expect(r.starts()).toEqual([{ ask: ASK, board: BOARD, agent: 'claude-haiku', request: 'show the larder' }])
  })

  test('marks the ask withheld when the daemon answers the start with withheld', async () => {
    const r = await rig()
    r.owner.handle('ask.start', () => ({ withheld: true }))
    await r.ask.start('show the larder')
    expect(latest(r).withheld).toBe(true)
  })

  test('an answer with no flag leaves the ask not withheld', async () => {
    const r = await rig()
    await r.ask.start('show the larder')
    expect(latest(r).withheld).toBe(false)
  })

  test('reads ask.agent for the board at each ask, so a change in Settings is the next ask', async () => {
    const r = await rig()
    await r.ask.start('one')
    const reads = r.owner.calls.filter((each) => each.method === 'config.get')
    expect(reads[0]!.params).toEqual({ key: 'ask.agent', board: BOARD })
  })

  test('names the agent in the box once it is read, with its kind and model', async () => {
    const r = await rig()
    await r.ask.open()
    await new Promise((done) => setTimeout(done, 0))
    expect(r.ask.get().agent).toBe('claude-haiku (Claude Code, haiku)')
    expect(r.ask.get().open).toBe(true)
  })

  test('names an ACP agent and an entry with no model in the same way', async () => {
    const r = await rig({ id: 'opencode-local', kind: 'acp', model: null })
    await r.ask.start('q')
    expect(latest(r).agent).toBe('opencode-local (ACP agent)')
  })

  test('does nothing for an empty request, and nothing while an ask runs', async () => {
    const r = await rig()
    await r.ask.start('   ')
    expect(r.starts()).toEqual([])
    await r.ask.start('one')
    await r.ask.start('two')
    expect(r.starts()).toHaveLength(1)
  })

  test('with no board open, says so and starts nothing', async () => {
    const owner = new FakeOwner()
    const ask = createAsk({ owner, board: () => null })
    await ask.start('q')
    expect(ask.get().fail).toBe('no board is open; open a folder first')
    expect(owner.calls).toEqual([])
  })

  test('shows the text of a refusal before launch, and keeps the box open', async () => {
    const r = await rig()
    r.owner.handle('ask.start', () => {
      throw new OwnerError(-32000, 'this agent is not confined; acknowledge it in Agents first')
    })
    await r.ask.open()
    await r.ask.start('q')
    expect(r.ask.get().phase).toBe('failed')
    expect(r.ask.get().fail).toBe('this agent is not confined; acknowledge it in Agents first')
    expect(r.ask.get().open).toBe(true)
  })

  test('shows a red dot for a refusal when the box was shut', async () => {
    const r = await rig()
    r.owner.handle('ask.start', () => {
      throw new OwnerError(-32000, 'claude was not found on PATH')
    })
    await r.ask.start('q')
    expect(r.ask.get().unread).toBe(true)
  })

  test('says why when the settings cannot be read', async () => {
    const r = await rig()
    r.owner.handle('config.get', () => {
      throw new OwnerError(-32000, 'the settings file does not load')
    })
    await r.ask.start('q')
    expect(r.ask.get().fail).toContain('the settings file does not load')
    expect(r.starts()).toEqual([])
  })
})

describe('the lines, and the chip credited to the agent', () => {
  test('one line for each call the window answers, written by Collide from the answer', async () => {
    const r = await rig()
    await r.ask.start('show the ready tasks')
    r.clock = 3_400
    r.call('query', { subject: 'tasks' })
    r.clock = 4_600
    r.call('set_view', { surface: 'field', title: 'Larder', filter: { epic: ['plan:ep-001-lr'] } })
    expect(lines(r)).toEqual([
      'query tasks: 12 rows',
      'set_view: field filter "plan:ep-001-lr" in collections',
    ])
    expect(latest(r).lines.map((line) => line.kind)).toEqual(['call', 'change'])
    expect(latest(r).lines.map((line) => line.s)).toEqual([2.4, 3.6])
  })

  test('says how many rows a query returned of how many it found', async () => {
    const r = await rig()
    await r.ask.start('q')
    r.call('query', { subject: 'tasks', limit: 5 })
    expect(lines(r)[0]).toBe('query tasks: 5 of 12 rows')
  })

  test('show_groups and highlight lines are the chip statement of what changed', async () => {
    const r = await rig()
    await r.ask.start('q')
    r.call('show_groups', {
      surface: 'field',
      title: 'Groups',
      groups: [{ name: 'Data', ids: [larder(11), larder(12)], reason: 'both change saving' }],
    })
    r.call('highlight', { surface: 'field', ids: [larder(1)], note: 'start here' })
    expect(lines(r)).toEqual([
      '1 group, 2 tasks; 10 not grouped',
      'highlight: 1 task on field',
    ])
  })

  test('a refused call has a line that says so and a call that changed nothing says that', async () => {
    const r = await rig()
    await r.ask.start('q')
    r.call('show_groups', {
      surface: 'field',
      title: 't',
      groups: [{ name: 'a', ids: ['plan:ts-9999-zz'], reason: 'r' }],
    })
    r.call('set_view', { surface: 'field', title: 'x', filter: { status: ['ready'] } })
    r.call('set_view', { surface: 'field', title: 'x', filter: { status: ['ready'] } })
    expect(lines(r)[0]).toMatch(/^show_groups: refused, unknown task id plan:ts-9999-zz/)
    expect(lines(r)[2]).toBe('set_view: nothing changed')
    expect(latest(r).calls).toBe(3)
  })

  test('the chip is credited to the agent and model the box named, and the ask finds it by its id', async () => {
    const r = await rig()
    await r.ask.start('q')
    r.call('set_view', { surface: 'field', title: 'Larder', filter: { status: ['ready'] } })
    const chip = r.store.get().chips[0]!
    expect(chip.source).toEqual({ kind: 'agent', agent: 'claude-haiku', model: 'haiku' })
    expect(runOfChip(r.ask.get(), chip.id)?.id).toBe(ASK)
    expect(latest(r).changes).toEqual([chip.id])
  })

  test('a call of an external client is not a line of the ask, and its chip has no ask', async () => {
    const r = await rig()
    await r.ask.start('q')
    r.call('set_view', { surface: 'field', title: 'Theirs', filter: { status: ['ready'] } }, 'external')
    expect(lines(r)).toEqual([])
    const chip = r.store.get().chips[0]!
    expect(chip.source).toEqual({ kind: 'external' })
    expect(runOfChip(r.ask.get(), chip.id)).toBeNull()
  })

  test('a read of the agent is a line and counts, and a call of another kind is no line', async () => {
    const r = await rig()
    await r.ask.start('q')
    r.event({ type: 'tool_call', id: 't1', kind: 'read', tool: 'Read', input: { file_path: 'core/src/ask.rs' } })
    r.event({ type: 'tool_call', id: 't2', kind: 'other', tool: 'mcp__collide__query' })
    expect(lines(r)).toEqual(['Read core/src/ask.rs'])
    expect(latest(r).reads).toBe(1)
  })
})

describe('the end of an ask', () => {
  test('success closes the box, and the chip keeps the closing words of the last message', async () => {
    const r = await rig()
    await r.ask.open()
    await r.ask.start('show the larder')
    r.call('set_view', { surface: 'field', title: 'Larder', filter: { status: ['ready'] } })
    r.event({ type: 'message', text: 'Looking.' })
    r.event({ type: 'message', text: 'Showed the Larder tasks.' })
    r.outcome(FINISHED)
    expect(r.ask.get().phase).toBe('done')
    expect(r.ask.get().open).toBe(false)
    expect(latest(r).words).toBe('Looking.Showed the Larder tasks.')
    expect(latest(r).cost).toBe('$0.006')
  })

  test('an ask that read but changed nothing keeps the box open with the text and the words', async () => {
    const r = await rig()
    await r.ask.open()
    await r.ask.start('summarise yesterday')
    r.call('query', { subject: 'tasks' })
    r.event({ type: 'message', text: 'There is nothing to show on the board for this.' })
    r.outcome(FINISHED)
    expect(r.ask.get().fail).toBe('the agent finished without changing the screen (1 tool call, none changed anything)')
    expect(r.ask.get().open).toBe(true)
    expect(latest(r).words).toBe('There is nothing to show on the board for this.')
  })

  test('each failure text of 0.11 that an ask reaches shows with the box open', async () => {
    const ends: Array<[AskOutcomeOutput['end'], string]> = [
      [{ type: 'timed_out', after_s: 90 }, 'timed out after 90 s'],
      [{ type: 'stopped_at_budget', budget: { amount: 0.25, currency: 'USD' } }, 'stopped at the $0.25 budget'],
      [{ type: 'cancelled' }, 'cancelled'],
      [{ type: 'failed', text: 'agent error: boom' }, 'agent error: boom'],
      [{ type: 'failed', text: 'this agent cannot use HTTP MCP servers' }, 'this agent cannot use HTTP MCP servers'],
      [{ type: 'lost' }, 'the ask was lost; ask again'],
    ]
    for (const [end, words] of ends) {
      const r = await rig()
      await r.ask.open()
      await r.ask.start('q')
      r.outcome({ ...FINISHED, end })
      expect(r.ask.get().fail, words).toBe(words)
      expect(r.ask.get().open).toBe(true)
    }
  })

  test('a failure while the box is shut leaves a red dot, and opening the box takes it away', async () => {
    const r = await rig()
    await r.ask.start('q')
    r.outcome({ ...FINISHED, end: { type: 'timed_out', after_s: 5 } })
    expect(r.ask.get().unread).toBe(true)
    await r.ask.open()
    expect(r.ask.get().unread).toBe(false)
  })

  test('a failure after a change keeps the chip and its Undo', async () => {
    const r = await rig()
    await r.ask.start('q')
    r.call('set_view', { surface: 'field', title: 'Larder', filter: { status: ['ready'] } })
    r.outcome({ ...FINISHED, end: { type: 'timed_out', after_s: 5 } })
    expect(r.ask.get().phase).toBe('failed')
    expect(r.store.get().chips).toHaveLength(1)
    expect(r.store.get().undo?.chip).toBe(r.store.get().chips[0]!.id)
  })

  test('the stream of another ask is not this ask', async () => {
    const r = await rig()
    await r.ask.start('q')
    r.owner.push({ method: 'ask.event', params: { ask: 'ask-9', event: { type: 'message', text: 'not mine' } } })
    r.owner.push({ method: 'ask.outcome', params: { ask: 'ask-9', outcome: FINISHED } })
    expect(r.ask.get().phase).toBe('run')
    expect(latest(r).words).toBe('')
  })
})

describe('Cancel and closing the window', () => {
  test('Cancel sends ask.cancel for the ask, and the outcome then says cancelled', async () => {
    const r = await rig()
    await r.ask.open()
    await r.ask.start('q')
    await r.ask.cancel()
    expect(r.owner.calls.filter((each) => each.method === 'ask.cancel').map((each) => each.params)).toEqual([
      { ask: ASK },
    ])
    r.outcome({ ...FINISHED, end: { type: 'cancelled' } })
    expect(r.ask.get().fail).toBe('cancelled')
  })

  test('Cancel with no ask running sends nothing', async () => {
    const r = await rig()
    await r.ask.cancel()
    expect(r.owner.calls.filter((each) => each.method === 'ask.cancel')).toEqual([])
  })

  test('closing or reloading the window cancels the ask and writes its own text', async () => {
    const r = await rig()
    await r.ask.open()
    await r.ask.start('q')
    r.ask.windowClosing()
    expect(r.ask.get().fail).toBe('cancelled: the window was closed or reloaded')
    expect(r.owner.calls.filter((each) => each.method === 'ask.cancel')).toHaveLength(1)
    r.outcome({ ...FINISHED, end: { type: 'cancelled' } })
    expect(r.ask.get().fail).toBe('cancelled: the window was closed or reloaded')
  })

  test('closing the window with no ask running does nothing', async () => {
    const r = await rig()
    r.ask.windowClosing()
    expect(r.owner.calls).toEqual([])
  })
})

describe('what the ask changed, and what ends it', () => {
  test('Undo takes the change back, and a person edit of the filter ends the Undo of the chip', async () => {
    const r = await rig()
    await r.ask.start('q')
    r.call('set_view', { surface: 'field', title: 'Larder', filter: { status: ['ready'] } })
    const chip = r.store.get().chips[0]!
    expect(r.store.get().undo?.chip).toBe(chip.id)
    const filter = { ...r.store.get().screen.field.filter, text: 'x' }
    r.store.dispatch({ type: 'user/filter_set', surface: 'field', filter })
    expect(r.store.get().undo).toBeNull()
    expect(r.store.get().chips[0]!.undone).toBe(false)
  })

  test('Undo of the last change puts the screen as it was, and marks the chip undone', async () => {
    const r = await rig()
    await r.ask.start('q')
    const sort = { by: 'id', dir: 'desc' }
    r.call('set_view', { surface: 'field', title: 'Larder', filter: { status: ['ready'] }, sort })
    expect(r.store.get().screen.field.sort).toEqual({ by: 'id', dir: 'desc' })
    r.store.dispatch({ type: 'user/undo' })
    expect(r.store.get().screen.field.sort).toBeNull()
    expect(r.store.get().chips[0]!.undone).toBe(true)
  })
})

describe('the corpus', () => {
  test('is the window own: the tasks of the view are what a call is checked against', () => {
    expect(corpusOf(LARDER_TASKS).tasks).toHaveLength(12)
  })
})

// The box reads whether its agent is confined when it opens, so an idle box does not claim what is not so (ts-0210-mz).
describe('what the box knows of its agent before an ask', () => {
  interface Over {
    probe?: 'red' | 'green' | 'not tested'
    ack?: string | null
    usage?: 'fails' | 'no row'
    kind?: string
  }

  function standingRig(over: Over = {}) {
    const owner = new FakeOwner()
    owner.handle('config.get', (params) => {
      if (params.key === 'ask.agent') return { entries: [entry('ask.agent', 'mine')] }
      const entries = [entry('agents.mine.kind', over.kind ?? 'acp')]
      if (over.ack != null) entries.push(entry('agents.mine.acknowledged_unconfined', over.ack))
      return { entries }
    })
    owner.handle('ask.usage', () => {
      if (over.usage === 'fails') throw new OwnerError(-32000, 'the daemon cannot read the records')
      const test = { probe: over.probe ?? 'green' }
      const row = { agent: 'mine', asks_this_week: 0, asks: 'always', spend_quality: 'unreported', test }
      return { agents: over.usage === 'no row' ? [] : [row] } as never
    })
    const ask = createAsk({ owner, board: () => BOARD, now: () => 1_000, newId: () => ASK })
    return { owner, ask }
  }

  const opened = async (over?: Over) => {
    const r = standingRig(over)
    await r.ask.open()
    return r
  }

  test('asks for the usage of the agent ask.agent names, and nothing else', async () => {
    const r = await opened()
    expect(r.owner.calls.filter((each) => each.method === 'ask.usage').map((each) => each.params)).toEqual([
      { agents: ['mine'] },
    ])
  })

  test('a red agent that was acknowledged is red, with the date it was acknowledged', async () => {
    const r = await opened({ probe: 'red', ack: '2026-11-28' })
    expect(r.ask.get().standing).toEqual({ agent: 'mine', confinement: 'red', acknowledgedOn: '2026-11-28' })
  })

  test('a red agent nobody acknowledged is red with no date', async () => {
    const r = await opened({ probe: 'red' })
    expect(r.ask.get().standing).toEqual({ agent: 'mine', confinement: 'red', acknowledgedOn: null })
  })

  test('a green agent is confined', async () => {
    expect((await opened({ probe: 'green' })).ask.get().standing?.confinement).toBe('confined')
  })

  test('an ACP agent never tested is unchecked: its own settings decide, and no test has looked', async () => {
    expect((await opened({ probe: 'not tested' })).ask.get().standing?.confinement).toBe('unchecked')
  })

  test('a Claude entry never tested is confined: its pinned line has no write or command tool', async () => {
    const r = await opened({ probe: 'not tested', kind: 'claude-code' })
    expect(r.ask.get().standing?.confinement).toBe('confined')
  })

  test('a usage that cannot be read, or has no row for the agent, is unknown and never confined', async () => {
    expect((await opened({ usage: 'fails' })).ask.get().standing?.confinement).toBe('unknown')
    expect((await opened({ usage: 'no row' })).ask.get().standing?.confinement).toBe('unknown')
  })

  test('a date that is not a date is not shown', async () => {
    const r = await opened({ probe: 'red', ack: '<b>soon</b>' })
    expect(r.ask.get().standing?.acknowledgedOn).toBeNull()
  })

  test('is read again at each ask, so a test on the Agents page is the next ask', async () => {
    const r = standingRig({ probe: 'green' })
    await r.ask.start('one')
    expect(r.owner.calls.filter((each) => each.method === 'ask.usage')).toHaveLength(1)
    expect(r.ask.get().standing?.confinement).toBe('confined')
  })
})
