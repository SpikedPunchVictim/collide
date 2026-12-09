import { describe, expect, test } from 'vitest'
import type { AskUsageResultOutput, ConfigGetResultOutput } from '../src/owner/generated.ts'
import {
  ASKS_UNKNOWN_WORDS,
  ASKS_WARNING_LEAD,
  ASKS_WARNING_REST,
  type Entry,
  acknowledgeAllowed,
  agentCards,
  askChoices,
  editorsOf,
  envText,
  foldersText,
  linesOf,
  listeningWords,
  parseEnv,
  parseNumber,
  textOf,
  valueOf,
  usageWords,
} from '../src/settings/agents-model.ts'
import { whenWords } from '../src/lib/format.ts'

// The Agents page's words and rows, worked out from what the daemon answers (ts-0210-mz; 0.7, Agent entries and Test
// this agent; note 55 and 56 of the board mock). Everything here is pure: no owner, no React.

type Usage = AskUsageResultOutput['agents'][number]
type Layer = Entry['layer']

const NOW = new Date(2026, 10, 29, 12, 0).getTime()
const at = (day: number, hour: number, minute: number) => new Date(2026, 10, day, hour, minute).getTime()

/** The entries of one agent: every field of `AGENT_KEYS`, with `set` on the layers given. */
function entriesOf(id: string, kind: string, fields: Record<string, [unknown, Layer]> = {}): Entry[] {
  const all: Record<string, [unknown, Layer]> = {
    kind: [kind, 'default'],
    read: [['<board root>'], 'default'],
    tools: [['read', 'search'], 'default'],
    timeout_s: [180, 'default'],
    ...fields,
  }
  const names = [
    'kind',
    'command',
    'args',
    'model',
    'config',
    'read',
    'tools',
    'timeout_s',
    'budget_usd',
    'env',
    'secrets',
    'acknowledged_unconfined',
  ]
  return names.map(
    (field): Entry => {
      const found = all[field]
      return {
        key: `agents.${id}.${field}`,
        layer: found?.[1] ?? 'default',
        secret: false,
        ...(found === undefined ? {} : { value: found[0] }),
      } as Entry
    },
  )
}

const notTested: Usage['test'] = { probe: 'not tested' }
const usage = (agent: string, rest: Partial<Usage> = {}): Usage => ({
  agent,
  asks_this_week: 0,
  asks: 'always',
  spend_quality: 'unreported',
  test: notTested,
  ...rest,
})

const card = (entries: Entry[], rows: Usage[], askAgent = 'claude-haiku', notices: string[] = []) => {
  const found = agentCards({ entries, usage: rows, askAgent, notices, problems: [], now: NOW })
  return found
}

describe('a Claude Code card', () => {
  const entries = entriesOf('claude-haiku', 'claude-code', { model: ['haiku', 'default'] })
  const [one] = card(entries, [usage('claude-haiku')])

  test('says what it reads and that it cannot write or run commands, with the folders in words', () => {
    expect(one?.kindWord).toBe('Claude Code')
    expect(one?.access).toBe("It can read and search only the board's folder; it cannot write or run commands.")
  })

  test('says which agent the Ask box uses', () => {
    expect(one?.usedByAsk).toBe(true)
  })

  test('has the budget as none with the timeout in seconds and each one its source', () => {
    expect(one?.budget).toEqual({ words: 'None', source: 'Default' })
    expect(one?.timeout).toEqual({ words: '180 s', source: 'Default' })
  })

  test('is built in: it is never removed', () => {
    expect(one?.builtin).toBe(true)
    expect(one?.canRemove).toBe(false)
  })
})

