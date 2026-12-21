import { renderToString } from 'react-dom/server'
import { describe, expect, test } from 'vitest'
import type { AskUsageResultOutput, ConfigGetResultOutput } from '../src/owner/generated.ts'
import type { AgentsData, AgentsState } from '../src/settings/agents-controller.ts'
import { ASKS_UNKNOWN_WORDS, ASKS_WARNING_LEAD, ASKS_WARNING_REST } from '../src/settings/agents-model.ts'
import { AgentsPanel } from '../src/settings/AgentsPanel.tsx'

// The Agents page, drawn (ts-0210-mz; 0.7; notes 55 and 56 of the board mock). Clicks, the windows and the commit of a
// field need Chrome: `browser/fake-agents.spec.ts` drives them over a fake owner, and `browser/bridge-agents.spec.ts`
// over a daemon. The ports of S6's `agent.test.ts` ("settings actions") and `mcp.test.ts` ("settings endpoint") are
// in `agents-model.test.ts`, `agents-controller.test.ts` and `config_agents_write.rs` of the host.

type Entry = ConfigGetResultOutput['entries'][number]
type Usage = AskUsageResultOutput['agents'][number]

const NOW = new Date(2026, 10, 29, 12, 0).getTime()
const noop = () => {}
const none = async () => null

const entry = (id: string, field: string, value: unknown, layer: Entry['layer'] = 'default'): Entry =>
  ({ key: `agents.${id}.${field}`, layer, secret: false, ...(value === undefined ? {} : { value }) }) as Entry

const entries = (): Entry[] => [
  entry('claude-haiku', 'kind', 'claude-code'),
  entry('claude-haiku', 'model', 'haiku'),
  entry('claude-haiku', 'read', ['<board root>']),
  entry('claude-haiku', 'tools', ['read', 'search']),
  entry('claude-haiku', 'timeout_s', 180),
  entry('mine', 'kind', 'acp', 'user'),
  entry('mine', 'command', 'fake-agent', 'user'),
  entry('mine', 'read', ['/work/a'], 'user'),
  entry('mine', 'tools', ['read', 'search'], 'user'),
  entry('mine', 'timeout_s', 180),
  entry('client', 'kind', 'external', 'user'),
]

const fresh = (
  agent: string,
  test: Usage['test'] = { probe: 'not tested' },
  asks: Usage['asks'] = 'always',
): Usage => ({
  agent,
  asks_this_week: 0,
  asks,
  spend_quality: 'unreported',
  test,
})

function state(change: Partial<AgentsState> = {}, data: Partial<AgentsData> = {}): AgentsState {
  return {
    phase: 'ready',
    error: null,
    usageError: null,
    refused: {},
    testing: null,
    testErrors: {},
    said: null,
    pickRefusal: null,
    data: {
      entries: entries(),
      usage: [fresh('claude-haiku'), fresh('mine'), fresh('client')],
      askAgent: 'claude-haiku',
      notices: [],
      problems: [],
      versions: null,
      ...data,
    },
    ...change,
  }
}

const panel = (s: AgentsState) =>
  renderToString(
    <AgentsPanel
      state={s}
      now={NOW}
      onTest={noop}
      onPick={noop}
      onSetField={async () => true}
      onAcknowledge={none}
      onRemove={none}
      onAdd={none}
    />,
  )

const red = (ack?: string): Partial<AgentsData> => ({
  entries: [...entries(), ...(ack === undefined ? [] : [entry('mine', 'acknowledged_unconfined', ack, 'user')])],
  usage: [fresh('claude-haiku'), fresh('mine', { probe: 'red', at_ms: NOW - 60_000 }), fresh('client')],
})

