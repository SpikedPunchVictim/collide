import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, expect, test } from 'vitest'
import { DRIVE_MARKER } from '../src/dev/drive/index.ts'

// The page driver is in no build but the two that turn it on (ts-0225-sz): the bridge page built with
// `COLLIDE_DEV_DRIVE=1` has it, and the app's own build (`pnpm --filter @collide/app build`), with or without the
// variable, and the bridge page without it, do not. Each build runs vite for real and reads its output.

const APP = join(import.meta.dirname, '..')
// Run by Node: the `.bin` entry is a shell script, which Windows cannot start.
const VITE = join(APP, 'node_modules', 'vite', 'bin', 'vite.js')
const made: string[] = []
afterAll(() => {
  for (const dir of made) rmSync(dir, { recursive: true, force: true })
})

function filesUnder(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? filesUnder(join(dir, entry.name)) : [join(dir, entry.name)],
  )
}

/** Builds with `config` and the variable as given (or not set), and says whether the marker is in any file. */
function marked(config: string, variable: string | undefined): boolean {
  const out = mkdtempSync(join(tmpdir(), 'collide-drive-build-'))
  made.push(out)
  const env = { ...process.env }
  delete env.COLLIDE_DEV_DRIVE
  if (variable !== undefined) env.COLLIDE_DEV_DRIVE = variable
  const done = spawnSync(
    process.execPath,
    [VITE, 'build', '--config', config, '--outDir', out, '--emptyOutDir', '--logLevel', 'silent'],
    { cwd: APP, env, encoding: 'utf8' },
  )
  expect(done.status, `${done.stdout}${done.stderr}`).toBe(0)
  return filesUnder(out).some((file) => readFileSync(file, 'utf8').includes(DRIVE_MARKER))
}

test('the marker is a string of its own', () => {
  expect(DRIVE_MARKER.length).toBeGreaterThan(20)
})

test('the bridge page built with the variable has the driver', () => {
  expect(marked('vite.bridge.config.ts', '1')).toBe(true)
}, 120_000)

test('the bridge page built without the variable does not', () => {
  expect(marked('vite.bridge.config.ts', undefined)).toBe(false)
}, 120_000)

test('the app build has no driver, with the variable set or not', () => {
  expect(marked('vite.config.ts', undefined)).toBe(false)
  expect(marked('vite.config.ts', '1')).toBe(false)
}, 120_000)

test('the fake-owner page has no driver even with the variable set', () => {
  expect(marked('vite.fake.config.ts', '1')).toBe(false)
}, 120_000)
