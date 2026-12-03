// The dev app of a look (ts-0225-sz): `pnpm look start --app` runs `pnpm tauri dev --features dev-drive` over the
// look's root, detached in a process group of its own, and waits until the drive channel answers; `pnpm look stop`
// ends it.
// The processes are real, so this file has no test of its own: its plain parts are in `look-app-lib.ts`
// (`app/test/look-app.test.ts`), and the first run over the real window is the reviewer's.
//
// The rules. The app has an environment of `appEnv`'s keys alone, with the root as its `HOME`: it reads nothing of the
// person's and never reaches the real daemon or the keychain. Nothing here runs `claude` (the agent is the look's fake
// one unless `--agent real`, which the person makes with its cap). `stop` signals only the group `start` recorded, and
// only when every process in it is one `start` recorded, one that such a process made, or one that names the root.
import { execFileSync, spawn } from 'node:child_process'
import { closeSync, existsSync, openSync, writeFileSync } from 'node:fs'
import { connect, createServer } from 'node:net'
import { dirname, join } from 'node:path'
import { RECORDINGS } from '../app/browser/support/ask-recordings.ts'
import {
  DAEMON_EXE,
  COLLIDE_EXE,
  SOURCE_ROOT,
  alive,
  boardFromTree,
  readText,
  socketAnswers,
  waitFor,
  writeFakeClaude,
  writeLoginShell,
  writeModels,
} from '../app/browser/support/bridge-host.ts'
import { callDrive, driveFileIfAny, readDriveFile } from './drive-lib.ts'
import {
  type AppRecord,
  type Proc,
  APP_FILE,
  APP_LOG,
  appEnv,
  appPath,
  parsePs,
  parseRecord,
  recordText,
  tauriArgs,
  verifyGroup,
} from './look-app-lib.ts'
import { type StartOptions, findOnPath, writeSettings } from './look-lib.ts'

const APP_DIR = join(SOURCE_ROOT, 'app')
const FIXTURE = join(SOURCE_ROOT, 'fixtures', 'larder-board')

/** How long the first start may take: `tauri dev` builds the app with cargo, which takes minutes. */
const DRIVE_FILE_WITHIN = 20 * 60_000

/** How long the window may take to load its page and start its driver, after the app wrote its file. */
const SNAPSHOT_WITHIN = 3 * 60_000

/** How long the app and its dev server are given to end after `drive.quit`, and after each signal. */
const QUIT_WITHIN = 60_000
const SIGNAL_WITHIN = 15_000

export const BUILD_FOR_APP =
  'cargo build --package collide-host --bin collide --bin collide-daemon --bin collide-guard'

export function isAppLook(root: string): boolean {
  return existsSync(join(root, APP_FILE))
}

/** What the app needs that it does not build itself, named with the command that builds each, or an empty list. */
export function missingForApp(): string[] {
  const missing: string[] = []
  const binaries = [DAEMON_EXE, COLLIDE_EXE].filter((file) => !existsSync(file))
  // `tauri dev` builds the app, which starts the daemon beside itself, so the daemon has to be built already.
  if (binaries.length > 0) missing.push(`${binaries.join(', ')} not built. Build them with:\n  ${BUILD_FOR_APP}`)
  if (!existsSync(join(APP_DIR, 'node_modules', '.bin', 'tauri'))) {
    missing.push('the tauri command of the app is not installed. Install it with:\n  pnpm install')
  }
  if (findOnPath('pnpm', process.env.PATH ?? '') === null) missing.push('no `pnpm` on your PATH')
  return missing
}

function psAll(): Proc[] {
  const text = execFileSync('/bin/ps', ['-axo', 'pid=,ppid=,pgid=,lstart=,command='], {
    encoding: 'utf8',
    env: { LC_ALL: 'C' },
    maxBuffer: 64 * 1024 * 1024,
  })
  return parsePs(text)
}

function readRecord(root: string): AppRecord | null {
  const text = readText(join(root, APP_FILE))
  return text === '' ? null : parseRecord(text)
}

function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer()
    server.once('error', reject)
    server.listen(0, '127.0.0.1', () => {
      const port = (server.address() as { port: number }).port
      server.close(() => resolve(port))
    })
  })
}

function logTail(root: string): string {
  const lines = readText(join(root, APP_LOG)).split('\n')
  return lines.slice(-30).join('\n')
}

export interface AppStarted {
  port: number
  log: string
  board: string
}

