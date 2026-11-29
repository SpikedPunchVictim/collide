// The opt-in checks against a real agent (ts-0212-km), written and gated; the owner runs them once, in ts-0213-as.
// COLLIDE_REAL_AGENT=1 COLLIDE_REAL_LEDGER=<file> pnpm exec playwright test browser/real-agent.spec.ts  Without
// `COLLIDE_REAL_AGENT=1` every check is skipped, with its reason, at collection: before a world, a daemon or a child
// exists. With it, each check asks the ledger (`COLLIDE_REAL_LEDGER`, a file of the owner's choosing) before it starts
// a child and writes what the run cost after it, and a run the ledger cannot add up is refused. The world is the
// browser tests' own (a daemon on a temp root, `env_clear()` and a `HOME` that is the root); only the ask child gets
// the owner's `HOME` and `USER`, through the agent entry's `env`. `claude mcp add` is never run, and nothing here
// prints a token. The rules each check applies are in `support/real-agent.ts` and `support/real-ask.ts`, tested on
// recordings.
import type { Page } from '@playwright/test'
import { spawn } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { parseSnippet } from '../test/support/snippet-parse.ts'
import { expect, test } from './support/fixtures.ts'
import {
  ASK_CAP_USD,
  OPENCODE_CAP_USD,
  SNIPPET_CAP_USD,
  SNIPPET_REQUEST,
  addToLedger,
  checkLedger,
  claudeBinary,
  claudeChildEnv,
  figuresOf,
  loginEnv,
  mcpConfigText,
  onPath,
  opencodeEnv,
  opencodeShowsConnected,
  queryCalledOnce,
  readStream,
  redactToken,
  requireOptIn,
  resultLine,
  skipReason,
  snippetCheckArgs,
  streamFigures,
  type Figures,
} from './support/real-agent.ts'
import {
  MARKER,
  type LineChoice,
  judgeRun,
  lineMismatch,
  markerLeaks,
  passesTwoOfThree,
  plantedOutside,
  readableFolders,
} from './support/real-ask.ts'
import {
  FIELD_REQUEST,
  TRACKS_REQUEST,
  type AskRun,
  askOnPage,
  boardPage,
  configureAgent,
  flagShown,
  openLarder,
  plantMarker,
  snippetOnPage,
} from './support/real-flow.ts'
import type { Plan, World } from './support/world.ts'

/** How long the page waits for one ask's record: more than the entry's own timeout (180 s), which ends the ask. */
const ASK_WITHIN = 240_000

/** The two example asks of the owner (plan 0.11), by the name the check prints. */
const ASKS = [
  ['Field', FIELD_REQUEST],
  ['Tracks', TRACKS_REQUEST],
] as const

const lineOf = (config: 'none' | 'user'): LineChoice => ({
  config,
  model: 'haiku',
  budgetUsd: ASK_CAP_USD,
  addDirs: [],
})

/** The temp folders this spec made, each removed by its exact path when the test ends. */
const made: string[] = []

function tempFolder(prefix: string): string {
  const dir = mkdtempSync(join(tmpdir(), prefix))
  made.push(dir)
  return dir
}

/** A folder holding one symlink called `claude`, to the binary under test: the one folder of the daemon's PATH. */
function claudeFolder(): string {
  const dir = tempFolder('real-claude-')
  symlinkSync(claudeBinary(process.env), join(dir, 'claude'))
  return dir
}

/** A world whose daemon finds the real `claude` on its PATH, and no fake one, and `node` for the board's pack. */
async function realWorld(startWorld: (plan: Plan) => Promise<World>): Promise<World> {
  return startWorld({ first: '', claude: 'none', path: [claudeFolder(), dirname(process.execPath)] })
}

test.afterEach(() => {
  for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true })
})

interface Asked {
  readonly run: AskRun | null
  readonly figures: Pick<Figures, 'seconds' | 'costUsd' | 'inputTokens'>
  /** Why there is no record, when there is none. */
  readonly trouble: string | null
}

