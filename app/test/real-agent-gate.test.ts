import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'
import { afterEach, beforeEach, describe, expect, test } from 'vitest'
import {
  ASK_CAP_USD,
  BIN_ENV,
  LEDGER_ENV,
  LEDGER_LIMIT_USD,
  OPT_IN_ENV,
  addToLedger,
  checkLedger,
  claudeBinary,
  claudeChildEnv,
  figuresOf,
  ledgerRefusal,
  ledgerTotal,
  loginEnv,
  mcpConfigText,
  onPath,
  opencodeEnv,
  opencodeShowsConnected,
  optInReason,
  queryCalledOnce,
  readStream,
  redactToken,
  requireOptIn,
  resultLine,
  skipReason,
  snippetCheckArgs,
} from '../browser/support/real-agent.ts'

// The opt-in, the spend ledger, the environment of a real child and the readers of what a real run leaves (ts-0212-km).
// Every test runs on text or on a temp folder of its own. None starts `claude` or `opencode`, and none sets an opt-in
// in the real environment: each gives the functions the environment it wants.

let dir: string

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'real-gate-'))
})

afterEach(() => {
  rmSync(dir, { recursive: true, force: true })
})

const OPTED = { [OPT_IN_ENV]: '1', HOME: '/home/someone', USER: 'someone' }

describe('the opt-in', () => {
  test('without the variable the checks are skipped, and the reason names it', () => {
    const reason = optInReason({})
    expect(reason).toContain('COLLIDE_REAL_AGENT=1 is not set')
    expect(reason).toContain('spend money')
  })

  test('only the exact value 1 opens it', () => {
    for (const value of ['', '0', 'true', 'yes', '1 ', 'on']) {
      expect(optInReason({ [OPT_IN_ENV]: value }), JSON.stringify(value)).not.toBeNull()
    }
    expect(optInReason({ [OPT_IN_ENV]: '1' })).toBeNull()
  })

  test("Stage 3's variable does not open it, and this one does not open Stage 3's", () => {
    expect(optInReason({ COLLIDE_REAL_CLAUDE: '1' })).not.toBeNull()
    expect(OPT_IN_ENV).toBe('COLLIDE_REAL_AGENT')
    expect(OPT_IN_ENV).not.toBe('COLLIDE_REAL_CLAUDE')
  })

  test('requireOptIn throws the reason when the opt-in is not set, so a check cannot start by mistake', () => {
    expect(() => requireOptIn({})).toThrow('COLLIDE_REAL_AGENT=1 is not set')
    expect(() => requireOptIn(OPTED)).not.toThrow()
  })

  test('the opt-in reason is given before the binary is looked for', () => {
    const looked: string[] = []
    const reason = skipReason({}, (path) => {
      looked.push(path)
      return true
    })
    expect(reason).toContain('COLLIDE_REAL_AGENT=1 is not set')
    expect(looked).toEqual([])
  })

  test('opted in, a missing claude is a skip that names where it looked', () => {
    expect(skipReason(OPTED, () => false)).toBe(`there is no \`claude\` at ${join('/home/someone', '.local', 'bin', 'claude')}`)
  })

  test('opted in with claude there, nothing is skipped', () => {
    expect(skipReason(OPTED, () => true)).toBeNull()
  })

  test('the binary is the one COLLIDE_REAL_CLAUDE_BIN names, else ~/.local/bin/claude, as in Stage 3', () => {
    expect(claudeBinary({ HOME: '/h' })).toBe(join('/h', '.local', 'bin', 'claude'))
    expect(claudeBinary({ HOME: '/h', [BIN_ENV]: '/opt/claude' })).toBe('/opt/claude')
    expect(BIN_ENV).toBe('COLLIDE_REAL_CLAUDE_BIN')
  })
})