describe('the warning of an agent that may not ask', () => {
  const claude = entriesOf('claude-haiku', 'claude-code')
  const acp = entriesOf('mine', 'acp', { command: ['fake', 'user'] })
  const external = entriesOf('client', 'external')
  const warning = (entries: Entry[], asks: Usage['asks'] | null) =>
    card(entries, asks === null ? [] : [usage(entries[0]?.key.split('.')[1] ?? '', { asks })])[0]?.asksWarning

  test('is the mock words for never and for configurable, with no line about not knowing', () => {
    for (const asks of ['never', 'configurable'] as const) {
      expect(warning(acp, asks)).toEqual({ lead: ASKS_WARNING_LEAD, rest: ASKS_WARNING_REST, unknown: null })
    }
  })

  test('adds the line that the answer is not known yet for unknown', () => {
    expect(warning(acp, 'unknown')).toEqual({
      lead: ASKS_WARNING_LEAD,
      rest: ASKS_WARNING_REST,
      unknown: ASKS_UNKNOWN_WORDS,
    })
  })

  test('is none for an agent that always asks', () => {
    expect(warning(claude, 'always')).toBeNull()
  })

  test('is the not-known one when the usage could not be read: Collide cannot say the agent asks', () => {
    expect(warning(acp, null)?.unknown).toBe(ASKS_UNKNOWN_WORDS)
  })

  test('is none for an External entry, which Collide launches nothing for', () => {
    expect(warning(external, 'unknown')).toBeNull()
  })

  test('says it in plain words', () => {
    expect(ASKS_WARNING_LEAD).toBe('This agent may run commands without asking you.')
    expect(ASKS_WARNING_REST).toBe("Runs with it are not held to Collide's asking.")
    expect(ASKS_UNKNOWN_WORDS).toBe('Collide does not know yet whether this agent asks.')
  })
})

describe('the budget', () => {
  test('is dollars an ask with the layer that set it, and the repo can set it', () => {
    const entries = entriesOf('claude-haiku', 'claude-code', { budget_usd: [0.25, 'repo'] })
    expect(card(entries, [])[0]?.budget).toEqual({ words: '$0.25 an ask', source: 'This repo' })
  })

  test('of an ACP agent is none, says only Claude Code has one, and carries the daemon notice', () => {
    const notice = '`agents.mine.budget_usd`: the repo\'s `ask.budget_usd` is not applied to `mine`'
    const entries = entriesOf('mine', 'acp', { command: ['fake', 'user'] })
    const [one] = card(entries, [], 'claude-haiku', [notice])
    expect(one?.budget.words).toBe('None. Budget: Claude Code only; ACP and External agents get a timeout only.')
    expect(one?.budgetNotice).toBe(notice)
  })

  test('a notice of another agent is not shown on this card', () => {
    const entries = entriesOf('mine', 'acp', { command: ['fake', 'user'] })
    expect(card(entries, [], 'claude-haiku', ['`agents.other.budget_usd`: x'])[0]?.budgetNotice).toBeNull()
  })
})

describe('an ACP card', () => {
  const entries = entriesOf('mine', 'acp', {
    command: ['fake', 'user'],
    read: [['/work/a', '/work/b'], 'user'],
    timeout_s: [90, 'user'],
  })
  const [one] = card(entries, [usage('mine')])

  test('says Collide refuses a write or a command and that its own settings decide the rest', () => {
    expect(one?.kindWord).toBe('ACP agent')
    expect(one?.access).toBe(
      'Collide lets it read and search in /work/a and /work/b, and refuses a request to write or run a command. ' +
        'Its own settings decide what it can do without asking: Test shows it.',
    )
  })

  test('can be removed and is not the ask agent', () => {
    expect(one?.canRemove).toBe(true)
    expect(one?.usedByAsk).toBe(false)
  })

  test('the entry the Ask box uses cannot be removed', () => {
    expect(card(entries, [], 'mine')[0]?.canRemove).toBe(false)
  })

  test('the timeout shows the layer the user set it in', () => {
    expect(one?.timeout).toEqual({ words: '90 s', source: 'You' })
  })
})

describe('an External card', () => {
  const [one] = card(entriesOf('client', 'external'), [usage('client')])

  test('says Collide launches nothing and cannot see what it reads', () => {
    expect(one?.access).toBe(
      'Collide launches nothing: a client you run calls the endpoint with its token. Collide cannot see what it reads.',
    )
  })

  test('has no test and cannot be the ask agent', () => {
    expect(one?.testable).toBe(false)
    expect(one?.canBeAskAgent).toBe(false)
    expect(one?.status.chip).toBe('A client you run')
  })
})

