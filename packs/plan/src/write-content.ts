import { readFile } from 'node:fs/promises'
import { isDeepStrictEqual } from 'node:util'
import type { ApplyResultInput } from '@collide/pack-sdk'
import { BODY_CAP, findFence, parseFrontmatter, versionOf } from './read-file.ts'
import { refused } from './op-util.ts'
import type { OpSpec } from './op-util.ts'
import type { FoundItem, Scan } from './scan.ts'
import { toTask } from './scan.ts'
import { agentRefusal, personOnlyWrite } from './transitions.ts'
import type { Asker } from './transitions.ts'

/**
 * What an op makes of one item's file, before anything is written: the whole new content, or the reply that ends the
 * op (a refusal, a conflict, or ok for an op that changes nothing). `writeLocked` writes it in place, and a resolve
 * that keeps the question writes it at the question's new place.
 */
export async function contentOf(
  found: FoundItem,
  scan: Scan,
  version: string,
  spec: OpSpec,
  args: Record<string, unknown>,
  op: string,
  asker: Asker | null,
): Promise<Buffer | ApplyResultInput> {
  const { id } = found.item
  const { absolute } = found
  // The second wall (the daemon's is the first): before the version is compared, so a stale version hides nothing.
  const write = personOnlyWrite(op, found.item.kind, found.item.status, args)
  const wall = write === null ? null : agentRefusal(id, write, asker)
  if (wall !== null) return refused(wall)

  const bytes = await readFile(absolute)
  if (versionOf(bytes) !== found.version) {
    return refused(`${found.path} changed while it was being read; send the op again`)
  }
  if (version !== found.version) return { outcome: 'conflict', current: toTask(found, true, scan.items) }

  const fence = findFence(bytes, bytes.length)
  if (!fence.ok) return refused(`${found.path}: ${fence.reason}`)
  const text = bytes.subarray(fence.start, fence.end).toString('utf8')
  const parsed = parseFrontmatter(text)
  if (!parsed.ok) return refused(`${found.path}: ${parsed.reason}`)

  const prepared = spec.prepare(found, scan, args, parsed.value, { asker })
  if (prepared.kind === 'refuse') return refused(prepared.message)
  if (prepared.kind === 'nothing') {
    return { outcome: 'ok', task: toTask(found, true, scan.items), version: found.version, files: [], items: [] }
  }

  const edited = prepared.edit(text)
  if (!edited.ok) return refused(`${found.path}: ${edited.reason}`)
  const reparsed = parseFrontmatter(edited.text)
  if (!reparsed.ok || !isDeepStrictEqual(reparsed.value, prepared.expected)) {
    const why = 'the line edit would change more than the one field, so nothing was written; edit the file by hand'
    return refused(`${found.path}: ${why}`)
  }

  let tail = bytes.subarray(fence.end)
  if (prepared.body !== undefined) {
    // The file's own line ending is the one its opening line has. The closing line gets one if it was the last thing.
    const eol = fence.start === 5 ? '\r\n' : '\n'
    const closing = bytes.subarray(fence.end, fence.bodyStart).toString('utf8')
    const rewritten = prepared.body(bytes.subarray(fence.bodyStart).toString('utf8'), eol)
    if (typeof rewritten !== 'string') return refused(rewritten.refuse)
    const body = rewritten
    tail = Buffer.from(`${closing}${closing.endsWith('\n') ? '' : eol}${body}`, 'utf8')
    if (Buffer.byteLength(body) > BODY_CAP) {
      return refused(`${found.path}: the body would be over the ${BODY_CAP}-byte cap`)
    }
  }
  return Buffer.concat([bytes.subarray(0, fence.start), Buffer.from(edited.text, 'utf8'), tail])
}