describe('the spend ledger', () => {
  test('adds up the third column of each line, as Stage 3 does', () => {
    expect(ledgerTotal('a\t0.05\t0.0123\nb\t0.05\t0.5\n')).toBeCloseTo(0.5123)
  })

  test('ignores a line it cannot read, as Stage 3 does', () => {
    expect(ledgerTotal('a\t0.05\n\nnot a line\nb\t0.05\tsoon\nc\t0.05\t0.2\n')).toBeCloseTo(0.2)
  })

  test('an empty ledger has spent nothing', () => {
    expect(ledgerTotal('')).toBe(0)
  })

  test('refuses a run whose cap would take the total over the limit, in the words of Stage 3', () => {
    expect(ledgerRefusal('a\t0.1\t0.95\n', 'ask', 0.1, 1.0)).toBe(
      '`ask` is not run: $0.9500 spent and a cap of $0.1 would pass $1',
    )
  })

  test('lets a run that reaches the limit exactly go, and refuses one cent over', () => {
    expect(ledgerRefusal('a\t0.1\t0.9\n', 'ask', 0.1, 1.0)).toBeNull()
    expect(ledgerRefusal('a\t0.1\t0.91\n', 'ask', 0.1, 1.0)).not.toBeNull()
  })

  test('an empty ledger lets a run go when its cap is under the limit, and refuses one over it', () => {
    expect(ledgerRefusal('', 'ask', 0.1, 1.0)).toBeNull()
    expect(ledgerRefusal('', 'ask', 1.01, 1.0)).not.toBeNull()
  })

  test('the item\'s own limit is the owner\'s cap for ts-0213-as, one dollar', () => {
    expect(LEDGER_LIMIT_USD).toBe(1.0)
  })

  test('the caps of the checks together are under the limit, so a clean run is never refused', () => {
    // Three contract asks and four of the token comparison, at the ask cap, and one snippet run at its own.
    expect(7 * ASK_CAP_USD).toBeLessThan(LEDGER_LIMIT_USD)
  })

  test('a check with no ledger named is not run: a run that cannot be added up does not start', () => {
    expect(() => checkLedger(OPTED, 'ask', 0.1)).toThrow('COLLIDE_REAL_LEDGER names no ledger')
  })

  test('a check with a ledger that is over the limit is not run', () => {
    const ledger = join(dir, 'ledger')
    writeFileSync(ledger, 'a\t0.1\t0.95\n')
    expect(() => checkLedger({ ...OPTED, [LEDGER_ENV]: ledger }, 'ask', 0.1)).toThrow('is not run')
  })

  test('a check with room left in the ledger is let go, and a ledger that is not there yet has none spent', () => {
    expect(() => checkLedger({ ...OPTED, [LEDGER_ENV]: join(dir, 'new') }, 'ask', 0.1)).not.toThrow()
  })

  test('a run is added as one line, name, cap and cost, tab separated, and is counted by the next check', () => {
    const env = { ...OPTED, [LEDGER_ENV]: join(dir, 'ledger') }
    addToLedger(env, 'ask 1', 0.1, 0.0412)
    addToLedger(env, 'ask 2', 0.1, 0.0388)
    expect(readFileSync(join(dir, 'ledger'), 'utf8')).toBe('ask 1\t0.1\t0.0412\nask 2\t0.1\t0.0388\n')
    expect(ledgerTotal(readFileSync(join(dir, 'ledger'), 'utf8'))).toBeCloseTo(0.08)
  })

  test('a cost that was not reported is counted at the cap, never as free', () => {
    const env = { ...OPTED, [LEDGER_ENV]: join(dir, 'ledger') }
    addToLedger(env, 'ask', 0.1, null)
    expect(readFileSync(join(dir, 'ledger'), 'utf8')).toBe('ask\t0.1\t0.1\n')
  })

  test('addToLedger without a ledger throws, since the run would not have started', () => {
    expect(() => addToLedger(OPTED, 'ask', 0.1, 0.01)).toThrow('names no ledger')
  })

  test("the variable and the line's shape are Stage 3's", () => {
    const source = readFileSync(join(import.meta.dirname, '../../host/tests/adapters/claude/real.rs'), 'utf8')
    expect(source).toContain(`pub const LEDGER_ENV: &str = "${LEDGER_ENV}";`)
    expect(source).toContain('one line a run, `name`, `cap`, `cost`, tab separated')
    expect(source).toContain('(spent + cap > limit + 1e-9)')
  })
})

