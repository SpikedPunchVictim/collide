import { describe, expect, test } from 'vitest'
import { FakeOwner } from '../src/owner/fake.ts'
import { OwnerError } from '../src/owner/client.ts'
import type {
  AskUsageResultOutput,
  ConfigGetResultOutput,
  ConfigSetParamsInput,
  DaemonAgentVersionsResultOutput,
} from '../src/owner/generated.ts'
import { createAgents } from '../src/settings/agents-controller.ts'
import { NOT_CONFINED_WORDS } from '../src/settings/agents-model.ts'

// The Agents page's controller over a fake owner (ts-0210-mz): it reads the entries, the usage and the versions, writes
// each field with `config.set` as it is set (no Save, no unsaved state), adds and removes an entry, picks the ask
// agent, tests an agent and acknowledges a red one. The daemon's own words for a refusal are kept as they came.

const BOARD = 'b-larder'
const NOW = new Date(2026, 10, 29, 12, 0).getTime()
type Entry = ConfigGetResultOutput['entries'][number]
type Usage = AskUsageResultOutput['agents'][number]

const entry = (id: string, field: string, value: unknown, layer: Entry['layer'] = 'default'): Entry =>
  ({ key: `agents.${id}.${field}`, layer, secret: false, ...(value === undefined ? {} : { value }) }) as Entry

const claude = (): Entry[] => [
  entry('claude-haiku', 'kind', 'claude-code'),
  entry('claude-haiku', 'read', ['<board root>']),
  entry('claude-haiku', 'tools', ['read', 'search']),
  entry('claude-haiku', 'timeout_s', 180),
]
const acp = (extra: Entry[] = []): Entry[] => [
  entry('mine', 'kind', 'acp', 'user'),
  entry('mine', 'command', 'fake', 'user'),
  entry('mine', 'timeout_s', 180),
  ...extra,
]
const external = (): Entry[] => [entry('client', 'kind', 'external', 'user')]

const fresh = (agent: string): Usage => ({
  agent,
  asks_this_week: 0,
  asks: 'always',
  spend_quality: 'unreported',
  test: { probe: 'not tested' },
})

interface World {
  entries: Entry[]
  usage: Usage[] | 'fails'
  askAgent: string
  notices: string[]
  setRefusal: ((params: ConfigSetParamsInput) => string | null) | null
}

function rig(world: Partial<World> = {}) {
  const state: World = {
    entries: [...claude(), ...acp(), ...external()],
    usage: [fresh('claude-haiku'), fresh('mine'), fresh('client')],
    askAgent: 'claude-haiku',
    notices: [],
    setRefusal: null,
    ...world,
  }
  const owner = new FakeOwner()
  owner.handle('config.get', (params) => {
    if (params.key === 'ask.agent') {
      return { entries: [{ key: 'ask.agent', value: state.askAgent, layer: 'default', secret: false }] }
    }
    return { entries: state.entries, notices: state.notices, problems: [] } as ConfigGetResultOutput
  })
  owner.handle('ask.usage', () => {
    if (state.usage === 'fails') throw new OwnerError(-32000, 'the daemon cannot read the records')
    return { agents: state.usage }
  })
  owner.handle('daemon.agent_versions', () => ({ agents: [] }) as DaemonAgentVersionsResultOutput)
  owner.handle('config.set', (params) => {
    const refused = state.setRefusal?.(params) ?? null
    if (refused !== null) throw new OwnerError(-32602, refused)
    return { entry: { key: params.key, layer: 'user', secret: false } }
  })
  owner.handle('ask.test', () => ({
    endpoint_reached: true,
    cost: { type: 'not_reported' },
    readable_folders: [],
    tool_kinds: [],
    probe: 'green',
  }))
  const changes = { count: 0 }
  let id = 0
  const agents = createAgents({
    owner,
    board: () => BOARD,
    now: () => NOW,
    newId: () => `test-${(id += 1)}`,
    changed: () => {
      changes.count += 1
    },
  })
  const calls = (method: string) => owner.calls.filter((call) => call.method === method)
  return { owner, state, agents, calls, changes }
}

