import { readFile, rm } from 'node:fs/promises'
import type { ApplyResultInput } from '@collide/pack-sdk'
import type { IdHooks } from './ids.ts'
import { INFORMS, QUESTION, RAISED_BY, stateOf } from './item.ts'
import type { Layout } from './layout.ts'
import { moveLocked } from './move.ts'
import { refused } from './op-util.ts'
import type { OpSpec } from './op-util.ts'
import { readEpicFiles, toTask } from './scan.ts'
import type { FoundItem, Scan } from './scan.ts'
import type { Asker } from './transitions.ts'
import { versionOf } from './read-file.ts'
import { contentOf } from './write-content.ts'

/** The links of a question that name the task it is about: the item it was raised by, or the one it informs. */
const TASK_LINKS: readonly string[] = [RAISED_BY, INFORMS]

/**
 * Whether resolving `id` also keeps it (0.10, Task flow): it is a private question, and a link of type `raised-by` or
 * `informs` names an item that is in the shared root. A question whose task is private, or that names no item, is
 * resolved where it is.
 */
export async function resolveKeeps(
  root: string,
  id: string,
  layout: Layout,
  privateDir: string,
): Promise<boolean> {
  const { items } = await readEpicFiles(root, null, layout, privateDir)
  const held = items.find((found) => found.item.id === id && found.root === 'private')
  if (held === undefined || held.item.kind !== QUESTION) return false
  return held.item.links
    .filter((link) => TASK_LINKS.includes(link.type))
    .some((link) => {
      const target = link.to.split('#')[0]
      return items.some((other) => other.item.id === target && other.root === 'shared')
    })
}

/**
 * Resolves a private question and keeps it, in one call (D7). The caller holds the lock of both roots, the shared one
 * first. The resolved file is worked out whole first (`contentOf`), then `moveLocked` makes every check of Keep, and
 * only then is anything written: the resolved file at the question's place in the shared root, then the private
 * file is removed. A refusal of the resolve or of the keep writes nothing, and a keep that is refused says that the
 * question was not resolved.
 *
 * A kill between the two writes leaves the resolved question in the shared root and the open one in the private root.
 * Sending the same resolve again (the private file's version, the same day) finds the shared file to be the very bytes
 * this resolve would write, and finishes it by removing the private file.
 */
export async function resolveKeepLocked(
  root: string,
  id: string,
  version: string,
  spec: OpSpec,
  args: Record<string, unknown>,
  asker: Asker | null,
  hooks: IdHooks,
  layout: Layout,
  privateDir: string,
): Promise<ApplyResultInput> {
  const { items, invalid } = await readEpicFiles(root, null, layout, privateDir)
  const held = items.find((found) => found.item.id === id && found.root === 'private')
  if (held === undefined) return refused(`${id} is no longer private; send the op again`)
  const twin = items.find((found) => found.item.id === id && found.root === 'shared')
  // The scan the resolve reads: the shared twin of a half-finished keep is set aside, as the private one is elsewhere.
  const scan: Scan = { items: items.filter((found) => found !== twin), invalid, unknownKind: 0, brokenLink: 0 }

  const content = await contentOf(held, scan, version, spec, args, 'resolve', asker)
  if (!Buffer.isBuffer(content)) return content

  if (twin !== undefined && versionOf(await readFile(twin.absolute)) === versionOf(content)) {
    return finishKeep(held, twin, [...scan.items, twin])
  }
  const kept = await moveLocked(root, id, version, hooks, layout, privateDir, content)
  if (kept.outcome !== 'refused') return kept
  return refused(`${id} was not resolved, because it cannot be kept: ${kept.message}`)
}

/** The resolve was written at the shared place and the private file is still there: remove it and answer as before. */
async function finishKeep(held: FoundItem, twin: FoundItem, items: readonly FoundItem[]): Promise<ApplyResultInput> {
  await rm(held.absolute)
  const { kind } = twin.item
  return {
    outcome: 'ok',
    task: toTask(twin, true, items),
    version: twin.version,
    files: [twin.path],
    items: [
      {
        key: `plan:${twin.item.id}`,
        version: twin.version,
        from: stateOf(kind, held.item.status),
        to: stateOf(kind, twin.item.status),
      },
    ],
  }
}
