// A scripted world for the Settings page (ts-0193-gk): a Tasks world that also answers `config.get`, `config.set`,
// `config.pack_list` and `config.pack_add` over plain data, as the daemon does. The settings are the mock's: a value
// the repo overrode, one of the user's, defaults, a problem on a row, and two secrets, one set. The fake-owner page
// and the vitest tests share it. It keeps no secret: `config.set` of one only marks it set, and a test reads what was
// sent from `owner.calls`, which are in memory and never written anywhere.
import type {
  AskTestResultOutput,
  UiToolsStatusResultOutput,
  AskUsageResultOutput,
  ConfigGetResultOutput,
  ConfigHostsResultOutput,
  ConfigPackResultOutput,
  DaemonAgentVersionsResultOutput,
} from '../../src/owner/generated.ts'
import { OwnerError } from '../../src/owner/index.ts'
import { PLAN, TRACKER, TasksWorld } from './tasks-world.ts'

export type Listing = ConfigGetResultOutput
export type PackEntry = ConfigPackResultOutput['pack']

export const CONFLICT = -32000

/** The mock's settings: what a board with a repo file, a user file and two packs reads. */
export function mockListing(): Listing {
  return {
    entries: [
      { key: 'ask.agent', value: 'claude', layer: 'default', secret: false },
      { key: 'ask.timeout_s', value: 120, layer: 'user', secret: false },
      {
        key: 'ask.budget_usd',
        value: 0.25,
        layer: 'repo',
        secret: false,
        overridden: { value: 0.5, layer: 'user' },
      },
      { key: 'disk.floor_gib', value: 5, layer: 'default', secret: false },
      { key: 'claude.check_published', value: true, layer: 'default', secret: false },
      { key: 'notify.webhook', layer: 'user', secret: true, is_set: false },
      { key: 'gateway.apiKey', layer: 'user', secret: true, is_set: true },
    ],
    files: [
      { layer: 'user', path: '/home/mock/.config/collide/config.yaml', exists: true },
      { layer: 'user', for_board: true, path: '/home/mock/.config/collide/boards/b-alpha/config.yaml', exists: false },
      { layer: 'repo', path: '/work/alpha/.collide/config.yaml', exists: true },
    ],
  }
}

export function pack(name: string, source: string, origin: PackEntry['origin'], over: Partial<PackEntry> = {}) {
  return { name, source, origin, enabled: true, dev: false, ...over } satisfies PackEntry
}

/** What `config.pack_add` shows for a pack that is about to be added. */
export function reviewed(name: string, source: string): PackEntry {
  return pack(name, source, 'user', {
    enabled: false,
    dev: source.startsWith('dev:'),
    review: {
      name,
      version: '1.2.0',
      tree: '0123456789abcdef0123456789abcdef01234567',
      hooks: [{ key: 'on_start', script: 'hooks/start.mjs' }],
      providers: [{ key: 'tasks', script: 'providers/tasks.mjs' }],
      observers: [],
      requires: ['git'],
    },
  })
}

export class SettingsWorld extends TasksWorld {
  listing_ = mockListing()
  packs: PackEntry[] = [
    pack('collide/plan', 'builtin', 'builtin'),
    pack('demo/tracker', 'repo:.collide/packs/tracker', 'repo'),
  ]
  /** Set to make `config.get` refuse with these words. */
  refuseConfig: string | null = null
  /** Set to make `config.set` refuse with these words (the daemon's words never hold the value). */
  refuseSet: string | null = null
  /** The sources `config.pack_add` knows, by the source typed, with the host each needs a yes for, if any. */
  addable = new Map<string, { pack: PackEntry; needsHost?: string }>()
  /** The sources `config.pack_add` was asked to write, in order. */
  added: string[] = []
  /** The board's toolchain cache, and the folders of its runs that are over (`workspace.disk`). */
  cache: { bytes: number } | undefined = { bytes: 3 * 1024 ** 3 }
  runFolders: { run: string; workflow: string; bytes: number; blocked?: string }[] = [
    { run: 'R-7', workflow: 'collide/quick', bytes: 2 * 1024 ** 2 },
    { run: 'R-8', workflow: 'collide/quick', bytes: 1024, blocked: 'its work is not merged or discarded' },
  ]
  /** The hosts configuration returned by `config.hosts` (ts-0486-hk). */
  hosts: ConfigHostsResultOutput = {
    files: [
      { scope: 'global', path: '/home/mock/.config/collide/config.yaml', exists: true, has_comment: false, hosts: [] },
      {
        scope: 'board',
        path: '/home/mock/.config/collide/boards/b-alpha/config.yaml',
        exists: false,
        has_comment: false,
        hosts: [],
      },
    ],
    asked: [],
  }

