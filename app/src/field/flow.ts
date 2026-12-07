// What the plan pack's task flow puts on a task, read off the fields and links `task.list` gives (ts-0280-sf; mock
// notes 89 to 96; `ts-0270-ds`, `ts-0271-pd`, `ts-0273-ng`, `ts-0275-yq`). The card reads them here, and the drawer
// reads the same, so a task says the same thing in both. Nothing here calls the owner: a field that is not what the
// pack writes is left out, as if it were not there.
import type { Task } from './types.ts'

/** Who a task in review is waiting on, as the pack's `wait` op writes it. */
export type Waiting = 'person' | 'agent' | 'external'

/** The words each wait goes by, in the mock's (`WAIT_WORDS`). */
export const WAIT_WORDS: Readonly<Record<Waiting, string>> = {
  person: 'Waiting on you',
  agent: 'Waiting on an agent',
  external: 'Waiting outside',
}

export interface Wait {
  readonly waiting: Waiting
  /** What has to happen for the wait to end. */
  readonly clears: string
  /** Who set it, in words (`actorWords`), or null when the pack wrote none. */
  readonly by: string | null
}

const text = (value: unknown): string | null => (typeof value === 'string' && value !== '' ? value : null)

/** A count the pack derives: a whole number above 0, and 0 for anything else. */
const countOf = (value: unknown): number =>
  typeof value === 'number' && Number.isInteger(value) && value > 0 ? value : 0

/**
 * Who set a wait or made a move, as the pack writes it (`person`, `run <id>`, `agent`), in the words the drawer says it
 * in. A value that is none of these is left out.
 */
export function actorWords(value: unknown): string | null {
  if (value === 'person') return 'you'
  if (value === 'agent') return 'an agent'
  const run = typeof value === 'string' ? /^run (\S+)$/.exec(value) : null
  return run === null ? null : `the agent of run ${run[1]}`
}

/**
 * What a task in review waits on. The pack clears the pair when the task leaves review, so a pair on a task in
 * another category is stale, and it is not shown (note 89).
 */
export function waitOf(task: Task): Wait | null {
  if (task.state.category !== 'review') return null
  const { waiting, clears } = task.fields
  const words = text(clears)
  if (waiting !== 'person' && waiting !== 'agent' && waiting !== 'external') return null
  return words === null ? null : { waiting, clears: words, by: actorWords(task.fields.waiting_by) }
}

/** How many of the items a done task carries are still open (note 93). 0 for a task that is not done. */
export function openCarriesOf(task: Task): number {
  return task.state.category === 'done' ? countOf(task.fields.open_carries) : 0
}

/** How many items under a done task's `Not done` heading no task carries (note 92). 0 for a task that is not done. */
export function notCarriedOf(task: Task): number {
  return task.state.category === 'done' ? countOf(task.fields.not_carried) : 0
}

/**
 * A task that was taken out of done and is not done now (note 96). `reason` is what the person who moved it wrote,
 * or null when none was given.
 */
export function reopenedOf(task: Task): { readonly reason: string | null } | null {
  if (task.state.category === 'done' || task.fields.moved_from !== 'done') return null
  return { reason: text(task.fields.reason) }
}

export interface Moved {
  /** The category the task left, as the pack wrote it (`moved_from`). */
  readonly from: string
  readonly reason: string
  /** Who moved it, in words (`actorWords`), or null when the pack wrote none. */
  readonly by: string | null
  /** The day it moved, or null when the pack wrote none. */
  readonly at: string | null
}

/** A move with a reason: where the task came from and why, with who and when when they are written (notes 94 to 96). */
export function movedOf(task: Task): Moved | null {
  const from = text(task.fields.moved_from)
  const reason = text(task.fields.reason)
  if (from === null || reason === null) return null
  return { from, reason, by: actorWords(task.fields.moved_by), at: text(task.fields.moved_at) }
}

/** The task this one was folded into, as its link names it (note 94). */
export function foldedIntoOf(task: Task): string | null {
  return task.links.find((link) => link.type === 'folded-into')?.to ?? null
}

/** The task that supersedes this one, as the pack's derived field names it (note 95). */
export function supersededByOf(task: Task): string | null {
  return text(task.fields.superseded_by)
}
