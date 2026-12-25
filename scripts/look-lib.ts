// The plain parts of `scripts/look.ts`: its arguments, the length check on the root, the settings file, the marker that
// `look stop` needs before it removes a folder. None of them starts a process, so Vitest tests them
// (`app/test/look.test.ts`).
import {
  accessSync,
  constants,
  lstatSync,
  mkdirSync,
  readFileSync,
  realpathSync,
  statSync,
  writeFileSync,
} from 'node:fs'
import { delimiter, isAbsolute, join } from 'node:path'
import { parseArgs as nodeParseArgs } from 'node:util'
import { RECORDINGS } from '../app/browser/support/ask-recordings.ts'

/**
 * `MAX_SOCKET_PATH_BYTES` of `host/src/daemon.rs`: the longest `AF_UNIX` path macOS takes. A test fails when the two
 * differ.
 */
export const MAX_SOCKET_PATH_BYTES = 103

/**
 * The longest ask id the check allows for. The window makes `ask-<ms in base 36>-<counter>` (`freshId` in
 * `app/src/ask/controller.ts`): `ask-`, 8 characters (until 2059), `-` and the counter, which grows by one for each ask
 * of a window. Six digits of counter is a million asks. A test fails when the id's shape changes.
 */
const ASK_ID_STAMP = 'z'.repeat(8)
const ASK_ID_COUNTER = '9'.repeat(6)
const ASK_ID = `ask-${ASK_ID_STAMP}-${ASK_ID_COUNTER}`
export const ASK_ID_MAX_BYTES = ASK_ID.length

/**
 * The names below `<root>/data/runs/<ask id>`: the ask's phase (`PHASE_NAME` of `host/src/ask_runner.rs`) and the
 * shim's (`SOCKET_DIR` and `SOCKET` of `host/src/shim.rs`). A test fails when they change.
 */
const ASK_SHIM_SOCKET = 'ask/shim/s'

/** The file `look start` writes in the root, and the text it holds. `look stop` removes only a folder that has it. */
export const MARKER = '.collide-look'
export const MARKER_TEXT = 'collide look 1\n'

export const DEFAULT_BUDGET = 0.05

/** The longest socket path a look can make: the shim socket of an ask, with the longest ask id. */
export function longestSocketPath(root: string): string {
  return `${root}/data/runs/${ASK_ID}/${ASK_SHIM_SOCKET}`
}

/** Refuses a root whose longest socket path is over the limit, naming the path, its length and the limit. */
export function checkRootLength(root: string): void {
  const path = longestSocketPath(root)
  const bytes = Buffer.byteLength(path)
  if (bytes > MAX_SOCKET_PATH_BYTES) {
    throw new Error(
      `${path} is ${bytes} bytes, over the ${MAX_SOCKET_PATH_BYTES}-byte limit of a socket path. ` +
        "It is the path of an ask's shim socket, with the longest ask id a window can make. Use a shorter --base.",
    )
  }
}

export type Agent = 'fake' | 'real'

export interface StartOptions {
  agent: Agent
  recording: string
  /** The cap of the Claude entry, in dollars. Only `--agent real` has one. */
  budget: number
  base: string
  /** The built bridge page, or null for the default folder. */
  page: string | null
  /** Start the dev app (`pnpm tauri dev` with the drive channel) in place of the bridge page (ts-0225-sz). */
  app: boolean
}

export type Command =
  | ({ command: 'start' } & StartOptions)
  | { command: 'status'; root: string }
  | { command: 'stop'; root: string }

const USAGE =
  'use: look start [--app] [--agent fake|real] [--recording <name>] [--budget <usd>] [--base <dir>] ' +
  '[--page <dir>] | look status <root> | look stop <root>'