  constructor() {
    super()
    this.sources = [PLAN, TRACKER]
    this.owner.handle('config.get', () => {
      if (this.refuseConfig !== null) throw new OwnerError(CONFLICT, this.refuseConfig)
      return this.listing_
    })
    this.owner.handle('config.set', (params) => {
      if (this.refuseSet !== null) throw new OwnerError(CONFLICT, this.refuseSet)
      if (params.key === 'run.hosts') {
        const scope = params.board == null ? 'global' : 'board'
        const file = this.hosts.files.find((each) => each.scope === scope)
        if (file !== undefined) {
          file.hosts = Array.isArray(params.value) ? params.value.map((each) => String(each).toLowerCase()) : []
          file.exists = true
        }
        return { entry: { key: 'run.hosts', layer: 'user' as const, secret: false, value: params.value } }
      }
      const found = this.listing_.entries.find((entry) => entry.key === params.key && entry.secret)
      if (found === undefined) throw new OwnerError(CONFLICT, `\`${params.key}\` is not a secret`)
      found.is_set = true
      return { entry: { key: found.key, layer: 'user', secret: true, is_set: true } }
    })
    this.owner.handle('config.hosts', () => {
      const listed = new Set(
        this.hosts.files.flatMap((file) => (file.hosts ?? []).map((host) => host.toLowerCase())),
      )
      return {
        ...this.hosts,
        asked: (this.hosts.asked ?? []).filter((item) => !listed.has(item.host.toLowerCase())),
      }
    })
    this.owner.handle('workspace.disk', () => ({ cache: this.cache, runs: this.runFolders }))
    this.owner.handle('workspace.clear', ({ run }) => {
      if (run === undefined || run === null) this.cache = undefined
      else this.runFolders = this.runFolders.filter((folder) => folder.run !== run)
      return { outcome: 'cleared' as const }
    })
    this.owner.handle('config.pack_list', () => ({ packs: this.packs }))
    this.owner.handle('config.pack_add', ({ source, confirm, approve_hosts }) => {
      const known = this.addable.get(source)
      if (known === undefined) throw new OwnerError(CONFLICT, `\`${source}\`: no pack is there`)
      const { needsHost } = known
      if (needsHost !== undefined && !(approve_hosts ?? []).includes(needsHost)) {
        return { pack: pack(source, source, 'user', { enabled: false }), written: false, needs_host: needsHost }
      }
      if (!confirm) return { pack: known.pack, written: false, note: 'nothing was written: confirm to add it' }
      const { name, dev } = known.pack
      this.packs = [...this.packs, pack(name, source, 'user', { enabled: false, dev })]
      this.added.push(source)
      return { pack: known.pack, written: true }
    })
  }
}

/** A board with the mock's settings. */
export function settingsWorld(): SettingsWorld {
  const world = new SettingsWorld()
  world.addable.set('dev:/work/tools/tidy', { pack: reviewed('tidy', 'dev:/work/tools/tidy') })
  world.addable.set('git:https://example.test/pack.git', {
    pack: reviewed('remote', 'git:https://example.test/pack.git'),
    needsHost: 'example.test',
  })
  return world
}

/** A board where a value in the user's file is refused, and a key names no row. */
export function settingsProblemsWorld(): SettingsWorld {
  const world = settingsWorld()
  world.listing_.problems = [
    {
      key: 'ask.timeout_s',
      layer: 'user',
      message: "`ask.timeout_s` in the user's config must be at least 10",
    },
    { key: 'ferry', layer: 'repo', message: "`config.ferry` is a name Collide's own settings use, so it is no pack" },
  ]
  return world
}

/** A board whose settings the daemon refuses to read: the page shows its words. */
export function settingsRefusedWorld(): SettingsWorld {
  const world = settingsWorld()
  world.refuseConfig = 'the settings have problems:\n  /home/mock/.config/collide/config.yaml: it does not read'
  return world
}

