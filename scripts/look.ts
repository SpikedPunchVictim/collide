// A look at the app's page in a browser, over a real daemon on a short temp root, with S6's fixture board open
// (ts-0224-tj): `pnpm look start`, `pnpm look status <root>` and `pnpm look stop <root>`.
//
// `start --app` (ts-0225-sz) starts the dev app in place of the bridge: `pnpm tauri dev --features dev-drive` over the
// same kind of root, so that an agent can operate the real window with `pnpm drive` (`scripts/look-app.ts`).
//
// `start` makes a root below `/tmp`, copies the fixture board into a git repository there, writes the settings, starts
// the test bridge (`app/src-tauri/src/bin/collide-bridge/`) detached, so that it outlives this command, opens the board
// through it and prints the page's address with its token. It builds nothing: a missing piece is named with the command
// that builds it. `stop` asks the bridge to end, waits for every process that names the root, and removes the root by
// its exact path, and only a root that `start` marked.
//
// The test rule, as the browser tests keep it. The bridge has an environment of `PATH` alone, and gives its daemon
// `env_clear()` plus `HOME` and `COLLIDE_DAEMON_ROOT`, both the root. A look never reads or writes the real
// `~/.config/collide`, the real daemon root or the keychain. The one thing of the person's that a look can hold is the
// real `HOME` in the Claude entry's `env`, with `--agent real`, so that `claude` finds its login. Nothing here runs
// `claude`; a real ask is the person's to make, and it costs money.
import { mkdtempSync, realpathSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { RECORDINGS } from '../app/browser/support/ask-recordings.ts'
import {
  BRIDGE_EXE,
  COLLIDE_EXE,
  DAEMON_EXE,
  SOURCE_ROOT,
  TARGET,
  alive,
  ancestorPids,
  boardFromTree,
  bridgeRpc,
  launchBridge,
  parseStartLines,
  postShutdown,
  processesNaming,
  readText,
  removeTree,
  socketAnswers,
  uiToolsPortIn,
  waitFor,
  writeFakeClaude,
  writeLoginShell,
  writeModels,
} from '../app/browser/support/bridge-host.ts'
import { appStatus, beginApp, isAppLook, missingForApp, stopApp } from './look-app.ts'
import {
  type StartOptions,
  MARKER,
  MARKER_TEXT,
  assertLookRoot,
  checkRootLength,
  findOnPath,
  parseArgs,
  personHome,
  personUser,
  writeSettings,
} from './look-lib.ts'

const FIXTURE = join(SOURCE_ROOT, 'fixtures', 'larder-board')

/** Where `look start` looks for the page, unless `--page` says. */
const DEFAULT_PAGE = join(TARGET, 'bridge-page')

/** The epic of the fixture has twelve tasks. */
const TASKS = 12

/** How long the board's first listing may take. Starting a process is slow on a busy machine. */
const LISTING_WITHIN = 120_000

/** How long a stop waits for the bridge and every process that names the root to end. */
const END_WITHIN = 60_000

const BUILD_BINARIES =
  'cargo build --package collide-host --package collide-app ' +
  '--bin collide --bin collide-daemon --bin collide-guard --bin collide-bridge ' +
  '--features collide-app/test-bridge'

const buildPage = (page: string) =>
  `pnpm --filter @collide/app exec vite build --config vite.bridge.config.ts --outDir ${page} --emptyOutDir`

/** What the look needs that it does not build, named with the command that builds each, or an empty list. */
function missingPieces(page: string): string[] {
  const missing: string[] = []
  const binaries = [BRIDGE_EXE, DAEMON_EXE, COLLIDE_EXE].filter((file) => !isFile(file))
  if (binaries.length > 0) missing.push(`${binaries.join(', ')} not built. Build them with:\n  ${BUILD_BINARIES}`)
  if (!isFile(join(page, 'bridge.html'))) {
    missing.push(`the bridge page ${join(page, 'bridge.html')} is not built. Build it with:\n  ${buildPage(page)}`)
  }
  return missing
}

function isFile(path: string): boolean {
  return statSync(path, { throwIfNoEntry: false })?.isFile() === true
}

/** The folder `--base` names, as its real path: the board compares real paths, and `/tmp` is a link on macOS. */
function realBase(base: string): string {
  try {
    return realpathSync(base)
  } catch {
    throw new Error(`--base ${base} is not a folder`)
  }
}

/** Polls `read` until it gives something, for as long as `within` allows. */
async function until<T>(what: () => string, within: number, read: () => Promise<T | undefined | false>): Promise<T> {
  const end = Date.now() + within
  for (;;) {
    const found = await read()
    if (found) return found
    if (Date.now() > end) throw new Error(`timed out after ${within} ms waiting for: ${what()}`)
    await new Promise((resolve) => setTimeout(resolve, 100))
  }
}

interface Listing {
  tasks: { key: string }[]
  refreshing: boolean
}

/** Opens the board through the bridge, as the app's Open folder does, and waits until it lists the epic's tasks. */
async function openBoard(url: string, token: string, repo: string): Promise<void> {
  const opened = await bridgeRpc<{ board: { id: string } }>(url, token, 'board.open', { root: repo, init_git: false })
  const board = opened.board.id
  let last = ''
  await until(() => `the board to list its ${TASKS} tasks. Last seen: ${last}`, LISTING_WITHIN, async () => {
    const listing = await bridgeRpc<Listing>(url, token, 'task.list', { board })
    const keys = listing.tasks.map((task) => task.key).filter((key) => key.startsWith('plan:ts-'))
    last = `${keys.length} tasks, refreshing: ${listing.refreshing}`
    return !listing.refreshing && keys.length === TASKS
  })
}

function bridgeDir(root: string): string {
  return join(root, 'bridge')
}

async function start(options: StartOptions): Promise<void> {
  // Before anything is made: the longest socket path, and what the look needs of the person.
  const base = realBase(options.base)
  checkRootLength(join(base, 'look.XXXXXX'))
  const page = options.page ?? DEFAULT_PAGE
  if (options.agent === 'real') {
    personHome(process.env)
    personUser(process.env)
    if (findOnPath('claude', process.env.PATH ?? '') === null) throw new Error('--agent real: no `claude` on your PATH')
  }
  const missing = options.app ? missingForApp() : missingPieces(page)
  if (missing.length > 0) throw new Error(`a built piece is missing. Nothing was made.\n${missing.join('\n')}`)

  const root = realpathSync(mkdtempSync(join(base, 'look.')))
  try {
    writeFileSync(join(root, MARKER), MARKER_TEXT)
    checkRootLength(root)
    if (options.app) {
      const started = await beginApp(root, options)
      printApp(root, started, options)
      return
    }
    const url = await begin(root, page, options)
    printStarted(root, url, options)
  } catch (failure) {
    await end(root).catch((trouble) => console.error(`look: ${trouble instanceof Error ? trouble.message : trouble}`))
    throw failure
  }
}

/** Makes what the bridge runs over, starts it, opens the board. Gives the page's address. */
async function begin(root: string, page: string, options: StartOptions): Promise<{ page: string; tools: number }> {
  const path =
    options.agent === 'fake'
      ? [join(root, 'bin'), dirname(process.execPath), '/usr/bin', '/bin']
      : [...(process.env.PATH ?? '').split(':').filter((dir) => dir !== ''), dirname(process.execPath)]
  if (options.agent === 'fake') writeFakeClaude(root, RECORDINGS[options.recording]!, null)
  const shell = writeLoginShell(root, path)
  writeModels(root)
  writeSettings(root, options, process.env)
  const repo = join(root, 'larder')
  boardFromTree(FIXTURE, repo, 'larder board')

  const launched = await launchBridge({ root, shell, page, detachedDir: bridgeDir(root), parent: null })
  const tools = await uiToolsPortIn(launched.detachedDir)
  const url = `http://127.0.0.1:${launched.bridged.port}`
  await openBoard(url, launched.bridged.token, repo)
  return { page: `${url}/#token=${launched.bridged.token}`, tools }
}

function printStarted(root: string, started: { page: string; tools: number }, options: StartOptions): void {
  const agent = options.agent === 'fake' ? `fake Claude, recording ${options.recording}` : 'real Claude'
  console.log(`root: ${root}`)
  console.log(`page: ${started.page}`)
  console.log(`ui-tools: ${started.tools}`)
  console.log(`board: ${join(root, 'larder')}`)
  console.log(`agent: ${agent}`)
  if (options.agent === 'real') {
    console.log(`A real ask spends money: up to $${options.budget} each (budget_usd on the Claude entry).`)
    console.log('Make one only when the owner approved this run and its cap.')
  }
  console.log(`Stop it with: pnpm look stop ${root}`)
}

function printApp(root: string, started: { port: number; log: string; board: string }, options: StartOptions): void {
  const agent = options.agent === 'fake' ? `fake Claude, recording ${options.recording}` : 'real Claude'
  console.log(`root: ${root}`)
  console.log(`drive port: ${started.port}`)
  console.log(`log: ${started.log}`)
  console.log(`board: ${started.board} (open in the window)`)
  console.log(`agent: ${agent}`)
  console.log(`Drive it with: pnpm drive --root ${root} snapshot`)
  console.log('Other methods: click, type, key, wait_for, menu, screenshot, console, reload, quit.')
  console.log(`  pnpm drive --root ${root} click '{"role":"button","name":"Ask"}'`)
  if (options.agent === 'real') {
    console.log(`A real ask spends money: up to $${options.budget} each (budget_usd on the Claude entry).`)
    console.log('Make one only when the owner approved this run and its cap.')
  }
  console.log(`Stop it with: pnpm look stop ${root}`)
}

/** What the bridge printed, and whether its process is there. */
function bridgeState(root: string) {
  const lines = parseStartLines(readText(join(bridgeDir(root), 'out')))
  const pidText = readText(join(bridgeDir(root), 'pid'))
  const pid = pidText === '' ? null : Number(pidText)
  return { lines, pid, running: pid !== null && alive(pid) }
}

async function status(root: string): Promise<void> {
  assertLookRoot(root)
  const { lines, pid, running } = bridgeState(root)
  const naming = processesNaming(root).filter((p) => !ancestorPids().has(p.pid))
  console.log(`root: ${root}`)
  console.log(`bridge: ${running ? `running (pid ${pid})` : 'not running'}`)
  if (lines !== null && running) {
    const url = `http://127.0.0.1:${lines.port}`
    console.log(`page: ${url}/#token=${lines.token}`)
    if (lines.uiToolsPort !== null) console.log(`ui-tools: ${lines.uiToolsPort}`)
    const answers = await bridgeRpc(url, lines.token, 'board.list').then(
      () => 'yes',
      () => 'no',
    )
    console.log(`answers: ${answers}`)
  }
  console.log(`processes naming the root: ${naming.length}`)
  if (isAppLook(root)) for (const line of await appStatus(root)) console.log(line)
}

/** The processes that name `root`, not counting the command that asks and the shells and `pnpm` above it. */
function namingRoot(root: string) {
  const above = ancestorPids()
  return processesNaming(root).filter((p) => !above.has(p.pid))
}

/**
 * Ends the bridge, waits until no process names the root and the daemon's socket is quiet, then removes the root by
 * its exact path. A root with a process still there is left, and the processes are named.
 */
async function end(root: string): Promise<void> {
  assertLookRoot(root)
  if (isAppLook(root)) await stopApp(root)
  const { lines, pid, running } = bridgeState(root)
  if (running && lines !== null) {
    await postShutdown(`http://127.0.0.1:${lines.port}`, lines.token).catch(() => undefined)
  } else if (running && pid !== null && namingRoot(root).some((p) => p.pid === pid)) {
    // It never printed its token, so it cannot be asked. It is this look's own process, and it has no daemon yet.
    process.kill(pid, 'SIGTERM')
  }
  const ended = await waitFor('the processes of the look to end', END_WITHIN, () => namingRoot(root).length === 0).then(
    () => true,
    () => false,
  )
  const left = namingRoot(root).map((p) => `${p.pid} ${p.command}`)
  if (!ended || left.length > 0) {
    throw new Error(`the root is left, because these still name it:\n${left.join('\n')}`)
  }
  if (await socketAnswers(join(root, 'run', 'd.sock'))) {
    throw new Error('the root is left, because the daemon still answers on its socket')
  }
  removeTree(root)
}

async function main(argv: readonly string[]): Promise<void> {
  const command = parseArgs(argv)
  if (command.command === 'start') return start(command)
  if (command.command === 'status') return status(command.root)
  await end(command.root)
  console.log(`stopped and removed ${command.root}`)
}

try {
  await main(process.argv.slice(2))
} catch (failure) {
  console.error(`look: ${failure instanceof Error ? failure.message : String(failure)}`)
  process.exitCode = 1
}