describe('loading', () => {
  test('reads every agent, the ask agent, the usage of each in order, and the versions', async () => {
    const r = rig()
    await r.agents.load()
    expect(r.calls('config.get').map((call) => call.params)).toContainEqual({
      board: BOARD,
      key: 'agents',
      with_problems: true,
    })
    expect(r.calls('config.get').map((call) => call.params)).toContainEqual({ board: BOARD, key: 'ask.agent' })
    expect(r.calls('ask.usage')[0]?.params).toEqual({ agents: ['claude-haiku', 'mine', 'client'] })
    expect(r.calls('daemon.agent_versions')).toHaveLength(1)
    const got = r.agents.get()
    expect(got.phase).toBe('ready')
    expect(got.data?.askAgent).toBe('claude-haiku')
    expect(got.data?.usage).toHaveLength(3)
  })

  test('keeps the notices the daemon gave', async () => {
    const r = rig({ notices: ['`agents.mine.budget_usd`: not applied'] })
    await r.agents.load()
    expect(r.agents.get().data?.notices).toEqual(['`agents.mine.budget_usd`: not applied'])
  })

  test('says why when the entries cannot be read, in the daemon words', async () => {
    const r = rig()
    r.owner.handle('config.get', () => {
      throw new OwnerError(-32000, 'the settings cannot be read')
    })
    await r.agents.load()
    expect(r.agents.get()).toMatchObject({ phase: 'failed', error: 'the settings cannot be read' })
  })

  test('a usage that cannot be read leaves the page, says so, and holds no usage rather than a green one', async () => {
    const r = rig({ usage: 'fails' })
    await r.agents.load()
    const got = r.agents.get()
    expect(got.phase).toBe('ready')
    expect(got.usageError).toBe('the daemon cannot read the records')
    expect(got.data?.usage).toBeNull()
  })

  test('a daemon that cannot give the versions leaves the page working', async () => {
    const r = rig()
    r.owner.handle('daemon.agent_versions', () => {
      throw new OwnerError(-32000, 'no')
    })
    await r.agents.load()
    expect(r.agents.get().phase).toBe('ready')
    expect(r.agents.get().data?.versions).toBeNull()
  })

  test('with no board open there is nothing to read', async () => {
    const owner = new FakeOwner()
    const agents = createAgents({ owner, board: () => null, now: () => NOW })
    await agents.load()
    expect(owner.calls).toEqual([])
    expect(agents.get().phase).toBe('failed')
  })
})

describe('setting a field', () => {
  test('writes it with config.set to the user layer as it is set, with no board, and reads again', async () => {
    const r = rig()
    await r.agents.load()
    expect(await r.agents.setField('mine', 'model', 'sonnet')).toBe(true)
    expect(r.calls('config.set')[0]?.params).toEqual({
      key: 'agents.mine.model',
      value: 'sonnet',
      layer: 'user',
      secret: false,
    })
    expect(r.calls('config.get').filter((call) => (call.params as { key: string }).key === 'agents')).toHaveLength(2)
    expect(r.changes.count).toBe(1)
  })

  test('null clears the field', async () => {
    const r = rig()
    await r.agents.load()
    await r.agents.setField('mine', 'model', null)
    expect(r.calls('config.set')[0]?.params).toMatchObject({ key: 'agents.mine.model', value: null })
  })

  test("a refusal is kept under the field in the daemon's words, and nothing is read again", async () => {
    const r = rig({ setRefusal: () => 'a `acp` agent cannot enforce a budget' })
    await r.agents.load()
    expect(await r.agents.setField('mine', 'budget_usd', 1)).toBe(false)
    expect(r.agents.get().refused['agents.mine.budget_usd']).toBe('a `acp` agent cannot enforce a budget')
    expect(r.changes.count).toBe(0)
  })

  test('a later write of the field that works clears the refusal', async () => {
    const r = rig({ setRefusal: (params) => (params.value === 1 ? 'no' : null) })
    await r.agents.load()
    await r.agents.setField('mine', 'timeout_s', 1)
    await r.agents.setField('mine', 'timeout_s', 90)
    expect(r.agents.get().refused['agents.mine.timeout_s']).toBeUndefined()
  })
})