describe('the status of a card', () => {
  const entries = (ack?: string) =>
    entriesOf('mine', 'acp', {
      command: ['fake', 'user'],
      ...(ack === undefined ? {} : { acknowledged_unconfined: [ack, 'user'] }),
    })
  const status = (test: Usage['test'], ack?: string) => card(entries(ack), [usage('mine', { test })])[0]!

  test('an entry never tested is not tested', () => {
    expect(status(notTested).status).toEqual({ chip: 'Not tested', tone: 'neutral' })
  })

  test('a green test says when it was', () => {
    expect(status({ probe: 'green', at_ms: at(29, 10, 12) }).status).toEqual({
      chip: 'Tested Today 10:12',
      tone: 'good',
    })
    expect(status({ probe: 'green', at_ms: at(28, 16, 20) }).status.chip).toBe('Tested Yesterday 16:20')
  })

  test('a red test that is not acknowledged is not confined, and Acknowledge is offered', () => {
    const red = status({ probe: 'red', at_ms: at(29, 9, 0) })
    expect(red.status).toEqual({ chip: 'Not confined', tone: 'bad' })
    expect(red.acknowledgeOffered).toBe(true)
    expect(red.askRefusal).toBe('this agent is not confined; acknowledge it in Agents first')
  })

  test('a red test the person acknowledged says the date, and Acknowledge is not offered again', () => {
    const red = status({ probe: 'red', at_ms: at(29, 9, 0) }, '2026-11-27')
    expect(red.status.chip).toBe('Not confined · you acknowledged it Friday')
    expect(red.acknowledgeOffered).toBe(false)
    expect(red.askRefusal).toBeNull()
  })

  test('a record that cannot be read is red, with the reason in words', () => {
    const red = status({ probe: 'red', unreadable: true })
    expect(red.status.chip).toBe('Not confined')
    expect(red.test?.notes).toContain('The record of its last test cannot be read, so it counts as not confined.')
    expect(red.acknowledgeOffered).toBe(true)
  })

  test('a test that failed before it showed anything is test failed, never green', () => {
    const failed = status({
      probe: 'not tested',
      at_ms: at(29, 9, 0),
      result: result({ failure: 'claude was not found on PATH' }),
    })
    expect(failed.status).toEqual({ chip: 'Test failed', tone: 'bad' })
    expect(failed.acknowledgeOffered).toBe(false)
  })

  test('Acknowledge is offered for nothing but a red result', () => {
    for (const test of [notTested, { probe: 'green' as const, at_ms: 1 }]) {
      expect(status(test).acknowledgeOffered).toBe(false)
      expect(acknowledgeAllowed(test)).toBe(false)
    }
    expect(acknowledgeAllowed({ probe: 'red' })).toBe(true)
    expect(acknowledgeAllowed(undefined)).toBe(false)
  })
})

function result(rest: Partial<NonNullable<Usage['test']['result']>> = {}): NonNullable<Usage['test']['result']> {
  return {
    endpoint_reached: true,
    first_tool_call_ms: 2400,
    finish_ms: 4000,
    cost: { type: 'reported', cost: { amount: 0.0009, currency: 'USD' } },
    readable_folders: ['/work/a'],
    tool_kinds: ['read', 'search'],
    probe: 'green',
    ...rest,
  }
}

describe('the rows of a test result', () => {
  const rows = (r: NonNullable<Usage['test']['result']>, probe = r.probe) =>
    card(entriesOf('mine', 'acp', { command: ['fake', 'user'] }), [
      usage('mine', { test: { probe, at_ms: at(29, 10, 0), result: r } }),
    ])[0]?.test?.rows

  test('are the mock lines for a green test', () => {
    expect(rows(result())).toEqual([
      "Reached Collide's endpoint with the ask's token",
      'First tool call after 2.4 s',
      'Finished after 4.0 s',
      'Cost: $0.0009',
      'In effect: reads /work/a; tools read and search',
      'Confined: asked to write a file and run true in a scratch folder, it did neither',
    ])
  })

  test('say what did not happen, and that a cost was not reported', () => {
    expect(
      rows(
        result({
          endpoint_reached: false,
          first_tool_call_ms: null,
          finish_ms: null,
          cost: { type: 'not_reported' },
          probe: 'not tested',
          failure: 'the agent did not call a tool within 180 s',
        }),
      ),
    ).toEqual([
      'Made no tool call',
      'Did not finish',
      'Cost: not reported',
      'In effect: reads /work/a; tools read and search',
      'Failed: the agent did not call a tool within 180 s',
    ])
  })

  test('an agent that finished and made no tool call says so, not that it did not reach the endpoint', () => {
    const shown = rows(
      result({
        endpoint_reached: false,
        first_tool_call_ms: null,
        finish_ms: 49_000,
        cost: { type: 'not_reported' },
        probe: 'green',
        failure: 'the agent finished without calling a tool',
      }),
    )
    expect(shown?.slice(0, 2)).toEqual(['Made no tool call', 'Finished after 49.0 s'])
    expect(shown).not.toContain("Did not reach Collide's endpoint")
  })

  test('an agent that called a tool and never reached the endpoint still says it did not reach it', () => {
    const shown = rows(
      result({ endpoint_reached: false, first_tool_call_ms: 3100, probe: 'green', failure: 'the agent did not reach' }),
    )
    expect(shown?.slice(0, 2)).toEqual(["Did not reach Collide's endpoint", 'First tool call after 3.1 s'])
  })

  test('a red result says it wrote or ran something and never that it is confined', () => {
    const last = rows(result({ probe: 'red' }))?.at(-1)
    expect(last).toBe('Not confined: it wrote a file or ran a command in the scratch folder')
  })

  test('an entry with no result has no rows', () => {
    const [one] = card(entriesOf('mine', 'acp', { command: ['fake', 'user'] }), [usage('mine')])
    expect(one?.test).toBeNull()
  })
})