export function parseArgs(argv: readonly string[]): Command {
  const { values, positionals } = nodeParseArgs({
    args: [...argv],
    allowPositionals: true,
    strict: true,
    options: {
      agent: { type: 'string' },
      recording: { type: 'string' },
      budget: { type: 'string' },
      base: { type: 'string' },
      page: { type: 'string' },
      app: { type: 'boolean' },
    },
  })
  const [command, ...rest] = positionals
  if (command === undefined) throw new Error(`there is no command. Use start, status or stop. ${USAGE}`)
  if (command === 'status' || command === 'stop') {
    if (Object.keys(values).length > 0) throw new Error(`${command} takes no flag. ${USAGE}`)
    if (rest.length !== 1) throw new Error(`${command} takes one root, the folder \`look start\` printed. ${USAGE}`)
    return { command, root: rest[0]! }
  }
  if (command !== 'start') throw new Error(`unknown command \`${command}\`. Use start, status or stop. ${USAGE}`)
  if (rest.length > 0) throw new Error(`start takes no root; it makes one. ${USAGE}`)

  const agent = values.agent ?? 'fake'
  if (agent !== 'fake' && agent !== 'real') throw new Error(`--agent is fake or real, not \`${agent}\``)
  const recording = values.recording ?? 'lens'
  if (!(recording in RECORDINGS)) {
    throw new Error(`no recording named \`${recording}\`. The recordings are: ${Object.keys(RECORDINGS).join(', ')}`)
  }
  if (agent === 'real' && values.recording !== undefined) throw new Error('--recording needs --agent fake')
  if (agent === 'fake' && values.budget !== undefined) throw new Error('--budget needs --agent real')
  const budget = values.budget === undefined ? DEFAULT_BUDGET : Number(values.budget)
  if (!Number.isFinite(budget) || budget <= 0) {
    throw new Error(`--budget is a number of dollars above 0, not \`${values.budget}\``)
  }
  if (values.app === true && values.page !== undefined) {
    throw new Error('--page is the bridge page; --app starts the dev app, which has none')
  }
  const app = values.app === true
  return { command, agent, recording, budget, base: values.base ?? '/tmp', page: values.page ?? null, app }
}

/**
 * The settings of a `--agent real` look: the Claude entry with a budget, and the person's `HOME` and `USER` in its
 * `env`, because `claude` finds its login by them: the app's own environment has no `USER`, and with `HOME` alone
 * `claude` says "Not logged in". No comment: the daemon refuses a file that has one. A JSON string is a YAML string.
 */
export function settingsText(budget: number, home: string, user: string): string {
  return [
    'ask:',
    '  agent: claude-haiku',
    'agents:',
    '  claude-haiku:',
    `    budget_usd: ${budget}`,
    '    env:',
    `      HOME: ${JSON.stringify(home)}`,
    `      USER: ${JSON.stringify(user)}`,
    '',
  ].join('\n')
}

/** The person's `HOME`, which `claude` finds its login in. It has to be absolute. */
export function personHome(env: NodeJS.ProcessEnv): string {
  const home = env.HOME
  if (home === undefined || !isAbsolute(home)) {
    throw new Error('--agent real needs an absolute HOME: `claude` finds its login there')
  }
  return home
}

/** The person's `USER`, which `claude` finds its login with, beside `HOME`. It cannot be empty. */
export function personUser(env: NodeJS.ProcessEnv): string {
  const user = env.USER
  if (user === undefined || user === '') throw new Error('--agent real needs a USER: `claude` finds its login with it')
  return user
}

/**
 * Writes the settings file under the root's own `HOME` (the bridge gives its daemon the root as `HOME`). Gives false
 * and writes nothing for the fake agent, which needs none. The person's `HOME` is the one of `env`.
 */
export function writeSettings(
  root: string,
  options: { agent: Agent; budget: number },
  env: NodeJS.ProcessEnv,
): boolean {
  if (options.agent === 'fake') return false
  const home = personHome(env)
  const user = personUser(env)
  const dir = join(root, '.config', 'collide')
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'config.yaml'), settingsText(options.budget, home, user), { mode: 0o600 })
  return true
}

/** Refuses a path that is not the root of a look: one `look start` made has the marker, and is its own real path. */
export function assertLookRoot(root: string): void {
  if (!isAbsolute(root)) throw new Error(`${root} is not an absolute path`)
  const found = lstatSync(root, { throwIfNoEntry: false })
  if (found === undefined || !found.isDirectory()) {
    throw new Error(found?.isSymbolicLink() ? `${root} is a link; give the real path` : `no folder at ${root}`)
  }
  const real = realpathSync(root)
  if (real !== root) throw new Error(`${root} is not a real path; give the real path, ${real}`)
  const marker = lstatSync(join(root, MARKER), { throwIfNoEntry: false })
  if (marker === undefined || !marker.isFile() || readFileSync(join(root, MARKER), 'utf8') !== MARKER_TEXT) {
    throw new Error(`${root} is not a look's root: it has no look marker file (${MARKER})`)
  }
}

/** The first executable file called `name` in the folders of `path`, or null. Nothing is run. */
export function findOnPath(name: string, path: string): string | null {
  for (const dir of path.split(delimiter)) {
    if (dir === '') continue
    const file = join(dir, name)
    try {
      if (!statSync(file).isFile()) continue
      accessSync(file, constants.X_OK)
      return file
    } catch {
      // Not there, or not executable: the next folder.
    }
  }
  return null
}
