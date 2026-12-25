import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import {
  type AppRecord,
  APP_FILE,
  DRIVE_ENV,
  appEnv,
  appPath,
  parsePs,
  parseRecord,
  recordText,
  tauriArgs,
  verifyGroup,
} from '../../scripts/look-app-lib.ts'

// The plain parts of `pnpm look start --app` (ts-0225-sz): the environment the dev app gets, the command that starts
// it, and the check that a stop signals only the group the start made. Nothing here starts a process.

const ROOT = '/tmp/look.abc123'
const PERSON = { HOME: '/home/someone', PATH: '/opt/bin:/usr/bin', CARGO_HOME: '/home/someone/.cargo' }

describe('appEnv', () => {
  const env = appEnv({ root: ROOT, shell: `${ROOT}/fake-shell`, path: ['/a', '/b'], person: PERSON })

  test('is the look root as HOME and as the daemon root, the fake shell and the path', () => {
    expect(env).toMatchObject({
      HOME: ROOT,
      COLLIDE_DAEMON_ROOT: ROOT,
      SHELL: `${ROOT}/fake-shell`,
      PATH: '/a:/b',
    })
  })

  test('has cargo and rustup from the person, or the defaults below the person home', () => {
    expect(env.CARGO_HOME).toBe('/home/someone/.cargo')
    expect(env.RUSTUP_HOME).toBe(join('/home/someone', '.rustup'))
    const set = appEnv({
      root: ROOT,
      shell: 's',
      path: [],
      person: { ...PERSON, CARGO_HOME: '/c', RUSTUP_HOME: '/r' },
    })
    expect(set).toMatchObject({ CARGO_HOME: '/c', RUSTUP_HOME: '/r' })
  })

  test('turns on the page driver and carries nothing else of the person: no token, no key, no home', () => {
    expect(env[DRIVE_ENV]).toBe('1')
    expect(Object.keys(env).sort()).toEqual(
      ['CARGO_HOME', 'COLLIDE_DAEMON_ROOT', 'COLLIDE_DEV_DRIVE', 'HOME', 'PATH', 'RUSTUP_HOME', 'SHELL'].sort(),
    )
    const loaded = appEnv({
      root: ROOT,
      shell: 's',
      path: [],
      person: { ...PERSON, SOME_SECRET: 'x', GH_TOKEN: 'y', COLLIDE_DAEMON_ROOT: '/real' },
    } as never)
    expect(JSON.stringify(loaded)).not.toContain('"x"')
    expect(loaded.COLLIDE_DAEMON_ROOT).toBe(ROOT)
  })

  test('names the target folder only when the person set one', () => {
    const set = appEnv({ root: ROOT, shell: 's', path: [], person: { ...PERSON, CARGO_TARGET_DIR: '/t' } })
    expect(set.CARGO_TARGET_DIR).toBe('/t')
    expect('CARGO_TARGET_DIR' in env).toBe(false)
  })

  test('needs an absolute home to find cargo and rustup', () => {
    expect(() => appEnv({ root: ROOT, shell: 's', path: [], person: { PATH: '/x' } })).toThrow('HOME')
  })

  test('the variable is the one vite reads', () => {
    const vite = readFileSync(join(import.meta.dirname, '..', 'vite.config.ts'), 'utf8')
    expect(vite).toContain(`process.env.${DRIVE_ENV}`)
  })
})

describe('appPath', () => {
  const base = { root: ROOT, personPath: '/opt/bin:/usr/bin', nodeDir: '/n', pnpmDir: '/p', cargoHome: '/c' }

  test('puts fake Claude first for the fake agent, then node, pnpm and cargo, and leaves the person path out', () => {
    expect(appPath({ ...base, agent: 'fake' })).toEqual([join(ROOT, 'bin'), '/n', '/p', join('/c', 'bin'), '/usr/bin', '/bin'])
  })

  test('keeps the person path for the real agent, with no fake Claude', () => {
    const path = appPath({ ...base, agent: 'real' })
    expect(path).toEqual(['/n', '/p', join('/c', 'bin'), '/opt/bin', '/usr/bin', '/bin'])
    expect(path).not.toContain(join(ROOT, 'bin'))
  })
})