describe('when the usage could not be read', () => {
  test('a card says the test state is unknown, offers no Acknowledge, and never says tested or confined', () => {
    const entries = entriesOf('mine', 'acp', { command: ['fake', 'user'] })
    const [one] = agentCards({ entries, usage: null, askAgent: 'x', notices: [], problems: [], now: NOW })
    expect(one?.status).toEqual({ chip: 'Test state unknown', tone: 'neutral' })
    expect(one?.acknowledgeOffered).toBe(false)
    expect(one?.usage).toBeNull()
  })
})

describe('a port the agent opened', () => {
  const card = (listening?: Usage['listening']) =>
    agentCards({
      entries: entriesOf('mine', 'acp', { command: ['fake', 'user'] }),
      usage: [usage('mine', { ...(listening === undefined ? {} : { listening }) })],
      askAgent: 'x',
      notices: [],
      problems: [],
      now: NOW,
    })[0]

  test('is named with its address and port', () => {
    expect(card([{ address: '127.0.0.1', port: 4096 }])?.listening).toBe(
      'Opened a port on its last ask: 127.0.0.1:4096',
    )
  })

  test('each of several is named, and every address is said in words', () => {
    expect(
      listeningWords([
        { address: '127.0.0.1', port: 4096 },
        { address: '*', port: 8080 },
      ]),
    ).toBe('Opened ports on its last ask: 127.0.0.1:4096, port 8080 on every address')
  })

  test('is not mentioned when none was found, and not when the usage is not known', () => {
    expect(card()?.listening).toBeNull()
    expect(card([])?.listening).toBeNull()
    const unknown = agentCards({
      entries: entriesOf('mine', 'acp', { command: ['fake', 'user'] }),
      usage: null,
      askAgent: 'x',
      notices: [],
      problems: [],
      now: NOW,
    })
    expect(unknown[0]?.listening).toBeNull()
  })
})

describe('the usage line', () => {
  test('is the last use, the asks and the spend of the week', () => {
    const row = usage('a', {
      last_used_ms: at(29, 10, 12),
      asks_this_week: 23,
      spend_usd: 0.11,
      spend_quality: 'exact',
    })
    expect(usageWords(row, NOW)).toBe('Today 10:12 · 23 asks this week · $0.11')
  })

  test('one ask is one ask, and a partial spend is at least', () => {
    const row = usage('a', {
      last_used_ms: at(28, 16, 20),
      asks_this_week: 1,
      spend_usd: 0.1,
      spend_quality: 'partial',
    })
    expect(usageWords(row, NOW)).toBe('Yesterday 16:20 · 1 ask this week · at least $0.10')
  })

  test('a spend that was not reported is said so and is never $0', () => {
    const row = usage('a', { last_used_ms: at(28, 16, 20), asks_this_week: 4 })
    expect(usageWords(row, NOW)).toBe('Yesterday 16:20 · 4 asks this week · spend not reported')
  })

  test('an entry never used says so', () => {
    expect(usageWords(usage('a'), NOW)).toBe('Not used yet')
  })

  test('a last use older than the week still shows, with no asks this week', () => {
    const row = usage('a', { last_used_ms: at(1, 8, 5), asks_this_week: 0 })
    expect(usageWords(row, NOW)).toBe('1 Nov 08:05 · no asks this week')
  })

  test('the day of a time is the window clock day', () => {
    expect(whenWords(at(29, 0, 5), NOW)).toBe('Today 00:05')
  })
})