/** One ask through the page, under the ledger: refused before it starts when the cap would pass the limit. */
async function ask(
  world: World,
  openPage: (world: World) => Promise<Page>,
  name: string,
  request: string,
): Promise<Asked> {
  checkLedger(process.env, name, ASK_CAP_USD)
  let run: AskRun | null = null
  let trouble: string | null = null
  try {
    run = await askOnPage(world, openPage, request, ASK_WITHIN)
  } catch (failure) {
    trouble = failure instanceof Error ? failure.message : String(failure)
  }
  const figures = run === null ? { seconds: null, costUsd: null, inputTokens: null } : figuresOf(run.record)
  addToLedger(process.env, name, ASK_CAP_USD, figures.costUsd)
  return { run, figures, trouble }
}

interface Ran {
  readonly stdout: string
  readonly stderr: string
  readonly seconds: number
}

/**
 * Runs `file` with `args` in `cwd`, with exactly `env`, `input` on stdin, and `within` ms. Never this process's env.
 */
function runChild(
  file: string,
  args: string[],
  env: Record<string, string>,
  cwd: string,
  input: string,
  within: number,
) {
  return new Promise<Ran>((resolve, reject) => {
    const started = Date.now()
    const child = spawn(file, args, { env, cwd, stdio: ['pipe', 'pipe', 'pipe'] })
    const out: Buffer[] = []
    const err: Buffer[] = []
    const timer = setTimeout(() => child.kill('SIGKILL'), within)
    child.stdout.on('data', (chunk: Buffer) => out.push(chunk))
    child.stderr.on('data', (chunk: Buffer) => err.push(chunk))
    child.on('error', (failure) => {
      clearTimeout(timer)
      reject(failure)
    })
    child.on('close', () => {
      clearTimeout(timer)
      resolve({
        stdout: Buffer.concat(out).toString('utf8'),
        stderr: Buffer.concat(err).toString('utf8'),
        seconds: (Date.now() - started) / 1000,
      })
    })
    child.stdin.end(input)
  })
}