describe('tauriArgs', () => {
  test('starts tauri dev with the drive feature and a dev server on the port, and leaves tauri.conf.json alone', () => {
    const args = tauriArgs(5173)
    expect(args.slice(0, 4)).toEqual(['tauri', 'dev', '--features', 'dev-drive'])
    const config = JSON.parse(args[args.indexOf('--config') + 1]!)
    expect(config).toEqual({
      build: {
        devUrl: 'http://127.0.0.1:5173',
        beforeDevCommand: 'pnpm exec vite --host 127.0.0.1 --port 5173 --strictPort',
      },
    })
  })
})

describe('parsePs and verifyGroup', () => {
  const line = (pid: number, ppid: number, pgid: number, start: string, command: string) =>
    `  ${pid}  ${ppid}  ${pgid} ${start} ${command}`
  const T1 = 'Sat Nov 28 14:53:14 2026'
  const T2 = 'Sat Nov 28 14:53:20 2026'
  const T9 = 'Sat Nov 28 15:10:00 2026'
  const procs = parsePs(
    [
      line(100, 1, 100, T1, 'node /x/tauri dev --features dev-drive'),
      line(101, 100, 100, T1, 'sh -c pnpm exec vite --port 5173'),
      line(102, 101, 100, T2, 'node /x/vite --port 5173'),
      line(103, 100, 100, T2, `${ROOT}/../target/debug/collide-app`),
      line(200, 1, 200, T1, 'something unrelated'),
    ].join('\n'),
  )
  const record: AppRecord = {
    pgid: 100,
    started_ms: 0,
    members: [
      { pid: 100, start: T1 },
      { pid: 101, start: T1 },
      { pid: 102, start: T2 },
      { pid: 103, start: T2 },
    ],
  }

  test('parsePs reads pid, parent, group, start and command', () => {
    expect(procs[0]).toEqual({
      pid: 100,
      ppid: 1,
      pgid: 100,
      start: T1,
      command: 'node /x/tauri dev --features dev-drive',
    })
    expect(procs).toHaveLength(5)
  })

  test('a group of the recorded processes is all ours', () => {
    const verdict = verifyGroup(procs, record, ROOT)
    expect(verdict.offenders).toEqual([])
    expect(verdict.members.map((p) => p.pid)).toEqual([100, 101, 102, 103])
  })

  test('a process of another group is not looked at', () => {
    expect(verifyGroup(procs, record, ROOT).members.some((p) => p.pid === 200)).toBe(false)
  })

  test('a process of the group that the start did not record and that no recorded process made is an offender', () => {
    const more = [...procs, ...parsePs(line(300, 1, 100, T9, 'ssh somewhere'))]
    expect(verifyGroup(more, record, ROOT).offenders.map((p) => p.pid)).toEqual([300])
  })

  test('a process made later by a recorded one is ours', () => {
    const more = [...procs, ...parsePs(line(301, 103, 100, T9, 'rustc something'))]
    expect(verifyGroup(more, record, ROOT).offenders).toEqual([])
  })

  test('a process that names the root is ours whoever made it', () => {
    const more = [...procs, ...parsePs(line(302, 1, 100, T9, `tail -f ${ROOT}/app.log`))]
    expect(verifyGroup(more, record, ROOT).offenders).toEqual([])
  })

  test('a pid with another start time than the record is not the process the start made', () => {
    const reused = parsePs(line(100, 1, 100, T9, 'node /x/other'))
    const verdict = verifyGroup(reused, record, ROOT)
    expect(verdict.offenders.map((p) => p.pid)).toEqual([100])
  })
})

describe('the record', () => {
  test('is written to the root as JSON and read back', () => {
    const record: AppRecord = { pgid: 7, started_ms: 5, members: [{ pid: 7, start: 'T' }] }
    expect(parseRecord(recordText(record))).toEqual(record)
    expect(APP_FILE).toBe('app.json')
  })

  test('text that is not a record is refused', () => {
    expect(() => parseRecord('{"pgid": "x"}')).toThrow('app.json')
    expect(() => parseRecord('nope')).toThrow('app.json')
  })
})