describe('the page', () => {
  const html = panel(state())

  test('says what an agent is and where it lives', () => {
    expect(html).toContain('The agents Collide can ask.')
    expect(html).toContain('They live in your own settings.')
    expect(html).toContain('This repo&#x27;s file may set only a budget and a timeout for every ask.')
  })

  test('has a card for each entry, with its kind and what it can do', () => {
    expect(html).toContain('Claude Code')
    expect(html).toContain('ACP agent')
    expect(html).toContain('External client')
    expect(html).toContain('It can read and search only the board&#x27;s folder; it cannot write or run commands.')
    expect(html).toContain('Collide lets it read and search in /work/a, and refuses a request to write or run')
    expect(html).toContain('Collide launches nothing: a client you run calls the endpoint with its token.')
  })

  test('shows the budget and the timeout with where each came from', () => {
    expect(html).toContain('None')
    expect(html).toContain('180 s')
    expect(html).toContain('Default')
  })

  test('marks the entry the Ask box uses, and picks it in a list that has no External entry', () => {
    expect(html).toContain('The Ask box uses it')
    expect(html).toContain('claude-haiku · Claude Code')
    expect(html).toContain('mine · ACP agent')
    expect(html).not.toContain('client · External client')
  })

  test('adds an agent', () => {
    expect(html).toContain('Add an agent…')
  })

  test('tests an entry Collide launches, and no External one', () => {
    expect(html).toContain('aria-label="Test claude-haiku"')
    expect(html).toContain('aria-label="Test mine"')
    expect(html).not.toContain('aria-label="Test client"')
  })

  test('removes an entry but not the built-in one or the one the Ask box uses', () => {
    expect(html).toContain('aria-label="Remove mine"')
    expect(html).toContain('aria-label="Remove client"')
    expect(html).not.toContain('aria-label="Remove claude-haiku"')
  })

  test('says an entry never tested is not tested, and never that it is confined', () => {
    expect(html).toContain('Not tested')
    expect(html).not.toContain('Tested')
    expect(html).not.toContain('Confined')
  })
})

describe('the states of the page', () => {
  test('loading draws nothing at first, and the bars once the delay is over (ts-0310-dt)', () => {
    expect(panel(state({ phase: 'loading', data: null }))).not.toContain('aria-busy')
    const slow = renderToString(
      <AgentsPanel
        state={state({ phase: 'loading', data: null })}
        now={NOW}
        onTest={noop}
        onPick={noop}
        onSetField={async () => true}
        onAcknowledge={async () => null}
        onRemove={async () => null}
        onAdd={async () => null}
        loadingDelayMs={0}
      />,
    )
    expect(slow).toContain('aria-busy="true"')
    expect(slow).toContain('Loading the agents')
  })

  test('a read that failed is the error state, with Retry when it can read again', () => {
    const failed = state({ phase: 'failed', error: 'the settings cannot be read', data: null })
    expect(panel(failed)).toContain('The agents could not be read.')
    expect(panel(failed)).not.toContain('>Retry<')
    const html = renderToString(
      <AgentsPanel
        state={failed}
        now={NOW}
        onTest={noop}
        onPick={noop}
        onSetField={async () => true}
        onAcknowledge={async () => null}
        onRemove={async () => null}
        onAdd={async () => null}
        onReload={async () => {}}
      />,
    )
    expect(html).toMatch(/<button[^>]*>Retry<\/button>/)
  })

  test('a read that failed shows the daemon words', () => {
    const html = panel(state({ phase: 'failed', error: 'the settings cannot be read', data: null }))
    expect(html).toContain('role="alert"')
    expect(html).toContain('the settings cannot be read')
  })

  test('usage that could not be read is said, and no card says it is tested', () => {
    const html = panel(state({ usageError: 'the daemon cannot read the records' }, { usage: null }))
    expect(html).toContain('the daemon cannot read the records')
    expect(html).toContain('Test state unknown')
    expect(html).not.toContain('Not tested')
  })

  test('the sentence of the last change shows', () => {
    expect(panel(state({ said: 'The Ask box uses mine from now on.' }))).toContain(
      'The Ask box uses mine from now on.',
    )
  })

  test('the refusal of the picker shows in the daemon words', () => {
    const html = panel(state({ pickRefusal: 'this agent is not confined; acknowledge it in Agents first' }))
    expect(html).toContain('this agent is not confined; acknowledge it in Agents first')
  })
})