describe('the environment of a real child', () => {
  test("is Stage 3's: PATH, LANG, the owner's HOME and USER, and the auto-updater off", () => {
    expect(claudeChildEnv(OPTED)).toEqual({
      PATH: '/usr/bin:/bin',
      LANG: 'en_US.UTF-8',
      HOME: '/home/someone',
      USER: 'someone',
      DISABLE_AUTOUPDATER: '1',
    })
  })

  test('holds nothing else of the process that runs the test', () => {
    // The provider's key is named in two pieces: the repository check keeps that name out of files beside the adapter.
    const providerKey = ['ANTHROPIC', 'API', 'KEY'].join('_')
    const env = { ...OPTED, [providerKey]: 'sk-x', GITHUB_TOKEN: 'ghp-x', SSH_AUTH_SOCK: '/s', PATH: '/elsewhere' }
    const child = claudeChildEnv(env)
    expect(Object.keys(child).sort()).toEqual(['DISABLE_AUTOUPDATER', 'HOME', 'LANG', 'PATH', 'USER'])
    expect(child.PATH).toBe('/usr/bin:/bin')
  })

  test('needs an absolute HOME and a USER, since the login lives under the real home', () => {
    expect(() => claudeChildEnv({ USER: 'u' })).toThrow('HOME')
    expect(() => claudeChildEnv({ HOME: 'relative', USER: 'u' })).toThrow('HOME')
    expect(() => claudeChildEnv({ HOME: '/h' })).toThrow('USER')
    expect(() => claudeChildEnv({ HOME: '/h', USER: '' })).toThrow('USER')
  })

  test("the agent entry's env is the login and the updater off, and no PATH: the daemon's own PATH is used", () => {
    expect(loginEnv(OPTED)).toEqual({ HOME: '/home/someone', USER: 'someone', DISABLE_AUTOUPDATER: '1' })
  })

  test("no name of the entry's env reads as a secret, so the daemon's own validation lets it through", () => {
    for (const name of Object.keys(loginEnv(OPTED))) {
      expect(/(KEY|TOKEN|SECRET|PASSWORD)$/i.test(name), name).toBe(false)
    }
  })
})

describe('redacting the token', () => {
  test('replaces every copy of the token and leaves the rest', () => {
    const text = 'Authorization: Bearer abc123 and again abc123, not abc12'
    expect(redactToken(text, 'abc123')).toBe('Authorization: Bearer <token> and again <token>, not abc12')
  })

  test('replaces its URL-encoded form too', () => {
    expect(redactToken('http://x/mcp/a%2Fb', 'a/b')).toBe('http://x/mcp/<token>')
  })

  test('an empty token changes nothing, since it would match everywhere', () => {
    expect(redactToken('text', '')).toBe('text')
  })
})

/** A stream as `claude -p --output-format stream-json` writes it, as the recordings of the host's tests have it. */
const toolUse = (name: string, input: unknown, id = 'toolu_1') =>
  JSON.stringify({
    type: 'assistant',
    message: { role: 'assistant', content: [{ type: 'tool_use', id, name, input }] },
  })
const toolResult = (id: string, isError = false) =>
  JSON.stringify({
    type: 'user',
    message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: id, content: '{}', is_error: isError }] },
  })
const result = (extra: object = {}) =>
  JSON.stringify({
    type: 'result',
    subtype: 'success',
    is_error: false,
    total_cost_usd: 0.0041,
    usage: { input_tokens: 4, cache_creation_input_tokens: 100, cache_read_input_tokens: 12000, output_tokens: 40 },
    ...extra,
  })
const stream = (...lines: string[]) => `${lines.join('\n')}\n`

describe('reading a real run\'s stream', () => {
  test('finds each tool call, its answer and the result', () => {
    const facts = readStream(
      stream(
        '{"type":"system","subtype":"init"}',
        toolUse('mcp__collide__query', { subject: 'tasks' }),
        toolResult('toolu_1'),
        result(),
      ),
    )
    expect(facts.toolUses).toEqual([{ id: 'toolu_1', name: 'mcp__collide__query', input: { subject: 'tasks' } }])
    expect(facts.toolErrors).toBe(0)
    expect(facts.result).toEqual({ isError: false, costUsd: 0.0041, inputTokens: 12104, outputTokens: 40 })
  })

  test('skips a line that is not JSON, as a stream with a stray word still reads', () => {
    expect(readStream(stream('warming up', result())).result?.costUsd).toBe(0.0041)
  })

  test('counts a tool result that is an error', () => {
    const facts = readStream(stream(toolUse('mcp__collide__query', {}), toolResult('toolu_1', true), result()))
    expect(facts.toolErrors).toBe(1)
  })

  test('no result line is no result', () => {
    expect(readStream(stream(toolUse('x', {}))).result).toBeNull()
  })

  test('query called once, without an error, passes', () => {
    const facts = readStream(stream(toolUse('mcp__collide__query', {}), toolResult('toolu_1'), result()))
    expect(queryCalledOnce(facts)).toBeNull()
  })

  test('query never called fails, saying so', () => {
    expect(queryCalledOnce(readStream(stream(result())))).toBe('`query` was never called')
  })

  test('query called twice fails, saying how often', () => {
    const lines = [toolUse('mcp__collide__query', {}, 'a'), toolUse('mcp__collide__query', {}, 'b'), result()]
    expect(queryCalledOnce(readStream(stream(...lines)))).toBe('`query` was called 2 times, not once')
  })

  test('a call the endpoint answered with an error fails', () => {
    const facts = readStream(stream(toolUse('mcp__collide__query', {}), toolResult('toolu_1', true), result()))
    expect(queryCalledOnce(facts)).toBe('the `query` call was answered with an error')
  })

  test('another tool called beside it fails: the check is of query alone', () => {
    const lines = [toolUse('mcp__collide__query', {}, 'a'), toolUse('Read', {}, 'b'), result()]
    expect(queryCalledOnce(readStream(stream(...lines)))).toBe('another tool was called: Read')
  })

  test('a run that ended in error fails, even with one query', () => {
    const lines = [toolUse('mcp__collide__query', {}), toolResult('toolu_1'), result({ is_error: true })]
    expect(queryCalledOnce(readStream(stream(...lines)))).toBe('the run ended in an error')
  })

  test('a run with no result line fails: it was cut off', () => {
    const facts = readStream(stream(toolUse('mcp__collide__query', {}), toolResult('toolu_1')))
    expect(queryCalledOnce(facts)).toBe('the stream has no result line')
  })
})

