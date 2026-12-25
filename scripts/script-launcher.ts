// Lets a test start a script with a `#!` line on Windows, which starts only programs: it puts the launcher that the
// host's tests use (`host/tests/common/script_runner.rs`) beside the script, as `<script>.exe`. Elsewhere it does nothing.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, readFileSync, renameSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const REPO = dirname(dirname(fileURLToPath(import.meta.url)))
const SOURCE = join(REPO, 'host', 'tests', 'common', 'script_runner.rs')

/** The launcher, compiled once for each version of its source. Two processes may compile it at the same time. */
function launcher(): string {
  const version = createHash('sha256').update(readFileSync(SOURCE)).digest('hex').slice(0, 16)
  const folder = join(REPO, 'target', 'script-launcher')
  const program = join(folder, `${version}.exe`)
  if (existsSync(program)) return program
  mkdirSync(folder, { recursive: true })
  const fresh = join(folder, `${version}-${process.pid}-${Date.now()}.exe`)
  execFileSync('rustc', ['--edition', '2024', '-O', '-o', fresh, SOURCE], { cwd: REPO, stdio: 'inherit' })
  try {
    renameSync(fresh, program)
  } catch (error) {
    if (!existsSync(program)) throw error
  }
  return program
}

/** Makes the script at `path` one that `spawn` and `execFile` start by its name. */
export function makeScriptRunnable(path: string): void {
  if (process.platform === 'win32') copyFileSync(launcher(), `${path}.exe`)
}