/** A board whose daemon refuses to take a secret, in words that hold no value. */
export function settingsSecretRefusedWorld(): SettingsWorld {
  const world = settingsWorld()
  world.refuseSet = '/home/mock/.config/collide/config.yaml: cannot read it, so nothing was set'
  return world
}

// ---- the Agents page (ts-0210-mz) -----------------------------------------------------------------------------------

type Usage = AskUsageResultOutput['agents'][number]
type Fields = Record<string, { value: unknown; layer: 'default' | 'user' | 'repo' }>

const FIELD_ORDER = ['kind', 'command', 'args', 'model', 'read', 'tools', 'timeout_s', 'budget_usd', 'env']
const BUILTIN = 'claude-haiku'

const user = (value: unknown) => ({ value, layer: 'user' as const })
const builtin = (value: unknown) => ({ value, layer: 'default' as const })

/** What a test of an agent found, by the probe: the words of its rows are `agents-model.ts`'s. */
function testResult(probe: 'green' | 'red' | 'failed'): AskTestResultOutput {
  const found = {
    endpoint_reached: true,
    first_tool_call_ms: 2400,
    finish_ms: 4000,
    cost: { type: 'not_reported' as const },
    readable_folders: ['/work/alpha'],
    tool_kinds: ['read', 'search'],
  }
  if (probe === 'failed') {
    return { ...found, endpoint_reached: false, probe: 'not tested', failure: 'the agent did not start' } as never
  }
  return { ...found, probe } as AskTestResultOutput
}

/**
 * A board whose settings hold agents: the built-in Claude Code one, an ACP agent of the user's whose next test is red,
 * and a client the user runs. It answers `config.get` of `agents` and `ask.agent`, writes `agents.*` and `ask.agent`
 * the way the daemon does (an External entry is no ask agent; the built-in one and the ask agent are not removed),
 * keeps the result of a test and reads it back in `ask.usage`. Nothing is written anywhere.
 */
export class AgentsWorld extends SettingsWorld {
  agents = new Map<string, Fields>([
    [
      BUILTIN,
      {
        kind: builtin('claude-code'),
        read: builtin(['<board root>']),
        tools: builtin(['read', 'search']),
        timeout_s: builtin(180),
      },
    ],
    [
      'mine',
      {
        kind: user('acp'),
        command: user('fake-agent'),
        read: user(['<board root>']),
        tools: user(['read', 'search']),
        timeout_s: builtin(180),
      },
    ],
    ['client', { kind: user('external') }],
  ])
  askAgent = BUILTIN
  /** What the next test of each agent finds. */
  nextProbe = new Map<string, 'green' | 'red' | 'failed'>([['mine', 'red']])
  /** What the capability table says for `asks` of an agent, by id. An agent not listed reads as the daemon reads it:
   * Claude Code `always`, any other kind `unknown`. A fake ACP agent that never asks is `mine`. */
  asks = new Map<string, Usage['asks']>([['mine', 'never']])
  /** The last test of each agent, as the daemon keeps it. */
  tests = new Map<string, { at_ms: number; result: AskTestResultOutput }>()
  /** Set to make `ask.usage` refuse with these words. */
  refuseUsage: string | null = null
  notices: string[] = []
  /** The endpoint card's facts (ts-0211-xg): the token, the URL and what `ui_tools.status` answers. */
  endpointToken = 'a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90'
  endpointUrl: string | null = 'http://127.0.0.1:47613/mcp'
  endpointStatus: UiToolsStatusResultOutput = {
    window: true,
    lastCall: { atMs: Date.now() - 60_000, tool: 'query', caller: 'external' },
    clients: [{ name: 'acme-mcp', version: '0.4', atMs: Date.now() - 60_000 }],
  }
  /** Set to make `ui_tools.rotate` refuse with these words. */
  refuseRotate: string | null = null

