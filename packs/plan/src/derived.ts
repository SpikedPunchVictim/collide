import { CARRIES, stateOf, SUPERSEDES } from './item.ts'
import type { FoundItem } from './scan.ts'

/**
 * The fields of an item that the scan derives (0.10, Task flow) and no file holds: a file that has one of them has it
 * replaced, as `fields.root` replaces a file's `root`.
 */
export const DERIVED_FIELDS = ['open_carries', 'superseded_by', 'not_carried'] as const

const TASK = 'task'

/** What one scan says about its items as a whole: each item by id, and which item supersedes each one. */
interface ScanIndex {
  byId: Map<string, FoundItem>
  /** The id of the first item, in id order, that has a `supersedes` link to each id. */
  supersededBy: Map<string, string>
}

// A scan is read once and never changed, so its index is made once, however many of its items ask for fields.
const indexes = new WeakMap<readonly FoundItem[], ScanIndex>()

function indexOf(items: readonly FoundItem[]): ScanIndex {
  const known = indexes.get(items)
  if (known !== undefined) return known
  const byId = new Map<string, FoundItem>()
  const supersededBy = new Map<string, string>()
  for (const found of items) {
    const { id, links } = found.item
    if (!byId.has(id)) byId.set(id, found)
    for (const link of links) {
      if (link.type !== SUPERSEDES) continue
      const first = supersededBy.get(link.to)
      if (first === undefined || id < first) supersededBy.set(link.to, id)
    }
  }
  const made = { byId, supersededBy }
  indexes.set(items, made)
  return made
}

const isDoneTask = (found: FoundItem): boolean => found.item.kind === TASK && found.item.status === 'done'

/** Whether `found` still has work: it is neither done nor dropped. */
const isOpen = (found: FoundItem): boolean => {
  const { category } = stateOf(found.item.kind, found.item.status)
  return category !== 'done' && category !== 'dropped'
}

const NOT_DONE_HEADING = /^#{1,6}\s+Not done\s*$/
const ANY_HEADING = /^#{1,6}\s/
const BULLET = /^\s*[-*]\s/

/** The bullets under the first heading `Not done` of a body, up to the next heading. */
function bulletsUnderNotDone(body: string): number {
  if (!body.includes('Not done')) return 0
  const lines = body.split('\n')
  const at = lines.findIndex((line) => NOT_DONE_HEADING.test(line))
  if (at < 0) return 0
  const end = lines.findIndex((line, index) => index > at && ANY_HEADING.test(line))
  return lines.slice(at + 1, end < 0 ? undefined : end).filter((line) => BULLET.test(line)).length
}

/**
 * The fields of `found` that only the whole scan can say:
 * - `open_carries`, on a done task with a `carries` link: how many of the items it carries are neither done nor
 *   dropped. A target that no item has counts as open.
 * - `not_carried`, on a done task: the bullets under its `Not done` heading, or 0 when it carries anything.
 * - `superseded_by`, on any item that a `supersedes` link names: the first such item's id.
 */
export function derivedFieldsOf(found: FoundItem, items: readonly FoundItem[]): Record<string, number | string> {
  const { byId, supersededBy } = indexOf(items)
  const derived: Record<string, number | string> = {}
  if (isDoneTask(found)) {
    const carried = found.item.links.filter((link) => link.type === CARRIES)
    if (carried.length > 0) {
      derived.open_carries = carried.filter((link) => {
        const target = byId.get(link.to)
        return target === undefined || isOpen(target)
      }).length
    }
    derived.not_carried = carried.length > 0 ? 0 : bulletsUnderNotDone(found.body)
  }
  const newer = supersededBy.get(found.item.id)
  if (newer !== undefined) derived.superseded_by = newer
  return derived
}
