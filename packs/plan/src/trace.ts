import type { BigIntStats } from 'node:fs'
import { lstat, stat } from 'node:fs/promises'

/**
 * A file or folder whose last change is younger than this may change again with the same stamp: the file system
 * stamps a change with a clock that ticks slowly (a second or two on some). Such a path is never taken as unchanged.
 */
export const RACY_MS = 2000

/** What a scan read, and a stamp of each path from before it was read. */
export interface Trace {
  /** Stamps `path` now. Called before the path is read, so a change after the read always shows. */
  note(path: string): Promise<void>
}

export interface Traced extends Trace {
  /** The stamps by path. A path that was not there has the stamp `absent`. */
  readonly stamps: ReadonlyMap<string, string>
  /** Whether any path was changed too recently for its stamp to tell (`RACY_MS`). */
  readonly racy: boolean
}

const ns = 1_000_000n

/** The stamp of one file or folder, and whether it changed too recently for the stamp to tell. */
function stampOfStats(found: BigIntStats, now: () => number): { stamp: string; racy: boolean } {
  // The change time cannot be set by `utimes`, so it moves with every write, rename and `chmod`.
  const latest = found.mtimeNs > found.ctimeNs ? found.mtimeNs : found.ctimeNs
  const racy = now() - Number(latest / ns) < RACY_MS
  return { stamp: `${found.ino}:${found.size}:${found.mtimeNs}:${found.ctimeNs}`, racy }
}

/**
 * The stamp of a path: what a change of it, even to the same size and the same modified time, cannot keep. A link is
 * stamped with its target too: the scan lists a root folder through a link, and the link stays as it was when a
 * folder is added in its target.
 */
async function stampOf(path: string, now: () => number): Promise<{ stamp: string; racy: boolean }> {
  try {
    const found = await lstat(path, { bigint: true })
    const own = stampOfStats(found, now)
    if (!found.isSymbolicLink()) return own
    const target = stampOfStats(await stat(path, { bigint: true }), now)
    return { stamp: `${own.stamp}>${target.stamp}`, racy: own.racy || target.racy }
  } catch (error) {
    const code = (error as NodeJS.ErrnoException).code
    if (code === 'ENOENT' || code === 'ENOTDIR') return { stamp: 'absent', racy: false }
    return { stamp: `error:${code ?? String(error)}`, racy: true }
  }
}

/** A trace that stamps with `now`, the time in milliseconds. */
export function startTrace(now: () => number): Traced {
  const stamps = new Map<string, string>()
  const traced = {
    stamps,
    racy: false,
    async note(path: string): Promise<void> {
      if (stamps.has(path)) return
      const noted = await stampOf(path, now)
      stamps.set(path, noted.stamp)
      if (noted.racy) traced.racy = true
    },
  }
  return traced
}

/** Whether every path of the trace has the stamp it had. A trace with a racy path is never unchanged. */
export async function unchanged(traced: Traced, now: () => number): Promise<boolean> {
  if (traced.racy) return false
  const same = await Promise.all(
    [...traced.stamps].map(async ([path, stamp]) => (await stampOf(path, now)).stamp === stamp),
  )
  return same.every(Boolean)
}