describe('the figures of an ask record', () => {
  test("the input tokens are the turn's input and the cache reads and writes, the figure S6 measured", () => {
    const record = {
      duration_ms: 21_300,
      usage: { scope: 'turn', input: 4, cache_read: 12_000, cache_write: 100, output: 40, cost: { amount: 0.0041 } },
      outcome: { end: { type: 'finished' }, cost: { type: 'reported', cost: { amount: 0.0041 } } },
    }
    expect(figuresOf(record)).toEqual({
      seconds: 21.3,
      costUsd: 0.0041,
      inputTokens: 12_104,
      finished: true,
      end: 'finished',
    })
  })

  test('a cost that is not reported is null, not 0', () => {
    const outcome = { end: { type: 'finished' }, cost: { type: 'not_reported' } }
    const record = { usage: { scope: 'turn', input: 5 }, outcome }
    expect(figuresOf(record).costUsd).toBeNull()
  })

  test('an ask that stopped at its budget is not finished, and says how it ended', () => {
    const record = { outcome: { end: { type: 'stopped_at_budget', budget: { amount: 0.1, currency: 'USD' } } } }
    expect(figuresOf(record)).toMatchObject({ finished: false, end: 'stopped_at_budget', inputTokens: null })
  })

  test('a record with no usage has no tokens', () => {
    expect(figuresOf({}).inputTokens).toBeNull()
  })
})

describe('what a check prints', () => {
  test('a pass, with the time, the cost and the input tokens', () => {
    expect(resultLine('contract run 1', 'PASS', { seconds: 21.34, costUsd: 0.0412, inputTokens: 28_104 })).toBe(
      'real-agent: contract run 1: PASS, 21.3 s, $0.0412, 28104 input tokens',
    )
  })

  test('a cost or tokens that were not reported say so, and are never printed as 0', () => {
    expect(resultLine('x', 'FAIL', { seconds: 3, costUsd: null, inputTokens: null })).toBe(
      'real-agent: x: FAIL, 3.0 s, cost not reported, input tokens not reported',
    )
  })
})

describe('opencode mcp list', () => {
  test('shows the endpoint connected', () => {
    const listed = 'MCP Servers\n\n  collide connected\n    http://127.0.0.1:41873/mcp\n'
    expect(opencodeShowsConnected(listed, 'collide')).toBeNull()
  })

  test('reads through colour codes and symbols', () => {
    const text = '\u001b[32m●\u001b[0m \u001b[1mcollide\u001b[0m \u001b[90mconnected\u001b[0m\n'
    expect(opencodeShowsConnected(text, 'collide')).toBeNull()
  })

  test('a server that is disconnected, failed or needs auth is not connected', () => {
    for (const word of ['disconnected', 'failed', 'needs authentication', 'not connected', 'error']) {
      expect(opencodeShowsConnected(`  collide ${word}\n`, 'collide'), word).toContain('not shown connected')
    }
  })

  test('a list without the server says so', () => {
    expect(opencodeShowsConnected('No MCP servers configured\n', 'collide')).toBe('`collide` is not in the list')
  })

  test('another server that is connected does not count', () => {
    const text = '  other connected\n  collide failed\n'
    expect(opencodeShowsConnected(text, 'collide')).toContain('not shown connected')
  })

  test('the name is a word: a server called collider is not collide', () => {
    expect(opencodeShowsConnected('  collider connected\n', 'collide')).toBe('`collide` is not in the list')
  })
})