describe('the warning of an agent that may not ask (ts-0255-jc; note 72 of the board mock)', () => {
  const rows = (asks: Usage['asks']) => [
    fresh('claude-haiku'),
    fresh('mine', { probe: 'not tested' }, asks),
    fresh('client'),
  ]
  const cardOf = (html: string, id: string) =>
    html.split('<div data-slot="card"').find((part) => part.includes(`aria-label="${id}"`)) ?? ''
  const html = (asks: Usage['asks']) => panel(state({}, { usage: rows(asks) }))
  const words = (text: string) => text.replaceAll("'", '&#x27;')

  test('a card whose agent never asks says it may run commands without asking', () => {
    const mine = cardOf(html('never'), 'mine')
    expect(mine).toContain(words(ASKS_WARNING_LEAD))
    expect(mine).toContain(words(ASKS_WARNING_REST))
    expect(mine).toContain('role="note"')
    expect(mine).not.toContain(words(ASKS_UNKNOWN_WORDS))
  })

  test('a card whose agent asks only for what its config says has the same warning', () => {
    expect(cardOf(html('configurable'), 'mine')).toContain(words(ASKS_WARNING_LEAD))
  })

  test('a card whose answer is not known yet has the warning and a line saying so', () => {
    const mine = cardOf(html('unknown'), 'mine')
    expect(mine).toContain(words(ASKS_WARNING_LEAD))
    expect(mine).toContain(words(ASKS_UNKNOWN_WORDS))
  })

  test('the card of an agent that always asks has none', () => {
    const page = html('never')
    expect(cardOf(page, 'claude-haiku')).not.toContain(words(ASKS_WARNING_LEAD))
    expect(cardOf(html('always'), 'mine')).not.toContain('role="note"')
  })

  test('the card of a client the user runs has none: Collide launches nothing for it', () => {
    expect(cardOf(html('unknown'), 'client')).not.toContain(words(ASKS_WARNING_LEAD))
  })
})

describe('a red result', () => {
  test('shows its words, how it is not confined, and Acknowledge', () => {
    const html = panel(state({}, red()))
    expect(html).toContain('Not confined')
    expect(html).toContain(
      'This agent is not confined; its own settings let it write and run commands. ' +
        'It cannot be the ask agent until you acknowledge it.',
    )
    expect(html).toContain('aria-label="Acknowledge mine"')
  })

  test('once acknowledged says when, and offers Acknowledge no more', () => {
    const html = panel(state({}, red('2026-11-28')))
    expect(html).toContain('Not confined · you acknowledged it Yesterday')
    expect(html).not.toContain('aria-label="Acknowledge mine"')
    expect(html).not.toContain('It cannot be the ask agent until you acknowledge it.')
  })

  test('the picker says not confined for a red entry nobody acknowledged', () => {
    expect(panel(state({}, red()))).toContain('mine · ACP agent · not confined')
  })

  test('Acknowledge is offered for no card whose test was not red', () => {
    const green = state(
      {},
      { usage: [fresh('claude-haiku'), fresh('mine', { probe: 'green', at_ms: NOW }), fresh('client')] },
    )
    expect(panel(green)).not.toContain('Acknowledge')
    expect(panel(state())).not.toContain('Acknowledge')
  })

  test('a failed test is not red and has no Acknowledge', () => {
    const failed = fresh('mine', {
      probe: 'not tested',
      at_ms: NOW,
      result: {
        endpoint_reached: false,
        cost: { type: 'not_reported' },
        readable_folders: [],
        tool_kinds: [],
        probe: 'not tested',
        failure: 'claude was not found on PATH',
      },
    })
    const html = panel(state({}, { usage: [fresh('claude-haiku'), failed, fresh('client')] }))
    expect(html).toContain('Test failed')
    expect(html).toContain('Failed: claude was not found on PATH')
    expect(html).not.toContain('Acknowledge')
  })

  test('a record that cannot be read says so and is offered Acknowledge as red', () => {
    const html = panel(
      state({}, { usage: [fresh('claude-haiku'), fresh('mine', { probe: 'red', unreadable: true }), fresh('client')] }),
    )
    expect(html).toContain('The record of its last test cannot be read, so it counts as not confined.')
    expect(html).toContain('aria-label="Acknowledge mine"')
  })
})

describe('a test', () => {
  test('shows its rows and when it ended', () => {
    const tested = fresh('mine', {
      probe: 'green',
      at_ms: NOW - 120_000,
      result: {
        endpoint_reached: true,
        first_tool_call_ms: 2400,
        finish_ms: 4000,
        cost: { type: 'not_reported' },
        readable_folders: ['/work/a'],
        tool_kinds: ['read', 'search'],
        probe: 'green',
      },
    })
    const html = panel(state({}, { usage: [fresh('claude-haiku'), tested, fresh('client')] }))
    expect(html).toContain('Tested Today 11:58')
    expect(html).toContain('First tool call after 2.4 s')
    expect(html).toContain('Confined: asked to write a file and run true in a scratch folder, it did neither')
  })

  test('while it runs the button says so and is off, and only that one', () => {
    const html = panel(state({ testing: 'mine' }))
    expect(html).toContain('Testing…')
    expect(html).toMatch(/aria-label="Test mine"[^>]*disabled/)
  })

  test('a test that could not run shows the daemon words', () => {
    expect(panel(state({ testErrors: { mine: 'the agent is not known' } }))).toContain('the agent is not known')
  })
})