  constructor() {
    super()
    const listing = () => this.listing_
    this.owner.handle('ui_tools.token', () => ({ token: this.endpointToken, url: this.endpointUrl }))
    this.owner.handle('ui_tools.status', () => this.endpointStatus)
    this.owner.handle('ui_tools.rotate', () => {
      if (this.refuseRotate !== null) throw new OwnerError(CONFLICT, this.refuseRotate)
      this.endpointToken = this.endpointToken.split('').reverse().join('')
      return { token: this.endpointToken }
    })
    this.owner.handle('config.get', ({ key }) => {
      if (key === 'agents') {
        const entries: ConfigGetResultOutput['entries'] = []
        for (const [id, fields] of this.agents) {
          for (const field of FIELD_ORDER) {
            const found = fields[field]
            if (found === undefined) continue
            const key = `agents.${id}.${field}`
            entries.push({ key, value: found.value, layer: found.layer, secret: false } as never)
          }
          const ack = fields.acknowledged_unconfined
          if (ack !== undefined) {
            const key = `agents.${id}.acknowledged_unconfined`
            entries.push({ key, value: ack.value, layer: 'user', secret: false })
          }
        }
        return { entries, notices: this.notices, problems: [] } as never
      }
      if (key === 'ask.agent') {
        return { entries: [{ key, value: this.askAgent, layer: 'default', secret: false }] }
      }
      return listing()
    })
    this.owner.handle('config.set', (params) => this.set(params.key, params.value))
    this.owner.handle('ask.usage', ({ agents }) => {
      if (this.refuseUsage !== null) throw new OwnerError(CONFLICT, this.refuseUsage)
      return { agents: agents.map((id) => this.usageOf(id)) }
    })
    this.owner.handle('ask.test', ({ agent }) => {
      const result = testResult(this.nextProbe.get(agent) ?? 'green')
      this.tests.set(agent, { at_ms: Date.now(), result })
      return result
    })
    this.owner.handle(
      'daemon.agent_versions',
      () =>
        ({
          agents: [
            {
              agent: 'claude',
              in_use: '2.1.330',
              tested: { from: '2.1.300', through: '2.1.340' },
              in_tested_range: true,
              published: { latest: '2.1.334' },
            },
          ],
        }) as DaemonAgentVersionsResultOutput,
    )
  }

  private usageOf(id: string): Usage {
    const tested = this.tests.get(id)
    return {
      agent: id,
      asks_this_week: 0,
      asks: this.asks.get(id) ?? (this.agents.get(id)?.kind?.value === 'claude-code' ? 'always' : 'unknown'),
      spend_quality: 'unreported',
      test:
        tested === undefined
          ? { probe: 'not tested' }
          : { probe: tested.result.probe, at_ms: tested.at_ms, result: tested.result },
    } as Usage
  }

  private refuse(words: string): never {
    throw new OwnerError(CONFLICT, words)
  }

  private set(key: string, value: unknown) {
    const entry = { key, layer: 'user' as const, secret: false }
    if (key === 'ask.agent') {
      const kind = this.agents.get(String(value))?.kind?.value
      if (kind === undefined) this.refuse(`\`${String(value)}\` is no agent`)
      if (kind === 'external') this.refuse(`\`${String(value)}\` is an external agent: Collide launches nothing for it`)
      this.askAgent = String(value)
      return { entry }
    }
    const [, id, field] = /^agents\.([^.]+)(?:\.(.+))?$/.exec(key) ?? []
    if (id === undefined) this.refuse(`\`${key}\` is not a setting`)
    if (field === undefined) {
      if (value === null) {
        if (id === BUILTIN) this.refuse(`\`${id}\` is built in and is not removed`)
        if (id === this.askAgent) this.refuse(`setting \`${key}\` would make the settings fail: \`ask.agent\` names it`)
        this.agents.delete(id)
      } else {
        if (this.agents.has(id)) this.refuse(`an agent named \`${id}\` already exists`)
        const fields: Fields = {}
        for (const [name, each] of Object.entries(value as Record<string, unknown>)) fields[name] = user(each)
        this.agents.set(id, fields)
      }
      return { entry }
    }
    const fields = this.agents.get(id)
    if (fields === undefined) this.refuse(`\`${key}\`: no agent is named \`${id}\``)
    if (field === 'timeout_s' && typeof value === 'number' && value > 3600) {
      this.refuse(`\`${key}\` must be at most 3600`)
    }
    if (field === 'budget_usd' && fields.kind?.value !== 'claude-code') {
      this.refuse(`a \`${String(fields.kind?.value)}\` agent cannot enforce a budget`)
    }
    if (value === null) delete fields[field]
    else fields[field] = user(value)
    return { entry }
  }
}

/** A board with the three kinds of entry. */
export function agentsWorld(): AgentsWorld {
  return new AgentsWorld()
}
