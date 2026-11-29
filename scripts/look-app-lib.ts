// The plain parts of `pnpm look start --app` (ts-0225-sz), which starts the dev app (`pnpm tauri dev` with the drive
// channel) over a look's root: the environment it gets, the command that starts it, the record of its process group
// and the check that a stop signals nothing but that group. Nothing here starts a process; Vitest tests it
// (`app/test/look-app.test.ts`). It runs under Node as it is: no enums, no parameter properties.
import { isAbsolute, join } from 'node:path'

/** The variable `vite dev` reads to put the page driver in the page. `app/vite.config.ts` has the same name. */
export const DRIVE_ENV = 'COLLIDE_DEV_DRIVE'

/** The file in the root that records the app's process group, and the log of the app and of its dev server. */
export const APP_FILE = 'app.json'
export const APP_LOG = 'app.log'

/**
 * The environment of the dev app: nothing of the person's but what builds it (cargo and rustup, found by their homes
 * because `HOME` is the root) and, when the person set it, the folder cargo builds into. The root is the app's `HOME`
 * and its daemon root, so it reads no file of the person's and never reaches the real daemon, and the shell is the
 * look's fake one. No token, no key.
 */
export function appEnv(options: {
  root: string
  shell: string
  path: readonly string[]
  person: NodeJS.ProcessEnv
}): Record<string, string> {
  const { person } = options
  const home = person.HOME
  if (home === undefined || !isAbsolute(home)) {
    throw new Error('the dev app needs an absolute HOME in your environment, to find cargo and rustup')
  }
  const env: Record<string, string> = {
    HOME: options.root,
    COLLIDE_DAEMON_ROOT: options.root,
    SHELL: options.shell,
    PATH: options.path.join(':'),
    CARGO_HOME: person.CARGO_HOME ?? join(home, '.cargo'),
    RUSTUP_HOME: person.RUSTUP_HOME ?? join(home, '.rustup'),
    [DRIVE_ENV]: '1',
  }
  if (person.CARGO_TARGET_DIR !== undefined && person.CARGO_TARGET_DIR !== '') {
    env.CARGO_TARGET_DIR = person.CARGO_TARGET_DIR
  }
  return env
}

/**
 * The folders of the app's `PATH`, which is also the fake shell's: the fake agent's folder first (so that the daemon
 * finds fake Claude), then node, pnpm and cargo, then the person's own path for a real agent, then the system's.
 */
export function appPath(options: {
  root: string
  agent: 'fake' | 'real'
  personPath: string
  nodeDir: string
  pnpmDir: string
  cargoHome: string
}): string[] {
  const fake = options.agent === 'fake' ? [join(options.root, 'bin')] : []
  const person = options.agent === 'real' ? options.personPath.split(':').filter((dir) => dir !== '') : []
  const all = [...fake, options.nodeDir, options.pnpmDir, join(options.cargoHome, 'bin'), ...person, '/usr/bin', '/bin']
  return all.filter((dir, index) => all.indexOf(dir) === index)
}

/**
 * The arguments of `pnpm` that start the dev app: `tauri dev` with the drive feature, and a dev server on `port` for
 * the window to load. The config comes on the command line, so `tauri.conf.json` keeps naming no dev server and no
 * feature.
 */
export function tauriArgs(port: number): string[] {
  const config = {
    build: {
      devUrl: `http://127.0.0.1:${port}`,
      beforeDevCommand: `pnpm exec vite --host 127.0.0.1 --port ${port} --strictPort`,
    },
  }
  return ['tauri', 'dev', '--features', 'dev-drive', '--config', JSON.stringify(config)]
}

export interface Proc {
  pid: number
  ppid: number
  pgid: number
  /** The `lstart` text of `ps`: with the pid, it names one process for good. */
  start: string
  command: string
}

/** Reads `ps -axo pid=,ppid=,pgid=,lstart=,command=`. */
export function parsePs(text: string): Proc[] {
  const found: Proc[] = []
  for (const line of text.split('\n')) {
    const match = /^\s*(\d+)\s+(\d+)\s+(\d+)\s+(\w{3}\s+\w{3}\s+\d+\s+[\d:]{8}\s+\d{4})\s+(.*)$/.exec(line)
    if (match !== null) {
      found.push({
        pid: Number(match[1]),
        ppid: Number(match[2]),
        pgid: Number(match[3]),
        start: match[4]!.replace(/\s+/g, ' '),
        command: match[5]!,
      })
    }
  }
  return found
}

/** What `start` records once the app answers: the group it made and each process that was in it then. */
export interface AppRecord {
  pgid: number
  started_ms: number
  members: { pid: number; start: string }[]
}

export function recordText(record: AppRecord): string {
  return `${JSON.stringify(record)}\n`
}

export function parseRecord(text: string): AppRecord {
  const bad = new Error(`${APP_FILE} is not a record of the dev app's process group`)
  let parsed: Partial<AppRecord>
  try {
    parsed = JSON.parse(text)
  } catch {
    throw bad
  }
  const members = parsed.members
  const sound =
    typeof parsed.pgid === 'number' &&
    typeof parsed.started_ms === 'number' &&
    Array.isArray(members) &&
    members.every((m) => typeof m.pid === 'number' && typeof m.start === 'string')
  if (!sound) throw bad
  return parsed as AppRecord
}

/**
 * The processes now in the recorded group, and those of them that are not ours. One is ours when it is a recorded
 * process (same pid and same start time), when its command names the root, or when a process of ours made it. A stop
 * signals the group only when none is an offender, so a reused group number can never take a signal meant for the app.
 */
export function verifyGroup(
  all: readonly Proc[],
  record: AppRecord,
  root: string,
): { members: Proc[]; offenders: Proc[] } {
  const members = all.filter((p) => p.pgid === record.pgid)
  const recorded = new Map(record.members.map((m) => [m.pid, m.start]))
  const ours = new Set(
    members.filter((p) => recorded.get(p.pid) === p.start || p.command.includes(root)).map((p) => p.pid),
  )
  for (let grew = true; grew; ) {
    grew = false
    for (const p of members) {
      if (!ours.has(p.pid) && ours.has(p.ppid)) {
        ours.add(p.pid)
        grew = true
      }
    }
  }
  return { members, offenders: members.filter((p) => !ours.has(p.pid)) }
}