describe('adding an entry', () => {
  test('an ACP agent is one object in the user layer that may read the board folder with read and search', async () => {
    const r = rig()
    await r.agents.load()
    const refused = await r.agents.add({ kind: 'acp', id: 'opencode', command: 'opencode', args: ['acp'] })
    expect(refused).toBeNull()
    expect(r.calls('config.set')[0]?.params).toEqual({
      key: 'agents.opencode',
      value: {
        kind: 'acp',
        command: 'opencode',
        args: ['acp'],
        read: ['<board root>'],
        tools: ['read', 'search'],
      },
      layer: 'user',
      secret: false,
    })
    expect(r.agents.get().said).toBe('Added opencode to your settings. Test it before you ask with it.')
  })

  test('a client you run is only its kind', async () => {
    const r = rig()
    await r.agents.load()
    await r.agents.add({ kind: 'external', id: 'cursor' })
    expect(r.calls('config.set')[0]?.params).toMatchObject({ key: 'agents.cursor', value: { kind: 'external' } })
  })

  test('with no arguments the value has none, and the name is trimmed', async () => {
    const r = rig()
    await r.agents.load()
    await r.agents.add({ kind: 'acp', id: '  opencode ', command: ' opencode ', args: [] })
    const value = (r.calls('config.set')[0]?.params as { value: Record<string, unknown> }).value
    expect(value.command).toBe('opencode')
    expect('args' in value).toBe(false)
    expect(r.calls('config.set')[0]?.params).toMatchObject({ key: 'agents.opencode' })
  })

  test('a daemon refusal comes back as its words and says nothing was added', async () => {
    const r = rig({ setRefusal: () => 'an agent named `mine` already exists' })
    await r.agents.load()
    expect(await r.agents.add({ kind: 'acp', id: 'mine', command: 'x', args: [] })).toBe(
      'an agent named `mine` already exists',
    )
    expect(r.agents.get().said).toBeNull()
  })

  test('no name, or an ACP agent with no command, is asked for without a call', async () => {
    const r = rig()
    await r.agents.load()
    expect(await r.agents.add({ kind: 'acp', id: ' ', command: 'x', args: [] })).toBe('Give the agent a name.')
    expect(await r.agents.add({ kind: 'acp', id: 'a', command: ' ', args: [] })).toBe(
      'Give the command Collide starts.',
    )
    expect(r.calls('config.set')).toEqual([])
  })
})

describe('removing an entry', () => {
  test('writes null at the entry and reads again', async () => {
    const r = rig()
    await r.agents.load()
    expect(await r.agents.remove('mine')).toBeNull()
    expect(r.calls('config.set')[0]?.params).toEqual({ key: 'agents.mine', value: null, layer: 'user', secret: false })
    expect(r.changes.count).toBe(1)
  })

  test('a refusal is kept under the entry', async () => {
    const r = rig({ setRefusal: () => 'setting `agents.mine` would make the settings fail' })
    await r.agents.load()
    expect(await r.agents.remove('mine')).toBe('setting `agents.mine` would make the settings fail')
    expect(r.agents.get().refused['agents.mine']).toBe('setting `agents.mine` would make the settings fail')
  })
})

describe('choosing the ask agent', () => {
  test('writes ask.agent and says which agent the Ask box uses from now on', async () => {
    const r = rig()
    await r.agents.load()
    await r.agents.pick('mine')
    expect(r.calls('config.set')[0]?.params).toEqual({
      key: 'ask.agent',
      value: 'mine',
      layer: 'user',
      secret: false,
    })
    expect(r.agents.get().said).toBe('The Ask box uses mine from now on.')
    expect(r.changes.count).toBe(1)
  })

  test('refuses a red entry nobody acknowledged in the words ask.start uses, and writes nothing', async () => {
    const r = rig({ usage: [fresh('claude-haiku'), { ...fresh('mine'), test: { probe: 'red' } }, fresh('client')] })
    await r.agents.load()
    await r.agents.pick('mine')
    expect(r.agents.get().pickRefusal).toBe(NOT_CONFINED_WORDS)
    expect(r.calls('config.set')).toEqual([])
  })

  test('takes a red entry the person acknowledged', async () => {
    const r = rig({
      entries: [...claude(), ...acp([entry('mine', 'acknowledged_unconfined', '2026-11-28', 'user')])],
      usage: [fresh('claude-haiku'), { ...fresh('mine'), test: { probe: 'red' } }],
    })
    await r.agents.load()
    await r.agents.pick('mine')
    expect(r.agents.get().pickRefusal).toBeNull()
    expect(r.calls('config.set')).toHaveLength(1)
  })

  test("keeps the daemon's refusal, such as an External entry, and says nothing was changed", async () => {
    const r = rig({ setRefusal: () => '`client` is an external agent' })
    await r.agents.load()
    await r.agents.pick('client')
    expect(r.agents.get().pickRefusal).toBe('`client` is an external agent')
    expect(r.agents.get().said).toBeNull()
  })
})

