// Builds what the browser tests run, once: the daemon, the shim and the bridge (cargo), and the page for the bridge
// and the page over a fake owner (vite, each to a folder of its own that is removed afterwards). The bridge is built
// with the feature that only the test build turns on, so nothing of it is in the app. The built-in packs are staged
// from the tree into a folder of the suite's own (`pnpm build:packs --out`), which each bridge hands its daemon, so a
// run never reads a stale copy of the folder every checkout shares, nor one that another run is replacing.
import { spawnSync } from 'node:child_process'
import { mkdtempSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { removeTree } from './support/bridge-host.ts'

const APP = join(import.meta.dirname, '..')
const REPO_ROOT = join(APP, '..')
const PAGE_PREFIX = 'collide-bridge-page-'
const FAKE_PREFIX = 'collide-fake-page-'
const PACKS_PREFIX = 'collide-suite-packs-'

function run(what: string, command: string, args: string[], cwd: string, env: NodeJS.ProcessEnv = process.env) {
  const done = spawnSync(command, args, { cwd, env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] })
  if (done.error !== undefined) {
    throw new Error(`${what}: could not run \`${command}\`: ${done.error.message}. Is it on the PATH?`)
  }
  if (done.status !== 0) throw new Error(`${what} failed:\n${done.stdout}\n${done.stderr}`)
}

export default function globalSetup(): () => void {
  const made: string[] = []
  const removeMade = () => {
    for (const dir of made) removeTree(dir)
  }
  try {
    stage(made)
  } catch (failure) {
    removeMade()
    throw failure
  }
  return removeMade
}

/** Builds and stages what the specs read, adding each folder it makes to `made` as soon as it is there. */
function stage(made: string[]): void {
  run(
    'cargo build of the bridge and the daemon',
    'cargo',
    [
      'build', '--quiet',
      '--package', 'collide-host', '--package', 'collide-app',
      '--bin', 'collide', '--bin', 'collide-daemon', '--bin', 'collide-guard', '--bin', 'collide-bridge',
      '--features', 'collide-app/test-bridge',
    ],
    REPO_ROOT,
  )
  // The script makes `packs` itself, by its staging folder and a rename, so the folder is never seen half written.
  const packsHome = mkdtempSync(join(tmpdir(), PACKS_PREFIX))
  made.push(packsHome)
  const packs = join(packsHome, 'packs')
  run('staging of the built-in packs', 'pnpm', ['build:packs', '--out', packs], REPO_ROOT)
  process.env.COLLIDE_SUITE_PACKS = packs
  const page = mkdtempSync(join(tmpdir(), PAGE_PREFIX))
  made.push(page)
  process.env.COLLIDE_BRIDGE_PAGE = page
  run(
    'vite build of the bridge page',
    join(APP, 'node_modules', '.bin', 'vite'),
    ['build', '--config', 'vite.bridge.config.ts', '--outDir', page, '--emptyOutDir', '--logLevel', 'warn'],
    APP,
    // The bridge page, and no other, has the page driver (ts-0225-sz) for `browser/drive.spec.ts`.
    { ...process.env, COLLIDE_DEV_DRIVE: '1' },
  )
  const fake = mkdtempSync(join(tmpdir(), FAKE_PREFIX))
  made.push(fake)
  process.env.COLLIDE_FAKE_PAGE = fake
  run(
    'vite build of the fake-owner page',
    join(APP, 'node_modules', '.bin', 'vite'),
    ['build', '--config', 'vite.fake.config.ts', '--outDir', fake, '--emptyOutDir', '--logLevel', 'warn'],
    APP,
  )
}