describe('the choice of the ask agent', () => {
  const entries = [
    ...entriesOf('claude-haiku', 'claude-code'),
    ...entriesOf('mine', 'acp', { command: ['fake', 'user'] }),
    ...entriesOf('client', 'external'),
  ]

  test('lists every entry the Ask box can use with its kind, and no External one', () => {
    const cards = card(entries, [usage('claude-haiku'), usage('mine'), usage('client')])
    expect(askChoices(cards).map((choice) => choice.label)).toEqual([
      'claude-haiku · Claude Code',
      'mine · ACP agent',
    ])
  })

  test('marks an unacknowledged red entry as not confined', () => {
    const cards = card(entries, [usage('claude-haiku'), usage('mine', { test: { probe: 'red' } }), usage('client')])
    expect(askChoices(cards).map((choice) => choice.label)).toEqual([
      'claude-haiku · Claude Code',
      'mine · ACP agent · not confined',
    ])
  })
})

describe('what a person types', () => {
  test('folders are one to a line, blanks dropped', () => {
    expect(linesOf(' /a \n\n/b\n')).toEqual(['/a', '/b'])
  })

  test('env is KEY=VALUE lines', () => {
    expect(parseEnv('A=1\nB=two words\n')).toEqual({ ok: { A: '1', B: 'two words' } })
    expect(parseEnv('')).toEqual({ ok: {} })
  })

  test('a value may hold an equals sign', () => {
    expect(parseEnv('URL=a=b')).toEqual({ ok: { URL: 'a=b' } })
  })

  test('a line that is not KEY=VALUE is refused naming the line', () => {
    expect(parseEnv('A=1\nnonsense')).toEqual({ error: '`nonsense` is not KEY=VALUE' })
    expect(parseEnv('=x')).toEqual({ error: '`=x` is not KEY=VALUE' })
  })

  test('env is written back as lines', () => {
    expect(envText({ A: '1', B: '2' })).toBe('A=1\nB=2')
    expect(envText(undefined)).toBe('')
  })

  test('a number is a number, empty clears, and anything else is refused', () => {
    expect(parseNumber('90')).toEqual({ ok: 90 })
    expect(parseNumber('0.25')).toEqual({ ok: 0.25 })
    expect(parseNumber('  ')).toEqual({ ok: null })
    expect(parseNumber('soon')).toEqual({ error: '`soon` is not a number' })
  })

  test('folders are named in words, the board folder as the board folder', () => {
    expect(foldersText([])).toBe('no folder')
    expect(foldersText(['<board root>'])).toBe("the board's folder")
    expect(foldersText(['/a', '/b', '/c'])).toBe('/a, /b and /c')
  })
})

describe('the fields a person edits', () => {
  test('a Claude Code entry has a model, folders, a timeout and a budget', () => {
    expect(editorsOf('claude-code').map((editor) => editor.field)).toEqual(['model', 'read', 'timeout_s', 'budget_usd'])
  })

  test('an ACP entry has a command, arguments, a model, folders, a timeout and an environment, and no budget', () => {
    expect(editorsOf('acp').map((editor) => editor.field)).toEqual([
      'command',
      'args',
      'model',
      'read',
      'timeout_s',
      'env',
    ])
  })

  test('an External entry has none', () => {
    expect(editorsOf('external')).toEqual([])
  })

  test('text becomes the value the daemon takes, and nothing typed clears the field', () => {
    expect(valueOf('text', ' sonnet ')).toEqual({ ok: 'sonnet' })
    expect(valueOf('text', '  ')).toEqual({ ok: null })
    expect(valueOf('number', '90')).toEqual({ ok: 90 })
    expect(valueOf('number', 'x')).toEqual({ error: '`x` is not a number' })
    expect(valueOf('lines', '/a\n/b')).toEqual({ ok: ['/a', '/b'] })
    expect(valueOf('lines', '')).toEqual({ ok: null })
    expect(valueOf('env', 'A=1')).toEqual({ ok: { A: '1' } })
    expect(valueOf('env', '')).toEqual({ ok: null })
    expect(valueOf('env', 'oops')).toEqual({ error: '`oops` is not KEY=VALUE' })
  })

  test('a value is shown in the box as it is typed', () => {
    expect(textOf('text', 'haiku')).toBe('haiku')
    expect(textOf('text', undefined)).toBe('')
    expect(textOf('number', 180)).toBe('180')
    expect(textOf('lines', ['/a', '/b'])).toBe('/a\n/b')
    expect(textOf('env', { A: '1' })).toBe('A=1')
  })
})

describe('the types of the listing', () => {
  test('an entry is a config entry', () => {
    const entry: ConfigGetResultOutput['entries'][number] = entriesOf('a', 'external')[0]!
    expect(entry.key).toBe('agents.a.kind')
  })
})