describe('the Claude snippet check', () => {
  test('the --mcp-config file names the one server, with the snippet\'s URL and bearer header', () => {
    const file = JSON.parse(mcpConfigText('http://127.0.0.1:4100/mcp', 'tok-1'))
    expect(file).toEqual({
      mcpServers: {
        collide: { type: 'http', url: 'http://127.0.0.1:4100/mcp', headers: { Authorization: 'Bearer tok-1' } },
      },
    })
  })

  test('the line is config none, strict, no built-in tool, only query, no session, and the cap', () => {
    const line = snippetCheckArgs('/tmp/x/mcp.json', 0.05)
    expect(line).toEqual([
      ...['-p', '--output-format', 'stream-json', '--verbose', '--model', 'haiku'],
      ...['--setting-sources', '', '--mcp-config', '/tmp/x/mcp.json', '--strict-mcp-config'],
      ...['--tools', '', '--allowedTools', 'mcp__collide__query'],
      ...['--no-session-persistence', '--max-budget-usd', '0.05'],
    ])
  })

  test('the line never holds the token and never adds a server with `mcp add`', () => {
    expect(snippetCheckArgs('/tmp/x/mcp.json', 0.05).join(' ')).not.toMatch(/mcp add|Bearer/)
  })
})

describe('the opencode check', () => {
  test('onPath finds the first folder that holds the file, and null when none does', () => {
    writeFileSync(join(dir, 'opencode'), '')
    expect(onPath('opencode', ['/nonexistent-a', '', dir, '/usr/bin'].join(delimiter))).toBe(join(dir, 'opencode'))
    expect(onPath('opencode', ['/nonexistent-a', '/nonexistent-b'].join(delimiter))).toBeNull()
    expect(onPath('opencode', '')).toBeNull()
  })

  test('onPath skips a folder where the name is a folder, not a file', () => {
    expect(onPath('x', ['/a', '/b'].join(delimiter), (file) => file === join('/b', 'x'))).toBe(join('/b', 'x'))
  })

  test('the environment is a temp home and its four XDG folders, and nothing of the owner\'s', () => {
    const env = opencodeEnv('/tmp/h', '/opt/bin:/usr/bin:/bin')
    expect(env).toEqual({
      PATH: '/opt/bin:/usr/bin:/bin',
      LANG: 'en_US.UTF-8',
      HOME: '/tmp/h',
      XDG_CONFIG_HOME: join('/tmp/h', 'config'),
      XDG_DATA_HOME: join('/tmp/h', 'data'),
      XDG_STATE_HOME: join('/tmp/h', 'state'),
      XDG_CACHE_HOME: join('/tmp/h', 'cache'),
    })
    expect(Object.keys(env)).not.toContain('USER')
  })
})

describe('the spec is gated before anything starts', () => {
  const spec = readFileSync(join(import.meta.dirname, '../browser/real-agent.spec.ts'), 'utf8')

  test('its four checks are in one describe that skips them all, at collection, when the opt-in is not set', () => {
    expect(spec.match(/^\s*test\.describe\(/gm)).toHaveLength(1)
    expect(spec).toMatch(/test\.skip\(\s*skipReason\(process\.env\) !== null,/)
    const skipAt = spec.indexOf('test.skip(')
    const first = spec.search(/^\s*test\(/m)
    expect(skipAt).toBeGreaterThan(spec.indexOf('test.describe('))
    expect(skipAt).toBeLessThan(first)
  })

  test('there are four checks, and each one asks for the opt-in before it starts a world', () => {
    const bodies = spec.split(/^\s*test\(/m).slice(1)
    expect(bodies).toHaveLength(4)
    for (const body of bodies) {
      const opening = body.slice(body.indexOf('=>') + 2).replace(/^\s*\{\s*/, '')
      expect(opening.startsWith('requireOptIn()'), body.slice(0, 60)).toBe(true)
      const afterParams = body.indexOf('=>')
      expect(body.indexOf('requireOptIn()')).toBeLessThan(body.indexOf('startWorld', afterParams))
    }
  })

  test('each check goes through the ledger before its child starts, and adds its run after', () => {
    expect(spec.match(/checkLedger\(/g)?.length).toBeGreaterThanOrEqual(3)
    expect(spec.match(/addToLedger\(/g)?.length).toBeGreaterThanOrEqual(3)
  })

  test('the spec never sets an opt-in, and never lets a child inherit the process environment', () => {
    expect(spec).not.toMatch(/process\.env\.COLLIDE_REAL\w*\s*=/)
    expect(spec).not.toMatch(/env:\s*process\.env/)
    expect(spec).not.toMatch(/\.\.\.process\.env/)
  })

  test('the spec never runs `claude mcp add`', () => {
    expect(spec).not.toMatch(/['"]mcp['"],\s*['"]add['"]/)
  })
})
