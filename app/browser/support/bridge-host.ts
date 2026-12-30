// What the browser tests and a look (`scripts/look.ts`) both need to run the test bridge
// (`app/src-tauri/src/bin/collide-bridge/`): the fake login shell, fake Claude and its recordings on the daemon's
// `PATH`, a git board made from a tree, starting the bridge and reading its start lines, calling it, and stopping it.
// The bridge starts the daemon, so nothing here touches the real home, the real launchd or a real daemon.
//
// This file is run by `node` as well as by Playwright, so it keeps to what Node strips types from: no enums and no
// constructor parameter properties.
//
// The daemon decides who is asking from the process tree, and a run inside a run of Collide has that run's marker in
// its parents. The bridge is therefore started the way `host/tests/common/detached.rs` starts a command: with a shell
// between that is gone before the bridge starts, so the bridge has no process of the caller among its parents.
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { chmodSync, cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { request } from 'node:http'
import { connect } from 'node:net'
import { join } from 'node:path'
import { FAKE_SCRIPT } from './recordings.ts'

export const SOURCE_ROOT = join(import.meta.dirname, '..', '..', '..')
export const TARGET = process.env.CARGO_TARGET_DIR ?? join(SOURCE_ROOT, 'target')

/** The binaries `global-setup.ts` builds. The bridge starts the daemon that is beside it. */
export const BRIDGE_EXE = join(TARGET, 'debug', 'collide-bridge')
export const DAEMON_EXE = join(TARGET, 'debug', 'collide-daemon')
export const COLLIDE_EXE = join(TARGET, 'debug', 'collide')

const PYTHON = '/usr/bin/python3'
const GIT_ENV = {
  PATH: '/usr/bin:/bin',
  HOME: '/nonexistent',
  GIT_CONFIG_GLOBAL: '/dev/null',
  GIT_CONFIG_SYSTEM: '/dev/null',
  GIT_CONFIG_NOSYSTEM: '1',
}

export function git(dir: string, ...args: string[]): string {
  return execFileSync('git', args, { cwd: dir, env: GIT_ENV, encoding: 'utf8' }).trim()
}

/** An empty repository on `main` in `dir`, which exists. It has the identity of the merge commits that accept makes. */
export function initRepository(dir: string): void {
  git(dir, 'init', '-q', '-b', 'main')
  git(dir, 'config', 'user.name', 'test')
  git(dir, 'config', 'user.email', 'test@example.invalid')
  git(dir, 'config', 'commit.gpgsign', 'false')
}

/** Commits everything below `dir`. */
export function commitAll(dir: string, message: string): void {
  git(dir, 'add', '.')
  git(dir, 'commit', '-q', '-m', message)
}

/** A copy of the fixture tree `from` in a new folder `to`, as a git repository with one commit: a board. */
export function boardFromTree(from: string, to: string, message: string): void {
  cpSync(from, to, { recursive: true })
  initRepository(to)
  commitAll(to, message)
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

export async function waitFor<T>(what: string, within: number, read: () => T | undefined | false): Promise<T> {
  const until = Date.now() + within
  for (;;) {
    const found = read()
    if (found) return found
    if (Date.now() > until) throw new Error(`timed out after ${within} ms waiting for: ${what}`)
    await sleep(25)
  }
}

export function alive(pid: number): boolean {
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}

export function readText(file: string): string {
  try {
    return readFileSync(file, 'utf8').trim()
  } catch {
    return ''
  }
}

interface Process {
  readonly pid: number
  readonly ppid: number
  readonly command: string
}

/** The pid, parent pid and command of every process of this user, from `ps`. */
function processes(): Process[] {
  const text = execFileSync('/bin/ps', ['-axo', 'pid=,ppid=,command='], {
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  })
  return text
    .split('\n')
    .map((line) => /^\s*(\d+)\s+(\d+)\s+(.*)$/.exec(line))
    .filter((match) => match !== null)
    .map((match) => ({ pid: Number(match[1]), ppid: Number(match[2]), command: match[3]! }))
}

/** The processes whose command line names `text`, other than this one. */
export function processesNaming(text: string): Process[] {
  return processes().filter((p) => p.pid !== process.pid && p.command.includes(text))
}

/** This process's parent, its parent's parent and so on: the shell and `pnpm` that a command line names a root in. */
export function ancestorPids(): Set<number> {
  const parents = new Map(processes().map((p) => [p.pid, p.ppid]))
  const found = new Set<number>()
  for (let pid = parents.get(process.pid); pid !== undefined && pid > 1 && !found.has(pid); pid = parents.get(pid)) {
    found.add(pid)
  }
  return found
}

/** Whether something answers on the Unix socket at `path`. */
export function socketAnswers(path: string): Promise<boolean> {
  return new Promise((resolve) => {
    const socket = connect(path)
    socket.once('connect', () => {
      socket.destroy()
      resolve(true)
    })
    socket.once('error', () => resolve(false))
  })
}

/**
 * The `claude` script: the version, and the recording played for a first launch and for one with `--resume`. It is
 * made in `<root>/bin`, with each launch's arguments appended to `claude-calls.log` beside it. The recordings are the
 * texts `first` and `resumed`, written to `first.jsonl` and `resumed.jsonl` in the root.
 */
export function writeFakeClaude(root: string, first: string, resumed: string | null): void {
  const bin = join(root, 'bin')
  mkdirSync(bin)
  const firstFile = join(root, 'first.jsonl')
  writeFileSync(firstFile, first)
  let resumedFile: string | null = null
  if (resumed !== null) {
    resumedFile = join(root, 'resumed.jsonl')
    writeFileSync(resumedFile, resumed)
  }
  const shQuote = (value: string) => `'${value.replaceAll("'", "'\\''")}'`
  const play = (recording: string) =>
    `exec ${shQuote(PYTHON)} ${shQuote(FAKE_SCRIPT)} --emulate-hooks ${shQuote(recording)} "$@"`
  const resume = resumedFile === null ? '' : `case " $* " in *" --resume "*) ${play(resumedFile)} ;; esac\n`
  const script =
    `#!/bin/sh\necho "$*" >> ${shQuote(join(bin, 'claude-calls.log'))}\n` +
    `if [ "$*" = "--version" ]; then echo "2.1.325 (Claude Code)"; exit 0; fi\n` +
    `${resume}${play(firstFile)}\n`
  writeFileSync(join(bin, 'claude'), script, { mode: 0o755 })
  chmodSync(join(bin, 'claude'), 0o755)
}

/**
 * The login shell the daemon runs to read its base environment (`$SHELL -l -i -c <script>`, so the script is the
 * fourth argument). It sets `PATH` to `path` and runs the script. Gives the shell's path, `<root>/fake-shell`.
 */
export function writeLoginShell(root: string, path: readonly string[]): string {
  const shell = join(root, 'fake-shell')
  const quoted = `'${path.join(':').replaceAll("'", "'\\''")}'`
  writeFileSync(shell, `#!/bin/sh\nexport PATH=${quoted}\neval "$4"\n`, { mode: 0o755 })
  chmodSync(shell, 0o755)
  return shell
}

/** The aliases of `models.yaml`, below the `HOME` of the daemon, which is the root. */
export function writeModels(root: string): void {
  mkdirSync(join(root, '.config', 'collide'), { recursive: true })
  writeFileSync(
    join(root, '.config', 'collide', 'models.yaml'),
    'tools:\n  claude:\n    fast: { name: haiku }\n    strong: { name: opus }\n',
  )
}

/**
 * `$1` is the folder for the files, the rest is the command. The outer shell ends at once; the subshell it leaves waits
 * for it to be gone before it starts the command, so the command is an orphan, and records its pid and its exit code.
 */
const LAUNCHER = `dir=$1; shift
(
  while kill -0 $$ 2>/dev/null; do sleep 0.01; done
  "$@" </dev/null >"$dir/out" 2>"$dir/err" &
  pid=$!
  echo $pid >"$dir/pid.tmp"; mv "$dir/pid.tmp" "$dir/pid"
  wait $pid
  echo $? >"$dir/code.tmp"; mv "$dir/code.tmp" "$dir/code"
) </dev/null >/dev/null 2>&1 &
`

/** What the bridge prints when it listens: its port and token, and the port of the UI-tools endpoint it hosts. */
export interface StartLines {
  readonly port: number
  readonly token: string
  readonly uiToolsPort: number | null
}

/**
 * Reads the bridge's start lines, `listening <port> <token>` and `ui-tools <port>`. Gives null until the first is
 * there; the UI-tools port is null until the second is.
 */
export function parseStartLines(text: string): StartLines | null {
  const lines = text.split('\n')
  const listening = lines.find((line) => line.startsWith('listening '))
  if (listening === undefined) return null
  const [, port, token] = listening.split(' ')
  const tools = lines.find((line) => line.startsWith('ui-tools '))
  return { port: Number(port), token: token!, uiToolsPort: tools === undefined ? null : Number(tools.split(' ')[1]) }
}

export interface BridgeStart {
  readonly root: string
  readonly shell: string
  /** The built page the bridge serves, as `--static`. */
  readonly page: string
  /** A new folder for the bridge's `pid`, `out` (its start lines), `err` and `code` files. */
  readonly detachedDir: string
  /**
   * The process the bridge ends with, as `--parent`. With none, the bridge outlives the caller, and is made the
   * leader of a process group of its own, so that a signal to the caller's group does not reach it.
   */
  readonly parent: number | null
  /**
   * A bundle of built-in packs for the daemon to read, as `--packs` (the bridge hands it to the daemon as
   * `COLLIDE_BUILTIN_PACKS`, its one variable beyond the cleared four). With none, the daemon reads the folder
   * `pnpm build:packs` stages in the checkout.
   */
  readonly packs?: string
}

export interface Launched {
  readonly bridged: StartLines
  readonly detachedDir: string
  readonly pid: number
}

/** Starts a bridge over `start.root` as the launcher above does, and waits for its start lines. */
export async function launchBridge(start: BridgeStart): Promise<Launched> {
  const { detachedDir } = start
  mkdirSync(detachedDir)
  const args = ['--root', start.root, '--shell', start.shell, '--static', start.page]
  if (start.parent !== null) args.push('--parent', String(start.parent))
  if (start.packs !== undefined) args.push('--packs', start.packs)
  const launcher = spawn('/bin/sh', ['-c', LAUNCHER, 'sh', detachedDir, BRIDGE_EXE, ...args], {
    env: { PATH: '/usr/bin:/bin' },
    stdio: 'ignore',
    detached: start.parent === null,
  })
  const status = await new Promise<number | null>((resolve, reject) => {
    launcher.once('error', reject)
    launcher.once('exit', resolve)
  })
  if (status !== 0) throw new Error(`the launcher exited with ${status}`)
  const pid = await waitFor('the bridge to start', 15_000, () => {
    const text = readText(join(detachedDir, 'pid'))
    return text === '' ? undefined : Number(text)
  })
  const bridged = await waitFor('the bridge to listen', 60_000, () => {
    const lines = parseStartLines(readText(join(detachedDir, 'out')))
    if (lines === null) {
      const ended = readText(join(detachedDir, 'code'))
      if (ended !== '') throw new Error(`the bridge ended with ${ended}: ${readText(join(detachedDir, 'err'))}`)
      return undefined
    }
    return lines
  })
  return { bridged, detachedDir, pid }
}

/** The port of the UI-tools endpoint, from the line the bridge prints once it listens. */
export function uiToolsPortIn(detachedDir: string): Promise<number> {
  return waitFor('the bridge to print the UI-tools port', 60_000, () => {
    const lines = parseStartLines(readText(join(detachedDir, 'out')))
    return lines?.uiToolsPort ?? undefined
  })
}

/** One call of the owner's protocol through the bridge, as the page makes it. */
export async function bridgeRpc<T = any>(url: string, token: string, method: string, params: unknown = {}): Promise<T> {
  const answer = await fetch(`${url}/rpc`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
    body: JSON.stringify({ method, params }),
  })
  const body = (await answer.json()) as { result?: T; error?: { message: string } }
  if (body.error !== undefined) throw new Error(`${method}: ${body.error.message}`)
  return body.result as T
}

/** `POST /shutdown`: the bridge stops the runs that are live, then the daemon, and ends. Resolves once it answers. */
export function postShutdown(url: string, token: string): Promise<void> {
  return new Promise<void>((resolve, reject) => {
    const call = request(
      `${url}/shutdown`,
      { method: 'POST', headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json' } },
      (answer) => {
        answer.resume()
        answer.on('end', () => resolve())
      },
    )
    call.on('error', reject)
    call.end('{}')
  })
}

/** Makes `root` writable and removes it: the daemon's cache is read-only, and `rm` cannot empty it. */
export function removeTree(root: string): void {
  spawnSync('/bin/chmod', ['-R', 'u+w', root])
  rmSync(root, { recursive: true, force: true })
}
