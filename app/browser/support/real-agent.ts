// The rules every opt-in check against a real agent keeps (ts-0212-km), ported from Stage 3's live harness
// (`host/tests/adapters/claude/real.rs`, ts-0070-mk), as plain functions over text and an environment: the opt-in, the
// spend ledger, the environment of a real child, and the readers of what a real run leaves. None of them starts a
// process, so Vitest tests each one (`app/test/real-agent-gate.test.ts`); the spec that uses them is
// `app/browser/real-agent.spec.ts`.
//
// Nothing here runs unless `COLLIDE_REAL_AGENT=1` is set, and a check that is not opted in is skipped before any world,
// daemon or child starts. The ledger is required: a run that cannot be added up is not run.
import { appendFileSync, readFileSync, statSync } from 'node:fs'
import { delimiter, join } from 'node:path'

export type Env = Readonly<Record<string, string | undefined>>

/** The opt-in. Only the value `1` opens it. Stage 3's own variable, `COLLIDE_REAL_CLAUDE`, does not. */
export const OPT_IN_ENV = 'COLLIDE_REAL_AGENT'

/** The file of the spend ledger: one line a run, `name`, `cap`, `cost`, tab separated (`real.rs`, `LEDGER_ENV`). */
export const LEDGER_ENV = 'COLLIDE_REAL_LEDGER'

/** The `claude` under test: this variable, else `~/.local/bin/claude` (`real.rs`, `binary`). */
export const BIN_ENV = 'COLLIDE_REAL_CLAUDE_BIN'

/** The most the runs of one ledger may add up to: the owner's cap for the item's run, `ts-0213-as` (plan, Stage 6b). */
export const LEDGER_LIMIT_USD = 1.0

/**
 * The cap of one ask (`budget_usd` on the entry, so `--max-budget-usd`). Three contract asks and four of the token
 * comparison come to $0.70 at the cap, and the snippet check's own cap is below, so a clean run is under the limit.
 */
export const ASK_CAP_USD = 0.1

/** The cap of the snippet check's `claude -p`, which calls `query` once and says so. */
export const SNIPPET_CAP_USD = 0.05

/** `opencode mcp list` calls no model, so its cap is nothing. It still goes through the ledger. */
export const OPENCODE_CAP_USD = 0

// ---- the opt-in ----------------------------------------------------------------------------------------------------

/** Why the checks are skipped, or null when the opt-in is set. */
export function optInReason(env: Env): string | null {
  if (env[OPT_IN_ENV] === '1') return null
  return `${OPT_IN_ENV}=1 is not set (these checks run a real agent and spend money)`
}

/** The `claude` under test. */
export function claudeBinary(env: Env): string {
  return env[BIN_ENV] ?? join(env.HOME ?? '', '.local/bin/claude')
}

function isFile(path: string): boolean {
  return statSync(path, { throwIfNoEntry: false })?.isFile() === true
}

/**
 * Why the checks are skipped, or null when they can run: the opt-in first, and only then the binary, so a run without
 * the opt-in looks at nothing. `isFileAt` is the lookup, for a test.
 */
export function skipReason(env: Env, isFileAt: (path: string) => boolean = isFile): string | null {
  const reason = optInReason(env)
  if (reason !== null) return reason
  const binary = claudeBinary(env)
  return isFileAt(binary) ? null : `there is no \`claude\` at ${binary}`
}

/** Throws the reason when the opt-in is not set. The first line of every check: a check cannot start by mistake. */
export function requireOptIn(env: Env = process.env): void {
  const reason = optInReason(env)
  if (reason !== null) throw new Error(reason)
}

// ---- the spend ledger ----------------------------------------------------------------------------------------------

const NUMBER = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/

/** What the ledger has spent: the third column of each line. A line with none, or with no number, is skipped. */
export function ledgerTotal(text: string): number {
  let spent = 0
  for (const line of text.split('\n')) {
    const cost = line.split('\t')[2]
    if (cost !== undefined && NUMBER.test(cost)) spent += Number(cost)
  }
  return spent
}

/**
 * Why a run of `name` with `cap` is refused: `cap` added to what the ledger has spent is over `limit`. Null when it may
 * run. The rule and the words are `ledger_refusal` of `real.rs`.
 */