describe('testing an agent', () => {
  test('asks the daemon to test it with an id of its own, then reads the usage again', async () => {
    const r = rig()
    await r.agents.load()
    await r.agents.test('mine')
    expect(r.calls('ask.test')[0]?.params).toEqual({ ask: 'test-1', agent: 'mine' })
    expect(r.calls('ask.usage')).toHaveLength(2)
    expect(r.agents.get().testing).toBeNull()
  })

  test('shows which agent is being tested while it runs, and a second test waits', async () => {
    const r = rig()
    await r.agents.load()
    let release: () => void = () => {}
    const held = new Promise<void>((resolve) => {
      release = resolve
    })
    r.owner.handle('ask.test', async () => {
      await held
      return {
        endpoint_reached: true,
        cost: { type: 'not_reported' },
        readable_folders: [],
        tool_kinds: [],
        probe: 'green',
      }
    })
    const first = r.agents.test('mine')
    expect(r.agents.get().testing).toBe('mine')
    await r.agents.test('claude-haiku')
    expect(r.calls('ask.test')).toHaveLength(1)
    release()
    await first
    expect(r.agents.get().testing).toBeNull()
  })

  test('a test the daemon refuses is its words under the agent, and the usage is read again', async () => {
    const r = rig()
    await r.agents.load()
    r.owner.handle('ask.test', () => {
      throw new OwnerError(-32000, 'the agent is not known')
    })
    await r.agents.test('mine')
    expect(r.agents.get().testErrors.mine).toBe('the agent is not known')
    expect(r.agents.get().testing).toBeNull()
  })

  test('a test that did not run says why from the answer, since the daemon keeps no record of it', async () => {
    const r = rig()
    await r.agents.load()
    r.owner.handle('ask.test', () => ({
      endpoint_reached: false,
      cost: { type: 'not_reported' },
      readable_folders: [],
      tool_kinds: [],
      probe: 'not tested',
      failure: 'no board is open; open a folder first',
    }))
    await r.agents.test('mine')
    expect(r.agents.get().testErrors.mine).toBe('no board is open; open a folder first')
  })

  test('a failed test the daemon kept is shown from its record, not twice', async () => {
    const r = rig()
    await r.agents.load()
    const failed = {
      endpoint_reached: false,
      cost: { type: 'not_reported' as const },
      readable_folders: [],
      tool_kinds: [],
      probe: 'not tested' as const,
      failure: 'claude was not found on PATH',
    }
    r.owner.handle('ask.test', () => failed)
    const kept: Usage = { ...fresh('mine'), test: { probe: 'not tested', at_ms: NOW, result: failed } }
    r.state.usage = [fresh('claude-haiku'), kept]
    await r.agents.test('mine')
    expect(r.agents.get().testErrors.mine).toBeUndefined()
  })

  test('an External entry is not tested: Collide launches nothing for it', async () => {
    const r = rig()
    await r.agents.load()
    await r.agents.test('client')
    expect(r.calls('ask.test')).toEqual([])
  })
})

describe('acknowledging', () => {
  const red = () => ({
    usage: [fresh('claude-haiku'), { ...fresh('mine'), test: { probe: 'red' as const } }, fresh('client')],
  })

  test('writes the date, as year-month-day, to the user layer', async () => {
    const r = rig(red())
    await r.agents.load()
    expect(await r.agents.acknowledge('mine')).toBeNull()
    expect(r.calls('config.set')[0]?.params).toEqual({
      key: 'agents.mine.acknowledged_unconfined',
      value: '2026-11-29',
      layer: 'user',
      secret: false,
    })
    expect(r.changes.count).toBe(1)
  })

  test('is not written for an entry whose last test was not red', async () => {
    const r = rig()
    await r.agents.load()
    expect(await r.agents.acknowledge('mine')).toBe('Only an agent whose test was red is acknowledged.')
    expect(r.calls('config.set')).toEqual([])
  })

  test('is not written when the usage could not be read', async () => {
    const r = rig({ usage: 'fails' })
    await r.agents.load()
    expect(await r.agents.acknowledge('mine')).toBe('Only an agent whose test was red is acknowledged.')
    expect(r.calls('config.set')).toEqual([])
  })

  test("a refusal comes back in the daemon's words", async () => {
    const r = rig({ ...red(), setRefusal: () => 'cannot write the file' })
    await r.agents.load()
    expect(await r.agents.acknowledge('mine')).toBe('cannot write the file')
  })
})