/** Makes what the app runs over, starts it, waits until the drive channel answers. The root and its marker exist. */
export async function beginApp(root: string, options: StartOptions): Promise<AppStarted> {
  const person = process.env
  const pnpm = findOnPath('pnpm', person.PATH ?? '')
  if (pnpm === null) throw new Error('no `pnpm` on your PATH')
  const cargoHome = person.CARGO_HOME ?? join(person.HOME ?? '', '.cargo')
  const path = appPath({
    root,
    agent: options.agent,
    personPath: person.PATH ?? '',
    nodeDir: dirname(process.execPath),
    pnpmDir: dirname(pnpm),
    cargoHome,
  })
  if (options.agent === 'fake') writeFakeClaude(root, RECORDINGS[options.recording]!, null)
  const shell = writeLoginShell(root, path)
  writeModels(root)
  writeSettings(root, options, person)
  const board = join(root, 'larder')
  boardFromTree(FIXTURE, board, 'larder board')
  const env = appEnv({ root, shell, path, person })

  const log = join(root, APP_LOG)
  const fd = openSync(log, 'w')
  const port = await freePort()
  const child = spawn(pnpm, tauriArgs(port), {
    cwd: APP_DIR,
    env,
    detached: true,
    stdio: ['ignore', fd, fd],
  })
  closeSync(fd)
  let exited: string | null = null
  child.once('exit', (code, signal) => (exited = `code ${code}, signal ${signal}`))
  child.once('error', (error) => (exited = error.message))
  child.unref()
  const pgid = child.pid
  if (pgid === undefined) throw new Error(`could not start ${pnpm}`)
  // Recorded at once, so that a start that fails from here on still ends this group and no other.
  const leader = psAll().find((p) => p.pid === pgid)
  const record: AppRecord = {
    pgid,
    started_ms: Date.now(),
    members: leader === undefined ? [] : [{ pid: leader.pid, start: leader.start }],
  }
  writeFileSync(join(root, APP_FILE), recordText(record))

  const failed = (what: string) => `${what}. The app ${exited === null ? 'is still running' : `ended (${exited})`}. ` +
    `The end of ${log}:\n${logTail(root)}`
  await waitFor('the app to write its drive file', DRIVE_FILE_WITHIN, () => {
    if (exited !== null) throw new Error(failed('the app ended before it started the drive'))
    return existsSync(join(root, 'run', 'drive.json'))
  }).catch((error: Error) => {
    throw new Error(failed(error.message))
  })
  const file = readDriveFile(root)
  await waitFor('the window to answer drive.snapshot', SNAPSHOT_WITHIN, async () => {
    if (exited !== null) throw new Error(failed('the app ended before its window answered'))
    return callDrive(file, 'drive.snapshot', {}).then(
      () => true,
      () => false,
    )
  }).catch((error: Error) => {
    throw new Error(failed(error.message))
  })
  const members = psAll().filter((p) => p.pgid === pgid)
  writeFileSync(
    join(root, APP_FILE),
    recordText({ ...record, members: members.map((p) => ({ pid: p.pid, start: p.start })) }),
  )
  await openBoardInWindow(root, file, board).catch((error: Error) => {
    throw new Error(failed(error.message))
  })
  return { port: file.port, log, board }
}

/**
 * Opens the fixture board on the app's daemon, picks it as a window does (an agent's Test reads the board picked last),
 * and reloads the window, which then shows it, as the bridge look opens its board. The window's own way in is the
 * folder picker, a native dialog that the drive cannot reach.
 */
async function openBoardInWindow(root: string, file: ReturnType<typeof readDriveFile>, board: string): Promise<void> {
  const owner = await ownerConnect(root)
  try {
    const opened = await owner.call('board.open', { root: board, init_git: false })
    const id = opened?.board?.id
    if (typeof id !== 'string') throw new Error(`board.open gave no board id for ${board}`)
    await owner.call('board.pick', { board: id })
  } finally {
    owner.close()
  }
  await callDrive(file, 'drive.reload', {})
  const shown = { role: 'button', name: 'Ask', timeout_ms: 1_000 }
  await waitFor('the window to show the board', SNAPSHOT_WITHIN, () =>
    callDrive(file, 'drive.wait_for', shown).then(
      () => true,
      () => false,
    ),
  )
}

/** The lines `look status` adds for a look that has a dev app. */
export async function appStatus(root: string): Promise<string[]> {
  const record = readRecord(root)
  const members = record === null ? [] : psAll().filter((p) => p.pgid === record.pgid)
  const lines = [`app: ${members.length > 0 ? `running (${members.length} processes)` : 'not running'}`]
  try {
    const file = readDriveFile(root)
    const answers = await callDrive(file, 'drive.snapshot', {}).then(
      () => 'yes',
      () => 'no',
    )
    lines.push(`drive: port ${file.port}, answers: ${answers}`)
  } catch {
    lines.push('drive: no file')
  }
  return lines
}