export function ledgerRefusal(text: string, name: string, cap: number, limit: number): string | null {
  const spent = ledgerTotal(text)
  if (spent + cap > limit + 1e-9) {
    return `\`${name}\` is not run: $${spent.toFixed(4)} spent and a cap of $${cap} would pass $${limit}`
  }
  return null
}

function ledgerPath(env: Env, name: string): string {
  const path = env[LEDGER_ENV]
  if (path === undefined || path === '') throw new Error(`\`${name}\` is not run: ${LEDGER_ENV} names no ledger`)
  return path
}

function readLedger(path: string): string {
  try {
    return readFileSync(path, 'utf8')
  } catch (failure) {
    if ((failure as NodeJS.ErrnoException).code === 'ENOENT') return ''
    throw failure
  }
}

/**
 * Refuses (throws) when `cap` added to what the ledger has spent is over [`LEDGER_LIMIT_USD`], and when the environment
 * names no ledger: unlike Stage 3's `check_ledger`, which only says so, a run that cannot be added up is not run
 * (`check_ledger_within` of `real.rs`, the stricter of its two).
 */
export function checkLedger(env: Env, name: string, cap: number): void {
  const path = ledgerPath(env, name)
  const refusal = ledgerRefusal(readLedger(path), name, cap, LEDGER_LIMIT_USD)
  if (refusal !== null) throw new Error(refusal)
}

/**
 * Adds one run to the ledger and gives the line it wrote. A cost the agent did not report is counted at the cap, never
 * as free.
 */
export function addToLedger(env: Env, name: string, cap: number, cost: number | null): string {
  const path = ledgerPath(env, name)
  const line = `${name}\t${cap}\t${cost ?? cap}\n`
  appendFileSync(path, line)
  return line
}

// ---- the environment of a real child ------------------------------------------------------------------------------

/** The variables of the owner's that a real child gets: the login lives under the real home, so `HOME` and `USER`. */
export function loginEnv(env: Env): Record<string, string> {
  const { HOME, USER } = env
  if (HOME === undefined || !HOME.startsWith('/')) {
    throw new Error('a real run needs an absolute HOME: `claude` finds its login there')
  }
  if (USER === undefined || USER === '') throw new Error('a real run needs a USER: `claude` finds its login with it')
  return { HOME, USER, DISABLE_AUTOUPDATER: '1' }
}

/**
 * The environment of a `claude` this process starts itself, and nothing else of this process (`child_env` of
 * `real.rs`): `PATH`, `LANG`, the owner's `HOME` and `USER`, and the auto-updater off. It is the whole environment, to
 * be given with no other.
 */
export function claudeChildEnv(env: Env): Record<string, string> {
  return { PATH: '/usr/bin:/bin', LANG: 'en_US.UTF-8', ...loginEnv(env) }
}

/** `text` with the token, and its URL-encoded form, replaced. Nothing that is printed or kept holds a token. */
export function redactToken(text: string, token: string): string {
  if (token === '') return text
  return text.replaceAll(token, '<token>').replaceAll(encodeURIComponent(token), '<token>')
}

// ---- the Claude snippet check -------------------------------------------------------------------------------------

/**
 * The `--mcp-config` file of the snippet check: the server the Claude snippet names, as `claude mcp add --transport
 * http` would have written it, made from the URL and the header the snippet was parsed to. `claude mcp add` is never
 * run.
 */
export function mcpConfigText(url: string, token: string): string {
  const server = { type: 'http', url, headers: { Authorization: `Bearer ${token}` } }
  return `${JSON.stringify({ mcpServers: { collide: server } }, null, 2)}\n`
}

/**
 * The words of the snippet check's `claude -p`: the stream, config none, only the one MCP server, no built-in tool,
 * only `query` allowed, no session kept, and the check's own budget. The request is on stdin.
 */
export function snippetCheckArgs(mcpFile: string, capUsd: number): string[] {
  return [
    ...['-p', '--output-format', 'stream-json', '--verbose', '--model', 'haiku'],
    ...['--setting-sources', '', '--mcp-config', mcpFile, '--strict-mcp-config'],
    ...['--tools', '', '--allowedTools', 'mcp__collide__query'],
    ...['--no-session-persistence', '--max-budget-usd', String(capUsd)],
  ]
}

