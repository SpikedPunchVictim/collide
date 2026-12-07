import { removeFieldLine, setFieldLine } from './frontmatter-edit.ts'
import type { Edit } from './frontmatter-edit.ts'
import { stateOf } from './item.ts'
import type { Frontmatter, OpContext } from './op-util.ts'
import type { FoundItem } from './scan.ts'

/**
 * A reason on a move (0.10, Task flow): `setStatus` takes `reason`, and with it writes four plain fields beside the
 * status. They say why, the category the item left, who moved it and on what day. They stay until the item is done.
 */
export const REASON = 'reason'
export const MOVED_FROM = 'moved_from'
export const MOVED_BY = 'moved_by'
export const MOVED_AT = 'moved_at'
export const MOVE_KEYS: readonly string[] = [REASON, MOVED_FROM, MOVED_BY, MOVED_AT]

const DATE = /^[0-9]{4}-[0-9]{2}-[0-9]{2}$/

/** The day of the actor's `at` (YYYY-MM-DD, which the daemon sets), or null when there is none. */
export function dayOf(context: OpContext): string | null {
  const at = context.asker?.at
  return typeof at === 'string' && DATE.test(at) ? at : null
}

/** A field to write with the status: its name, its text in YAML, and the value the file must read back as. */
export interface Field {
  key: string
  yaml: string
  value: string
}

export const quoted = (key: string, value: string): Field => ({ key, yaml: JSON.stringify(value), value })

/** What a move writes besides the status: fields to set, and fields of the move to take away. */
export interface MovePlan {
  fields: Field[]
  drop: string[]
}

/** The four fields that `found` has, which a move to done takes away. */
const held = (found: FoundItem): string[] => MOVE_KEYS.filter((key) => Object.hasOwn(found.item.fields, key))

/** What a move of `found` to `to` takes away when it gives no reason: all four on a move to done, else nothing. */
export const clearedBy = (found: FoundItem, to: string): string[] =>
  stateOf(found.item.kind, to).category === 'done' ? held(found) : []

/** Who moved the item, as the callout says it: `person`, `run <id>`, or `agent` when the actor has no run. */
function movedBy(context: OpContext): string {
  const asker = context.asker
  if (asker?.kind !== 'agent') return 'person'
  return typeof asker.run === 'string' && asker.run !== '' ? `run ${asker.run}` : 'agent'
}

/**
 * What `setStatus` writes for a move of `found` to `to`, given the `reason` argument (checked already), or why the
 * move is refused. With a reason: the four fields, and none of an older move's that this one does not write. Without
 * one: nothing, except that a move to done takes the four away, and that a run's agent moving an item out of done must
 * give one. A move to done takes no reason, because done keeps none.
 */
export function movePlan(
  found: FoundItem,
  to: string,
  reason: string | undefined,
  context: OpContext,
): MovePlan | { problem: string } {
  const { id, kind, status: from } = found.item
  const left = stateOf(kind, from).category
  if (stateOf(kind, to).category === 'done') {
    if (reason !== undefined) return { problem: `${id} moves to done, which keeps no reason; leave reason out` }
    return { fields: [], drop: clearedBy(found, to) }
  }
  if (reason === undefined) {
    if (context.asker?.kind === 'agent' && left === 'done') {
      return { problem: `${id} is done, and a run's agent gives a reason to move it out of done: give reason` }
    }
    return { fields: [], drop: [] }
  }
  const fields = [quoted(REASON, reason), quoted(MOVED_FROM, left), quoted(MOVED_BY, movedBy(context))]
  const at = dayOf(context)
  if (at !== null) fields.push(quoted(MOVED_AT, at))
  return { fields, drop: held(found).filter((key) => !fields.some((field) => field.key === key)) }
}

/** The edits that set `fields` and then take `drop` away, one after the other. */
export const fieldEdits = (fields: Field[], drop: string[]): Array<(text: string) => Edit> => [
  ...fields.map((field) => (text: string) => setFieldLine(text, field.key, field.yaml)),
  ...drop.map((key) => (text: string) => removeFieldLine(text, key)),
]

/** The frontmatter a write must produce: the file's own with `status`, `fields` set and `drop` gone. */
export function expectedAfter(frontmatter: Frontmatter, status: string, fields: Field[], drop: string[]): Frontmatter {
  const written = Object.fromEntries(fields.map((field) => [field.key, field.value]))
  const expected: Frontmatter = { ...frontmatter, status, ...written }
  for (const key of drop) delete expected[key]
  return expected
}
