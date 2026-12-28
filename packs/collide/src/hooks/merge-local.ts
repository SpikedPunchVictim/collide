// `collide/merge-local` integration hook placeholder.
//
// Today the daemon executes `collide/merge-local` directly in `host/src/file_run/accept.rs`.
// If this script is invoked directly before the hook-based integrate path replaces it, it refuses loudly rather than
// reporting a merge that did not happen.
import { rename, rm, writeFile } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'

async function writeResult(path: string, result: unknown): Promise<void> {
  const temp = join(dirname(path), `.${basename(path)}.${process.pid}.tmp`)
  try {
    await writeFile(temp, `${JSON.stringify(result)}\n`, { flag: 'wx' })
    await rename(temp, path)
  } catch (error) {
    await rm(temp, { force: true })
    throw error
  }
}

async function main(): Promise<void> {
  const resultPath = process.env.COLLIDE_RESULT
  if (!resultPath) {
    throw new Error('COLLIDE_RESULT is not set')
  }
  await writeResult(resultPath, {
    status: 'refused',
    reason: 'collide/merge-local is currently executed by the daemon in host/src/file_run/accept.rs',
  })
}

main().catch((error: unknown) => {
  const message = error instanceof Error ? error.message : String(error)
  process.stderr.write(`${message}\n`)
  process.exitCode = 1
})