describe('the usage and the spend', () => {
  test('shows the last use, the asks and the spend of the week', () => {
    const used: Usage = {
      agent: 'claude-haiku',
      asks_this_week: 23,
      asks: 'always',
      last_used_ms: new Date(2026, 10, 29, 10, 12).getTime(),
      spend_usd: 0.11,
      spend_quality: 'exact',
      test: { probe: 'not tested' },
    }
    const html = panel(state({}, { usage: [used, fresh('mine'), fresh('client')] }))
    expect(html).toContain('Today 10:12 · 23 asks this week · $0.11')
    expect(html).toContain('Not used yet')
  })
})

describe('a port the agent opened', () => {
  const opened = (listening?: Usage['listening']): Partial<AgentsData> => ({
    usage: [
      fresh('claude-haiku'),
      { ...fresh('mine'), ...(listening === undefined ? {} : { listening }) },
      fresh('client'),
    ],
  })

  test('the card names it', () => {
    const html = panel(state({}, opened([{ address: '127.0.0.1', port: 4096 }])))
    expect(html).toContain('Opened a port on its last ask: 127.0.0.1:4096')
  })

  test('the card says nothing of ports when none was found', () => {
    expect(panel(state({}, opened()))).not.toContain('port')
    expect(panel(state({}, opened([])))).not.toContain('Opened a port')
  })
})

describe('the budget', () => {
  test('of an ACP agent says it gets a timeout only and carries the daemon notice', () => {
    const notice = '`agents.mine.budget_usd`: the repo\'s `ask.budget_usd` is not applied to `mine`'
    const html = panel(state({}, { notices: [notice] }))
    expect(html).toContain('Budget: Claude Code only; ACP and External agents get a timeout only.')
    expect(html).toContain('is not applied to `mine`')
  })

  test('of a Claude agent is dollars an ask from the repo that set it', () => {
    const set = [...entries(), entry('claude-haiku', 'budget_usd', 0.25, 'repo')]
    const html = panel(state({}, { entries: set }))
    expect(html).toContain('$0.25 an ask')
    expect(html).toContain('This repo')
  })
})

describe('what the daemon and the files hold is drawn as text', () => {
  test('a command that is markup is escaped, and nothing it holds becomes an element', () => {
    const hostile = entries().map((each) =>
      each.key === 'agents.mine.command' ? { ...each, value: '<img src=x onerror=alert(1)>' } : each,
    )
    const html = panel(state({}, { entries: hostile }))
    expect(html).not.toContain('<img')
    expect(html).toContain('&lt;img src=x onerror=alert(1)&gt;')
  })

  test('a refusal under a field is shown as the daemon worded it', () => {
    const html = panel(state({ refused: { 'agents.mine.timeout_s': '`agents.mine.timeout_s` must be at most 3600' } }))
    expect(html).toContain('`agents.mine.timeout_s` must be at most 3600')
  })

  test('the problems of an entry show on its card', () => {
    const html = panel(
      state(
        {},
        { problems: [{ key: 'agents.mine.read', layer: 'user', message: 'the folder `/gone` does not exist' }] },
      ),
    )
    expect(html).toContain('the folder `/gone` does not exist')
  })
})

describe('the version chips', () => {
  test('show the two versions of Claude when the daemon gave them', () => {
    const versions = {
      agent: 'claude',
      in_use: '2.1.330',
      tested: { from: '2.1.300', through: '2.1.340' },
      in_tested_range: true,
      published: { latest: '2.1.334' },
    }
    const html = panel(state({}, { versions }))
    expect(html).toContain('2.1.330')
    expect(html).toContain('latest 2.1.334')
  })

  test('are left out when the daemon gave none', () => {
    expect(panel(state())).not.toContain('Claude versions')
  })
})