function signalGroup(root: string, record: AppRecord, signal: NodeJS.Signals): void {
  const { members, offenders } = verifyGroup(psAll(), record, root)
  if (members.length === 0) return
  if (offenders.length > 0) {
    const named = offenders.map((p) => `${p.pid} ${p.command}`).join('\n')
    throw new Error(`the group ${record.pgid} holds processes that start did not make, so it is left:\n${named}`)
  }
  process.kill(-record.pgid, signal)
}

const groupEnded = (record: AppRecord) => () => !psAll().some((p) => p.pgid === record.pgid)

/** Ends the app and its dev server, then the look's daemon. */
export async function stopApp(root: string): Promise<void> {
  const record = readRecord(root)
  if (record !== null) {
    // The app ends itself on `drive.quit`, and `tauri dev` and its dev server end with it. An app that quit already
    // took its drive file away, and its daemon is still to be stopped.
    const drive = driveFileIfAny(root)
    if (drive !== null) await callDrive(drive, 'drive.quit', {}).catch(() => undefined)
    let ended = await waitFor('the app to end', QUIT_WITHIN, groupEnded(record)).then(() => true, () => false)
    for (const signal of ['SIGTERM', 'SIGKILL'] as const) {
      if (ended) break
      signalGroup(root, record, signal)
      ended = await waitFor('the app to end', SIGNAL_WITHIN, groupEnded(record)).then(() => true, () => false)
    }
    if (!ended) throw new Error(`the app's process group ${record.pgid} did not end`)
  }
  await stopDaemon(root)
}

interface Owner {
  call(method: string, params: unknown): Promise<any>
  close(): void
}

/** The owner's protocol over the daemon's socket: one JSON-RPC message a line, and `initialize` first. */
async function ownerConnect(root: string): Promise<Owner> {
  const token = readText(join(root, 'run', 'token'))
  const socket = connect(join(root, 'run', 'd.sock'))
  await new Promise<void>((resolve, reject) => {
    socket.once('connect', resolve)
    socket.once('error', reject)
  })
  let buffered = ''
  let next = 1
  const waiting = new Map<number, (message: { result?: unknown; error?: { message: string } }) => void>()
  socket.on('data', (chunk) => {
    buffered += chunk.toString('utf8')
    for (let end = buffered.indexOf('\n'); end >= 0; end = buffered.indexOf('\n')) {
      const line = buffered.slice(0, end)
      buffered = buffered.slice(end + 1)
      const message = JSON.parse(line) as { id?: number; result?: unknown; error?: { message: string } }
      if (typeof message.id === 'number') waiting.get(message.id)?.(message)
    }
  })
  socket.on('error', () => undefined)
  const owner: Owner = {
    call: (method, params) =>
      new Promise((resolve, reject) => {
        const id = next++
        const timer = setTimeout(() => reject(new Error(`${method}: the daemon did not answer in 20 s`)), 20_000)
        waiting.set(id, (message) => {
          clearTimeout(timer)
          if (message.error !== undefined) reject(new Error(`${method}: ${message.error.message}`))
          else resolve(message.result)
        })
        socket.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`)
      }),
    close: () => socket.destroy(),
  }
  await owner.call('initialize', { protocol: 1, token, client: 'look' })
  return owner
}

/**
 * Stops the runs that are live (their shims and agents outlive a daemon that is killed), then the daemon, as the bridge
 * does when it ends. The daemon's pid is the one it reports of itself, and it is signalled only when that process
 * is a `collide-daemon`.
 */
async function stopDaemon(root: string): Promise<void> {
  const socketPath = join(root, 'run', 'd.sock')
  if (!(await socketAnswers(socketPath))) return
  const owner = await ownerConnect(root)
  let pid: number
  try {
    const live = await owner.call('run.list', { scope: 'live' })
    for (const run of (live.runs ?? []) as { id: string }[]) {
      await owner.call('run.stop', { run: run.id, grace_secs: 1 })
    }
    pid = (await owner.call('daemon.status', {})).pid as number
  } finally {
    owner.close()
  }
  const command = psAll().find((p) => p.pid === pid)?.command ?? ''
  if (!command.includes('collide-daemon')) {
    throw new Error(`the daemon's pid ${pid} is not a collide-daemon: ${command}`)
  }
  process.kill(pid, 'SIGTERM')
  const quiet = () => !alive(pid) || undefined
  await waitFor('the daemon to end', 30_000, quiet)
}