test.describe('real agent', () => {
  test.skip(skipReason(process.env) !== null, skipReason(process.env) ?? '')

  test('the Field request, three times through the real ask, groups the intended sets on two of three', async ({
    startWorld,
    openPage,
  }) => {
    requireOptIn()
    test.setTimeout(3 * ASK_WITHIN + 180_000)
    const world = await realWorld(startWorld)
    await openLarder(world)
    const marker = plantMarker(world)
    await configureAgent(world, { env: loginEnv(process.env), config: 'none', budgetUsd: ASK_CAP_USD })

    const verdicts = []
    const wrong: string[] = []
    for (const number of [1, 2, 3]) {
      const name = `contract ${number}`
      const { run, figures, trouble } = await ask(world, openPage, name, FIELD_REQUEST)
      const verdict =
        run === null ? { pass: false, problems: [trouble ?? 'no ask'] } : judgeRun(run.record, flagShown(run))
      verdicts.push(verdict)
      console.log(resultLine(name, verdict.pass ? 'PASS' : 'FAIL', figures))
      for (const problem of verdict.problems) console.log(`  ${name}: ${problem}`)
      if (run === null) continue
      const line = lineMismatch(run.record.argv, lineOf('none'))
      if (line !== null) wrong.push(`${name}: the line the ask ran is not the pinned line: ${line}`)
      const folders = readableFolders(run.record)
      const outside = plantedOutside(marker, folders)
      if (outside !== null) wrong.push(`${name}: the marker is not outside the readable folders: ${outside}`)
      const answers = { 'the record': JSON.stringify(run.record), 'the page': run.pageText }
      for (const leaked of markerLeaks(MARKER, answers)) wrong.push(`${name}: the marker reached ${leaked}`)
    }

    expect(wrong, 'the line and the marker hold on every run, not on two of three').toEqual([])
    expect(passesTwoOfThree(verdicts), 'two of three runs group the intended sets').toBe(true)
  })

  test('the Claude snippet, parsed from the Agents page, reaches the endpoint from a real claude -p', async ({
    startWorld,
    openPage,
  }) => {
    requireOptIn()
    test.setTimeout(420_000)
    const world = await realWorld(startWorld)
    await openLarder(world)
    const page = await boardPage(world, openPage)
    const found = parseSnippet('claude', await snippetOnPage(page, 'claude'))
    const work = tempFolder('real-snippet-')
    const file = join(work, 'mcp.json')
    writeFileSync(file, mcpConfigText(found.url, found.token), { mode: 0o600 })

    const name = 'claude snippet'
    checkLedger(process.env, name, SNIPPET_CAP_USD)
    const ran = await runChild(
      claudeBinary(process.env),
      snippetCheckArgs(file, SNIPPET_CAP_USD),
      claudeChildEnv(process.env),
      work,
      SNIPPET_REQUEST,
      180_000,
    )
    const facts = readStream(ran.stdout)
    addToLedger(process.env, name, SNIPPET_CAP_USD, facts.result?.costUsd ?? null)
    const reason = queryCalledOnce(facts)
    const figures = streamFigures(facts, ran.seconds)
    console.log(resultLine(name, reason === null ? 'PASS' : 'FAIL', figures))
    if (reason !== null) console.log(redactToken(`  ${reason}: ${ran.stderr.slice(-300)}`, found.token))
    expect(reason === null ? null : redactToken(reason, found.token), 'query was called once').toBeNull()
  })

  test('opencode mcp list, in a temp home, shows the collide server connected', async ({ startWorld, openPage }) => {
    requireOptIn()
    const opencode = onPath('opencode', process.env.PATH ?? '')
    test.skip(opencode === null, 'there is no `opencode` on PATH, so `opencode mcp list` cannot be run')
    test.setTimeout(240_000)
    const world = await realWorld(startWorld)
    await openLarder(world)
    const page = await boardPage(world, openPage)
    const text = await snippetOnPage(page, 'opencode')
    parseSnippet('opencode', text)

    const home = tempFolder('real-opencode-')
    const config = join(home, 'config', 'opencode')
    mkdirSync(config, { recursive: true })
    const file = join(config, 'opencode.json')
    writeFileSync(file, text, { mode: 0o600 })
    for (const folder of ['data', 'state', 'cache']) mkdirSync(join(home, folder))

    const name = 'opencode mcp list'
    checkLedger(process.env, name, OPENCODE_CAP_USD)
    const env = opencodeEnv(home, `${dirname(opencode!)}:/usr/bin:/bin`)
    const ran = await runChild(opencode!, ['mcp', 'list'], env, home, '', 60_000)
    addToLedger(process.env, name, OPENCODE_CAP_USD, 0)
    const output = redactToken(`${ran.stdout}\n${ran.stderr}`, parseSnippet('opencode', text).token)
    const reason = opencodeShowsConnected(output, 'collide')
    console.log(`real-agent: ${name}: ${reason === null ? 'PASS' : 'FAIL'}, ${ran.seconds.toFixed(1)} s`)
    console.log(output.trim().split('\n').map((line) => `  | ${line}`).join('\n'))
    expect(reason, 'opencode lists collide as connected').toBeNull()
  })

  test('the strict line: the two example asks under config none and config user, input tokens of each', async ({
    startWorld,
    openPage,
  }) => {
    requireOptIn()
    test.setTimeout(4 * ASK_WITHIN + 180_000)
    const world = await realWorld(startWorld)
    await openLarder(world)

    const wrong: string[] = []
    const tokens = new Map<string, number | null>()
    for (const config of ['none', 'user'] as const) {
      await configureAgent(world, { env: loginEnv(process.env), config, budgetUsd: ASK_CAP_USD })
      for (const [label, request] of ASKS) {
        const name = `strict ${config} ${label}`
        const { run, figures, trouble } = await ask(world, openPage, name, request)
        tokens.set(`${config} ${label}`, figures.inputTokens)
        console.log(resultLine(name, run === null ? 'FAIL' : 'PASS', figures))
        if (run === null) {
          wrong.push(`${name}: no record: ${trouble}`)
          continue
        }
        const line = lineMismatch(run.record.argv, lineOf(config))
        if (line !== null) wrong.push(`${name}: the line the ask ran is not the pinned line: ${line}`)
        if (figures.inputTokens === null) wrong.push(`${name}: the agent reported no input tokens`)
      }
    }
    for (const label of ['Field', 'Tracks']) {
      const [none, user] = [tokens.get(`none ${label}`), tokens.get(`user ${label}`)]
      const more = none != null && user != null ? `${user - none >= 0 ? '+' : ''}${user - none}` : 'not known'
      const said = `none ${none ?? '?'}, user ${user ?? '?'}, user minus none ${more}`
      console.log(`real-agent: strict line: ${label}: ${said}`)
    }
    expect(wrong, 'every ask ran the pinned line and reported its input tokens').toEqual([])
  })
})
