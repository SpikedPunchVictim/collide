import { CARRIES, FOLDED_INTO } from './item.ts'
import { article } from './op-util.ts'
import type { FoundItem, Scan } from './scan.ts'

/** What the refusal of a task-to-task link says of an item that cannot be its own target, and of a missing one. */
const TASK_LINK_VERBS: Record<string, { verb: string; itself: string }> = {
  [FOLDED_INTO]: { verb: 'fold into', itself: 'be folded into itself' },
  [CARRIES]: { verb: 'carry', itself: 'carry itself' },
}

/**
 * What stops a `folded-into` or `carries` link from `source` to `to`, or null. Both join a task to a task, and a task
 * is folded once: a second `folded-into` names the first.
 */
export function taskLinkRefusal(type: string, source: FoundItem, scan: Scan, to: string): string | null {
  const { id, kind, links } = source.item
  const { verb, itself } = TASK_LINK_VERBS[type] as { verb: string; itself: string }
  const rule = `${type} links a task to a task`
  if (to.includes('#')) return `${type} names an item, not a feature, so ${to} cannot be its target`
  if (kind !== 'task') return `${id} is ${article(kind)}; ${rule}`
  if (to === id) return `${id} cannot ${itself}`
  const target = scan.items.find((other) => other.item.id === to)
  if (target === undefined) return `there is no item ${to} to ${verb}`
  if (target.item.kind !== 'task') return `${to} is ${article(target.item.kind)}; ${rule}`
  if (type === CARRIES && source.root === 'shared' && target.root === 'private') {
    return `${id} would link to ${to}, which is private; keep ${to} first, or carry a task in the shared plan`
  }
  const folded = links.find((link) => link.type === FOLDED_INTO)
  if (type === FOLDED_INTO && folded !== undefined && folded.to !== to) {
    return `${id} is already folded into ${folded.to}; an item is folded once`
  }
  return null
}