/** What the snippet check asks: one call of `query`, so the stream shows the endpoint was reached with the snippet. */
export const SNIPPET_REQUEST =
  'Call the `query` tool of the `collide` server once, with the subject `tasks`. Then reply with the word done.'

// ---- the opencode check -------------------------------------------------------------------------------------------

/** The first file called `name` in the folders of `path` (colon separated), or null. Nothing is run. */
export function onPath(name: string, path: string, isFileAt: (file: string) => boolean = isFile): string | null {
  for (const folder of path.split(delimiter)) {
    if (folder === '') continue
    const file = join(folder, name)
    if (isFileAt(file)) return file
  }
  return null
}

/**
 * The whole environment of `opencode mcp list`: a home of its own and the four XDG folders below it, never the owner's,
 * so what it reads and writes stays in `home`. `path` is where `opencode` is, then the system's.
 */
export function opencodeEnv(home: string, path: string): Record<string, string> {
  return {
    PATH: path,
    LANG: 'en_US.UTF-8',
    HOME: home,
    XDG_CONFIG_HOME: join(home, 'config'),
    XDG_DATA_HOME: join(home, 'data'),
    XDG_STATE_HOME: join(home, 'state'),
    XDG_CACHE_HOME: join(home, 'cache'),
  }
}

// ---- what a run leaves --------------------------------------------------------------------------------------------

export interface ToolUse {
  readonly id: string
  readonly name: string
  readonly input: unknown
}

export interface StreamResult {
  readonly isError: boolean
  readonly costUsd: number | null
  readonly inputTokens: number | null
  readonly outputTokens: number | null
}

export interface StreamFacts {
  readonly toolUses: readonly ToolUse[]
  readonly toolErrors: number
  readonly result: StreamResult | null
}

type Json = Record<string, any>

/** The input tokens of a Claude `usage` object: the input, the cache writes and the cache reads. */
function usageInput(usage: Json | undefined): number | null {
  if (usage === undefined || usage === null) return null
  const parts = [usage.input_tokens, usage.cache_creation_input_tokens, usage.cache_read_input_tokens]
  const numbers = parts.filter((part): part is number => typeof part === 'number')
  return numbers.length === 0 ? null : numbers.reduce((sum, part) => sum + part, 0)
}

/** What a `claude -p --output-format stream-json` run wrote: its tool calls, its tool errors, its result. */
export function readStream(text: string): StreamFacts {
  const toolUses: ToolUse[] = []
  let toolErrors = 0
  let result: StreamResult | null = null
  for (const line of text.split('\n')) {
    let parsed: Json
    try {
      parsed = JSON.parse(line)
    } catch {
      continue
    }
    if (parsed === null || typeof parsed !== 'object') continue
    const content: Json[] = Array.isArray(parsed.message?.content) ? parsed.message.content : []
    if (parsed.type === 'assistant') {
      for (const block of content) {
        if (block.type === 'tool_use') toolUses.push({ id: block.id, name: block.name, input: block.input })
      }
    } else if (parsed.type === 'user') {
      for (const block of content) if (block.type === 'tool_result' && block.is_error === true) toolErrors += 1
    } else if (parsed.type === 'result') {
      const output = parsed.usage?.output_tokens
      result = {
        isError: parsed.is_error === true,
        costUsd: typeof parsed.total_cost_usd === 'number' ? parsed.total_cost_usd : null,
        inputTokens: usageInput(parsed.usage),
        outputTokens: typeof output === 'number' ? output : null,
      }
    }
  }
  return { toolUses, toolErrors, result }
}

const isQuery = (name: string) => name === 'query' || name.endsWith('__query')

/**
 * Why a run of the Claude snippet check fails, or null when `query` was called once and nothing else was: the check is
 * of the endpoint the snippet names, so a run that called another tool, or that the endpoint answered with an error,
 * does not show it.
 */
export function queryCalledOnce(facts: StreamFacts): string | null {
  const queries = facts.toolUses.filter((use) => isQuery(use.name))
  if (queries.length === 0) return '`query` was never called'
  if (queries.length > 1) return `\`query\` was called ${queries.length} times, not once`
  const other = facts.toolUses.find((use) => !isQuery(use.name))
  if (other !== undefined) return `another tool was called: ${other.name}`
  if (facts.toolErrors > 0) return 'the `query` call was answered with an error'
  if (facts.result === null) return 'the stream has no result line'
  if (facts.result.isError) return 'the run ended in an error'
  return null
}

export interface Figures {
  readonly seconds: number | null
  readonly costUsd: number | null
  readonly inputTokens: number | null
  readonly finished: boolean
  readonly end: string
}

/**
 * What the daemon's record of an ask (`<root>/data/asks/<ask>/record.json`) says it took: the time, the cost, the input
 * tokens and how it ended. A figure the agent did not report is null, never 0.
 */
export function figuresOf(record: Json): Figures {
  const end: string = record.outcome?.end?.type ?? 'unknown'
  const cost = record.usage?.cost?.amount ?? record.outcome?.cost?.cost?.amount
  return {
    seconds: typeof record.duration_ms === 'number' ? record.duration_ms / 1000 : null,
    costUsd: typeof cost === 'number' ? cost : null,
    inputTokens: recordInput(record.usage),
    finished: end === 'finished',
    end,
  }
}

function recordInput(usage: Json | undefined): number | null {
  if (usage === undefined || usage === null) return null
  const numbers = [usage.input, usage.cache_read, usage.cache_write].filter((n): n is number => typeof n === 'number')
  return numbers.length === 0 ? null : numbers.reduce((sum, n) => sum + n, 0)
}

/** What a `claude -p` stream says it took: its cost and input tokens, and the `seconds` the caller measured. */
export function streamFigures(facts: StreamFacts, seconds: number): Omit<Figures, 'finished' | 'end'> {
  return { seconds, costUsd: facts.result?.costUsd ?? null, inputTokens: facts.result?.inputTokens ?? null }
}

/** The line a check prints for each run: its verdict, time, cost and input tokens. */
export function resultLine(
  name: string,
  verdict: 'PASS' | 'FAIL',
  figures: Pick<Figures, 'seconds' | 'costUsd' | 'inputTokens'>,
): string {
  const seconds = figures.seconds === null ? 'time not reported' : `${figures.seconds.toFixed(1)} s`
  const cost = figures.costUsd === null ? 'cost not reported' : `$${figures.costUsd.toFixed(4)}`
  const tokens = figures.inputTokens === null ? 'input tokens not reported' : `${figures.inputTokens} input tokens`
  return `real-agent: ${name}: ${verdict}, ${seconds}, ${cost}, ${tokens}`
}

// ---- opencode -----------------------------------------------------------------------------------------------------

const ANSI = /\u001b\[[0-9;?]*[A-Za-z]/g
const NOT_CONNECTED = /\b(disconnected|not connected|failed|error|needs auth\w*|unauthorized|disabled)\b/i

/**
 * Why `opencode mcp list` does not show the server `name` connected, or null when it does. The server's line, and the
 * lines indented below it, must say `connected` and none of the words that say it is not. The words of opencode's
 * list are read from the line, not from a recording: the check prints what opencode wrote, so a different wording is
 * seen and the reader here changed.
 */
export function opencodeShowsConnected(output: string, name: string): string | null {
  const lines = output.replace(ANSI, '').split('\n')
  const named = new RegExp(`(^|[^\\w-])${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}($|[^\\w-])`)
  const at = lines.findIndex((line) => named.test(line))
  if (at < 0) return `\`${name}\` is not in the list`
  const indent = (line: string) => line.length - line.trimStart().length
  const block = [lines[at]!]
  for (const line of lines.slice(at + 1)) {
    if (line.trim() === '' || indent(line) <= indent(lines[at]!)) break
    block.push(line)
  }
  const text = block.join('\n')
  if (/\bconnected\b/i.test(text) && !NOT_CONNECTED.test(text)) return null
  return `\`${name}\` is not shown connected: ${text.trim()}`
}
